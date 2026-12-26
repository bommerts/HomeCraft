//! Original shower, bath, bath accessory and fireplace collections.
//!
//! Every model is generated here from dimensions, at build time. Units are
//! inches: x runs along the wall, y from the wall into the room, z is up.
//! The mesh bank stores (x, z, y) with the origin at the bottom center.
//!
//! Solids must be closed and face outward, and the plan symbols are the
//! outlines of the same solids seen from above. The generator stops the
//! build when a model breaks one of these rules, repeats another model or
//! refers to a missing material.
use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::ffi::CString;
use std::fmt::Write;
use super::inventory::{self, Row};

#[path = "x_building.rs"]
mod x_building;
#[path = "x_electrical.rs"]
mod x_electrical;
#[path = "x_fixtures.rs"]
mod x_fixtures;
#[path = "x_furniture.rs"]
mod x_furniture;
#[path = "x_groups.rs"]
mod x_groups;
#[path = "x_parts.rs"]
mod x_parts;

type P2 = [f64; 2];
type P3 = [f64; 3];

const ID: &str = "hc-assembly-";
/// Limits for one model. The bank is stored uncompressed.
const MAX_FACES: usize = 6000;
const MAX_BANK: usize = 9 * 1024 * 1024;
const SYMBOL_NODES: usize = 150;

fn at(x: f64, y: f64, z: f64) -> P3 {
    [x, y, z]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: P3) -> P3 {
    let n = dot(a, a).sqrt();
    assert!(n > 1e-9);
    a.map(|v| v / n)
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
/// Repeatable variation for logs, stones and glass beads.
fn vary(seed: usize) -> f64 {
    let mut n = (seed as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((n ^ (n >> 31)) >> 12) as f64 / (1u64 << 52) as f64
}
/// Evenly spaced positions from a to b, no farther apart than `step`.
fn spread(a: f64, b: f64, step: f64) -> Vec<f64> {
    let n = ((b - a) / step).ceil().max(1.) as usize;
    (0..=n).map(|i| lerp(a, b, i as f64 / n as f64)).collect()
}

fn area2(q: &[P2]) -> f64 {
    (0..q.len())
        .map(|i| {
            let (a, b) = (q[i], q[(i + 1) % q.len()]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum::<f64>()
        * 0.5
}
fn turn(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn hull(points: &[P2]) -> Vec<P2> {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let mut out: Vec<P2> = Vec::new();
    for pass in 0..2 {
        let floor = out.len() + 1;
        for &q in &p {
            while out.len() > floor && turn(out[out.len() - 2], out[out.len() - 1], q) <= 1e-7 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        if pass == 0 {
            p.reverse();
        }
    }
    out
}
/// Triangles of a simple polygon, in the order of its points.
fn ears(q: &[P2]) -> Vec<[usize; 3]> {
    let n = q.len();
    let sign = area2(q).signum();
    if area2(q).abs() < 1e-7 {
        return (1..n - 1).map(|i| [0, i, i + 1]).collect();
    }
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    while left.len() > 3 {
        let k = left.len();
        let ear = (0..k).find(|&i| {
            let [a, b, c] = [left[(i + k - 1) % k], left[i], left[(i + 1) % k]];
            turn(q[a], q[b], q[c]) * sign > 1e-9
                && !left.iter().any(|&p| {
                    p != a
                        && p != b
                        && p != c
                        && turn(q[a], q[b], q[p]) * sign >= -1e-9
                        && turn(q[b], q[c], q[p]) * sign >= -1e-9
                        && turn(q[c], q[a], q[p]) * sign >= -1e-9
                })
        });
        // Only collinear points can remain without an ear.
        let i = ear.unwrap_or_else(|| {
            (0..k)
                .min_by(|&i, &j| {
                    let bend = |i: usize| {
                        turn(q[left[(i + k - 1) % k]], q[left[i]], q[left[(i + 1) % k]]).abs()
                    };
                    bend(i).total_cmp(&bend(j))
                })
                .unwrap()
        });
        out.push([left[(i + k - 1) % k], left[i], left[(i + 1) % k]]);
        left.remove(i);
    }
    out.push([left[0], left[1], left[2]]);
    out
}
/// Moves each edge of a convex, counterclockwise outline inward.
fn inset(q: &[P2], by: f64) -> Vec<P2> {
    let n = q.len();
    assert!(area2(q) > 0.);
    let edge = |i: usize| {
        let (a, b) = (q[i], q[(i + 1) % n]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        ([a[0] - d[1] * by, a[1] + d[0] * by], d)
    };
    (0..n)
        .map(|i| {
            let ((a, u), (b, v)) = (edge((i + n - 1) % n), edge(i));
            let det = u[0] * v[1] - u[1] * v[0];
            if det.abs() < 1e-6 {
                return b;
            }
            let t = ((b[0] - a[0]) * v[1] - (b[1] - a[1]) * v[0]) / det;
            [a[0] + u[0] * t, a[1] + u[1] * t]
        })
        .collect()
}
fn rect(x0: f64, x1: f64, y0: f64, y1: f64) -> Vec<P2> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}
fn rounded(x0: f64, x1: f64, y0: f64, y1: f64, r: f64, steps: usize) -> Vec<P2> {
    let r = r.min((x1 - x0) * 0.499).min((y1 - y0) * 0.499).max(0.001);
    let mut out = Vec::new();
    for (i, (x, y)) in [
        (x1 - r, y1 - r),
        (x0 + r, y1 - r),
        (x0 + r, y0 + r),
        (x1 - r, y0 + r),
    ]
    .into_iter()
    .enumerate()
    {
        for k in 0..=steps {
            let a = FRAC_PI_2 * (i as f64 + k as f64 / steps as f64);
            out.push([x + r * a.cos(), y + r * a.sin()]);
        }
    }
    out
}
fn circle(x: f64, y: f64, r: f64, n: usize) -> Vec<P2> {
    (0..n)
        .map(|i| {
            let a = TAU * i as f64 / n as f64;
            [x + r * a.cos(), y + r * a.sin()]
        })
        .collect()
}
/// A curved strip between two radii, in plan or elevation.
fn strip(c: P2, r0: f64, r1: f64, a0: f64, a1: f64, n: usize) -> Vec<P2> {
    let ray = |r: f64, i: usize| {
        let a = lerp(a0, a1, i as f64 / n as f64);
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    };
    (0..=n)
        .map(|i| ray(r1, i))
        .chain((0..=n).rev().map(|i| ray(r0, i)))
        .collect()
}
/// Directions shared by nested outlines of one tub or basin. They include
/// the corners of the outer rectangle, so a square rim stays square.
fn rays(a: f64, b: f64, steps: usize) -> Vec<f64> {
    let c = b.atan2(a);
    let stops = [0., c, FRAC_PI_2, PI - c, PI, PI + c, PI + FRAC_PI_2, TAU - c, TAU];
    stops
        .windows(2)
        .flat_map(|s| (0..steps).map(|i| lerp(s[0], s[1], i as f64 / steps as f64)))
        .collect()
}
/// A superellipse. Exponent 2 is an oval, 50 or more is a rectangle.
fn oval(rays: &[f64], c: P2, a: f64, b: f64, e: f64) -> Vec<P2> {
    rays.iter()
        .map(|t| {
            let (s, k) = t.sin_cos();
            let (u, v) = ((k / a).abs(), (s / b).abs());
            let r = if e >= 50. {
                1. / u.max(v)
            } else {
                (u.powf(e) + v.powf(e)).powf(-1. / e)
            };
            [c[0] + r * k, c[1] + r * s]
        })
        .collect()
}
fn lift(q: &[P2], z: f64) -> Vec<P3> {
    q.iter().map(|p| [p[0], p[1], z]).collect()
}
/// Rounds the inner corners of a path, for bent tubes.
fn bend(path: &[P3], r: f64) -> Vec<P3> {
    let mut out = vec![path[0]];
    for w in path.windows(3) {
        let (u, v) = (unit(sub(w[0], w[1])), unit(sub(w[2], w[1])));
        let span = |a: P3, b: P3| dot(sub(a, b), sub(a, b)).sqrt();
        let t = r.min(span(w[0], w[1]) * 0.49).min(span(w[2], w[1]) * 0.49);
        for i in 0..=4 {
            let s = i as f64 / 4.;
            let (a, b) = ((1. - s) * (1. - s) * t, s * s * t);
            out.push(std::array::from_fn(|k| w[1][k] + u[k] * a + v[k] * b));
        }
    }
    out.push(path[path.len() - 1]);
    out
}

#[derive(Clone, Copy)]
struct Frame {
    m: [P3; 3],
    o: P3,
}
impl Frame {
    fn point(&self, p: P3) -> P3 {
        std::array::from_fn(|i| dot(self.m[i], p) + self.o[i])
    }
    fn then(&self, inner: Frame) -> Frame {
        Frame {
            m: std::array::from_fn(|i| {
                std::array::from_fn(|j| (0..3).map(|k| self.m[i][k] * inner.m[k][j]).sum())
            }),
            o: self.point(inner.o),
        }
    }
}

struct Outline {
    pts: Vec<P2>,
    top: f64,
    area: f64,
    glass: bool,
}
enum Mark {
    Path(Vec<P2>, bool, bool),
    Arc(P2, f64, f64, f64, bool),
}

struct Mesh {
    slots: Vec<&'static str>,
    points: Vec<P3>,
    faces: Vec<([u32; 3], u16)>,
    outlines: Vec<Outline>,
    marks: Vec<Mark>,
    frame: Frame,
}

impl Mesh {
    fn new() -> Self {
        Self {
            slots: Vec::new(),
            points: Vec::new(),
            faces: Vec::new(),
            outlines: Vec::new(),
            marks: Vec::new(),
            frame: Frame {
                m: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                o: [0.; 3],
            },
        }
    }
    fn slot(&mut self, name: &'static str) -> u16 {
        let i = self.slots.iter().position(|s| *s == name);
        i.unwrap_or_else(|| {
            self.slots.push(name);
            self.slots.len() - 1
        }) as u16
    }
    fn within(&mut self, inner: Frame, draw: impl FnOnce(&mut Self)) {
        let old = self.frame;
        self.frame = old.then(inner);
        draw(self);
        self.frame = old;
    }
    /// Draws around a new origin, turned in plan.
    fn place(&mut self, o: P3, turn: f64, draw: impl FnOnce(&mut Self)) {
        let (s, c) = turn.sin_cos();
        self.within(
            Frame {
                m: [[c, -s, 0.], [s, c, 0.], [0., 0., 1.]],
                o,
            },
            draw,
        );
    }
    /// Draws around a new origin, tipped toward the room.
    fn tilt(&mut self, o: P3, angle: f64, draw: impl FnOnce(&mut Self)) {
        let (s, c) = angle.sin_cos();
        self.within(
            Frame {
                m: [[1., 0., 0.], [0., c, s], [0., -s, c]],
                o,
            },
            draw,
        );
    }

    /// Adds a closed solid. Points are welded, collapsed faces dropped and
    /// the winding corrected for the order used by the catalog.
    fn solid(&mut self, slot: &'static str, points: &[P3], faces: &[[usize; 3]]) {
        let id = self.slot(slot);
        let mut known = HashMap::new();
        let mut unique: Vec<P3> = Vec::new();
        let map: Vec<usize> = points
            .iter()
            .map(|&p| {
                let q = self.frame.point(p);
                assert!(q.iter().all(|v| v.is_finite()));
                *known
                    .entry(q.map(|v| (v * 1000.).round() as i64))
                    .or_insert_with(|| {
                        unique.push(q);
                        unique.len() - 1
                    })
            })
            .collect();
        let mut kept: Vec<[usize; 3]> = faces
            .iter()
            .map(|f| f.map(|i| map[i]))
            .filter(|[a, b, c]| a != b && b != c && a != c)
            .collect();
        let mut edges: HashMap<(usize, usize), i32> = HashMap::new();
        for f in &kept {
            for i in 0..3 {
                let (a, b) = (f[i], f[(i + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
        }
        assert!(edges.values().all(|n| *n == 0), "Open solid in {slot}");
        let o = unique[0];
        let volume: f64 = kept
            .iter()
            .map(|f| {
                let [a, b, c] = f.map(|i| sub(unique[i], o));
                dot(a, cross(b, c))
            })
            .sum();
        assert!(volume.abs() > 1e-7, "Flat solid in {slot}");
        // Swapping y and z for the bank also reverses the winding.
        if volume > 0. {
            kept.iter_mut().for_each(|f| f.swap(1, 2));
        }
        let base = self.points.len() as u32;
        self.faces
            .extend(kept.iter().map(|f| (f.map(|i| base + i as u32), id)));
        let flat: Vec<P2> = unique.iter().map(|p| [p[0], p[1]]).collect();
        let pts = hull(&flat);
        if pts.len() > 2 {
            self.outlines.push(Outline {
                area: area2(&pts).abs(),
                top: unique.iter().map(|p| p[2]).fold(f64::MIN, f64::max),
                glass: slot == "glass",
                pts,
            });
        }
        self.points.append(&mut unique);
    }
    /// Skins a stack of outlines with the same number of points, and closes
    /// both ends. A ring of stacks joins the last outline to the first.
    fn loft(&mut self, slot: &'static str, rings: &[Vec<P3>], ring: bool) {
        let n = rings[0].len();
        assert!(n > 2 && rings.len() > 1 && rings.iter().all(|r| r.len() == n));
        let points: Vec<P3> = rings.iter().flatten().copied().collect();
        let mut faces = Vec::new();
        let last = if ring { rings.len() } else { rings.len() - 1 };
        for i in 0..last {
            let (a, b) = (i * n, (i + 1) % rings.len() * n);
            for j in 0..n {
                let k = (j + 1) % n;
                faces.push([a + j, a + k, b + k]);
                faces.push([a + j, b + k, b + j]);
            }
        }
        if !ring {
            for (r, first) in [(0, true), (rings.len() - 1, false)] {
                let q = &rings[r];
                let mut normal = [0.; 3];
                for j in 0..n {
                    let c = cross(sub(q[j], q[0]), sub(q[(j + 1) % n], q[0]));
                    normal = std::array::from_fn(|k| normal[k] + c[k]);
                }
                let axis = (0..3)
                    .max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
                    .unwrap();
                let flat: Vec<P2> = q
                    .iter()
                    .map(|p| [p[(axis + 1) % 3], p[(axis + 2) % 3]])
                    .collect();
                for [a, b, c] in ears(&flat) {
                    faces.push(if first {
                        [r * n + a, r * n + c, r * n + b]
                    } else {
                        [r * n + a, r * n + b, r * n + c]
                    });
                }
            }
        }
        self.solid(slot, &points, &faces);
    }

    fn block(&mut self, slot: &'static str, x: P2, y: P2, z: P2) {
        assert!(
            x[0] < x[1] && y[0] < y[1] && z[0] < z[1],
            "Inverted {slot} block {x:?} {y:?} {z:?}"
        );
        self.prism(slot, &rect(x[0], x[1], y[0], y[1]), z[0], z[1]);
    }
    /// A block with rounded vertical corners and softened top and bottom.
    fn soft(&mut self, slot: &'static str, x: P2, y: P2, z: P2, r: f64) {
        let e = (r * 0.4).min(0.4).min((z[1] - z[0]) * 0.3);
        let outline = |i: f64| {
            rounded(x[0] + i, x[1] - i, y[0] + i, y[1] - i, (r - i).max(0.02), 3)
        };
        self.loft(
            slot,
            &[
                lift(&outline(e), z[0]),
                lift(&outline(0.), z[0] + e),
                lift(&outline(0.), z[1] - e),
                lift(&outline(e), z[1]),
            ],
            false,
        );
    }
    fn prism(&mut self, slot: &'static str, q: &[P2], z0: f64, z1: f64) {
        self.loft(slot, &[lift(q, z0), lift(q, z1)], false);
    }
    /// Extrudes an elevation (x, z) from the wall into the room.
    fn face(&mut self, slot: &'static str, q: &[P2], y0: f64, y1: f64) {
        let ring = |y: f64| q.iter().map(|p| [p[0], y, p[1]]).collect::<Vec<_>>();
        self.loft(slot, &[ring(y0), ring(y1)], false);
    }
    /// Extrudes a section (y, z) along the wall.
    fn run(&mut self, slot: &'static str, q: &[P2], x0: f64, x1: f64) {
        let ring = |x: f64| q.iter().map(|p| [x, p[0], p[1]]).collect::<Vec<_>>();
        self.loft(slot, &[ring(x0), ring(x1)], false);
    }
    /// A frame between two elevations with matching points.
    fn border(&mut self, slot: &'static str, out: &[P2], inner: &[P2], y0: f64, y1: f64) {
        let ring = |q: &[P2], y: f64| q.iter().map(|p| [p[0], y, p[1]]).collect::<Vec<_>>();
        self.loft(
            slot,
            &[ring(out, y0), ring(out, y1), ring(inner, y1), ring(inner, y0)],
            true,
        );
    }
    fn lathe(&mut self, slot: &'static str, c: P2, q: &[P2], n: usize) {
        let rings: Vec<_> = q
            .iter()
            .map(|p| lift(&circle(c[0], c[1], p[0].max(0.), n), p[1]))
            .collect();
        self.loft(slot, &rings, false);
    }
    fn ball(&mut self, slot: &'static str, c: P3, r: f64) {
        let q: Vec<P2> = (0..=6)
            .map(|i| {
                let a = PI * i as f64 / 6.;
                [r * a.sin(), c[2] - r * a.cos()]
            })
            .collect();
        self.lathe(slot, [c[0], c[1]], &q, 10);
    }
    fn tube(&mut self, slot: &'static str, path: &[P3], r: f64, n: usize) {
        self.pipe(slot, path, |_| r, n, false);
    }
    fn hoop(&mut self, slot: &'static str, path: &[P3], r: f64, n: usize) {
        self.pipe(slot, path, |_| r, n, true);
    }
    fn pipe(
        &mut self,
        slot: &'static str,
        path: &[P3],
        r: impl Fn(usize) -> f64,
        n: usize,
        ring: bool,
    ) {
        let k = path.len();
        let ahead = |i: usize| {
            let (a, b) = if ring {
                ((i + k - 1) % k, (i + 1) % k)
            } else {
                (i.saturating_sub(1), (i + 1).min(k - 1))
            };
            unit(sub(path[b], path[a]))
        };
        let mut side = {
            let t = ahead(0);
            let up = if t[2].abs() > 0.9 { [1., 0., 0.] } else { [0., 0., 1.] };
            unit(cross(t, up))
        };
        let rings: Vec<Vec<P3>> = (0..k)
            .map(|i| {
                let t = ahead(i);
                let d = dot(side, t);
                side = unit(std::array::from_fn(|j| side[j] - t[j] * d));
                let up = cross(t, side);
                (0..n)
                    .map(|j| {
                        let (s, c) = (TAU * j as f64 / n as f64).sin_cos();
                        std::array::from_fn(|a| path[i][a] + r(i) * (side[a] * c + up[a] * s))
                    })
                    .collect()
            })
            .collect();
        self.loft(slot, &rings, ring);
    }
    fn rod(&mut self, slot: &'static str, a: P3, b: P3, r: f64) {
        self.tube(slot, &[a, b], r, 10);
    }
    fn disc(&mut self, slot: &'static str, a: P3, b: P3, r: f64) {
        self.tube(slot, &[a, b], r, 20);
    }
    /// Two crossed cards. The fire texture fits itself to each card.
    fn cards(&mut self, slot: &'static str, c: P3, w: f64, h: f64, angle: f64) {
        let id = self.slot(slot);
        for a in [angle, angle + FRAC_PI_2] {
            let d = [a.cos() * w * 0.5, a.sin() * w * 0.35];
            let base = self.points.len() as u32;
            for (s, z) in [(-1., h), (-1., 0.), (1., 0.), (1., h)] {
                let p = self.frame.point([c[0] + s * d[0], c[1] + s * d[1], c[2] + z]);
                self.points.push(p);
            }
            self.faces.push(([base, base + 1, base + 3], id));
            self.faces.push(([base + 1, base + 2, base + 3], id));
        }
    }

    fn mark(&mut self, q: &[P2], closed: bool, dash: bool) {
        let pts = q
            .iter()
            .map(|p| {
                let p = self.frame.point([p[0], p[1], 0.]);
                [p[0], p[1]]
            })
            .collect::<Vec<P2>>();
        self.marks.push(match is_round(&pts) {
            Some((c, r)) if closed => Mark::Arc(c, r, 0., TAU, dash),
            _ if closed => Mark::Path(simpler(pts, 12), closed, dash),
            _ => Mark::Path(pts, closed, dash),
        });
    }
    fn mark_arc(&mut self, c: P2, r: f64, a0: f64, a1: f64, dash: bool) {
        let p = self.frame.point([c[0], c[1], 0.]);
        let turn = self.frame.m[1][0].atan2(self.frame.m[0][0]);
        self.marks
            .push(Mark::Arc([p[0], p[1]], r, a0 + turn, a1 + turn, dash));
    }
    fn mark_ring(&mut self, c: P2, r: f64) {
        self.mark_arc(c, r, 0., TAU, false);
    }
}

fn short(v: f64) -> String {
    let v = (v * 100.).round() / 100.;
    format!("{}", if v == 0. { 0. } else { v })
}
fn is_round(q: &[P2]) -> Option<(P2, f64)> {
    let n = q.len() as f64;
    if n < 10. {
        return None;
    }
    // Rounded rectangles also have corners at one distance from the center.
    let step = |i: usize| {
        let (a, b) = (q[i], q[(i + 1) % q.len()]);
        (a[0] - b[0]).hypot(a[1] - b[1])
    };
    let sides = (0..q.len()).map(step);
    let (short, long) = sides.fold((f64::MAX, 0f64), |(l, h), d| (l.min(d), h.max(d)));
    if long > short * 2.5 {
        return None;
    }
    let c = [
        q.iter().map(|p| p[0]).sum::<f64>() / n,
        q.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    let r = q.iter().map(|p| (p[0] - c[0]).hypot(p[1] - c[1]));
    let (lo, hi) = r.fold((f64::MAX, 0f64), |(l, h), r| (l.min(r), h.max(r)));
    (hi - lo < 0.02 * hi).then_some((c, hi))
}
/// Slightly rounded rectangles become plain ones.
fn squared(q: &[P2]) -> Vec<P2> {
    let edge = |i: usize, f: fn(f64, f64) -> f64, v: f64| q.iter().map(|p| p[i]).fold(v, f);
    let (x0, x1) = (edge(0, f64::min, f64::MAX), edge(0, f64::max, f64::MIN));
    let (y0, y1) = (edge(1, f64::min, f64::MAX), edge(1, f64::max, f64::MIN));
    if area2(q).abs() > 0.95 * area2(&rect(x0, x1, y0, y1)).abs() {
        rect(x0, x1, y0, y1)
    } else {
        q.to_vec()
    }
}
/// Drops the least important corners of a convex outline.
fn simpler(mut q: Vec<P2>, most: usize) -> Vec<P2> {
    while q.len() > 3 {
        let n = q.len();
        let (i, a) = (0..n)
            .map(|i| (i, turn(q[(i + n - 1) % n], q[i], q[(i + 1) % n]).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        if n <= most && a > 0.02 {
            break;
        }
        q.remove(i);
    }
    q
}

/// Writes a drawing symbol from the largest outlines, lowest first, so an
/// upper part covers the lines under it. Explicit marks go on top.
fn symbol(m: &Mesh, center: P2) -> String {
    let mut out = String::from("[");
    let mut nodes = 0;
    let stroke = |out: &mut String, outer: bool, dash: bool| {
        let (color, width) = if outer { ("#2b2925", 1.) } else { ("#6f6a60", 0.6) };
        write!(out, r##""stroke":{{"color":"{color}","width":{width}"##).unwrap();
        out.push_str(if dash { r#","dash":[4,3]}}"# } else { "}}" });
    };
    let path = |out: &mut String, q: &[P2], closed: bool, fill: bool, outer: bool, dash: bool| {
        if out.len() > 1 {
            out.push(',');
        }
        out.push_str(r#"{"k":"poly","pts":["#);
        for (i, p) in q.iter().enumerate() {
            let comma = if i > 0 { "," } else { "" };
            let (x, y) = (short(p[0] - center[0]), short(p[1] - center[1]));
            write!(out, r#"{comma}{{"x":{x},"y":{y}}}"#).unwrap();
        }
        out.push_str("],");
        if closed {
            out.push_str(r#""closed":true,"#);
        }
        if fill {
            out.push_str(r##""fill":"#ffffff","##);
        }
        stroke(out, outer, dash);
        8 + q.len() * 3
    };
    let arc = |out: &mut String, c: P2, r: f64, a: P2, fill: bool, outer: bool, dash: bool| {
        if out.len() > 1 {
            out.push(',');
        }
        let (x, y, r) = (short(c[0] - center[0]), short(c[1] - center[1]), short(r));
        let [a0, a1] = a.map(|a| (a * 1e4).round() / 1e4);
        write!(
            out,
            r#"{{"k":"arc","c":{{"x":{x},"y":{y}}},"r":{r},"a0":{a0},"a1":{a1},"#
        )
        .unwrap();
        if fill {
            out.push_str(r##""fill":"#ffffff","##);
        }
        stroke(out, outer, dash);
        13
    };
    let mark_nodes: usize = m
        .marks
        .iter()
        .map(|k| match k {
            Mark::Path(q, ..) => 11 + q.len() * 3,
            Mark::Arc(..) => 16,
        })
        .sum();
    let largest = m.outlines.iter().map(|o| o.area).fold(0., f64::max);
    let mut order: Vec<&Outline> = m.outlines.iter().collect();
    let weight = |o: &Outline| if o.glass { o.area * 8. } else { o.area };
    order.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
    // Repeated slats and slots that cannot all fit are thinned evenly.
    let mut thinned: Vec<&Outline> = Vec::new();
    for group in order.chunk_by(|a, b| (a.area - b.area).abs() < a.area * 0.01) {
        let mut group = group.to_vec();
        if group.len() > 5 {
            let place = |o: &Outline| (o.pts[0][0] * 100. + o.pts[0][1] * 7.).round();
            group.sort_by(|a, b| place(a).total_cmp(&place(b)).then(b.top.total_cmp(&a.top)));
            group.dedup_by(|a, b| place(a) == place(b));
            let n = group.len();
            if n > 5 {
                group = (0..5).map(|i| group[i * (n - 1) / 4]).collect();
            }
        }
        thinned.extend(group);
    }
    let mut chosen: Vec<(&Outline, Vec<P2>)> = Vec::new();
    for o in thinned {
        if weight(o) < largest * 0.004 || o.area < 0.04 || chosen.len() == 9 {
            continue;
        }
        // Taller parts are drawn later and would cover it completely.
        let covered = |c: &Outline| {
            let (n, way) = (c.pts.len(), area2(&c.pts).signum());
            let inside = |p: &P2| (0..n).all(|i| way * turn(c.pts[i], c.pts[(i + 1) % n], *p) >= -1e-6);
            c.top > o.top && o.pts.iter().all(inside)
        };
        if chosen.iter().any(|(c, _)| covered(c)) {
            continue;
        }
        let q = simpler(squared(&o.pts), 12);
        let cost = if is_round(&o.pts).is_some() { 13 } else { 8 + q.len() * 3 };
        if !chosen.is_empty() && nodes + cost + mark_nodes > SYMBOL_NODES {
            continue;
        }
        let same = chosen.iter_mut().find(|(_, p)| {
            p.len() == q.len()
                && p.iter()
                    .zip(&q)
                    .all(|(a, b)| (a[0] - b[0]).abs() < 0.3 && (a[1] - b[1]).abs() < 0.3)
        });
        if let Some(same) = same {
            if o.top > same.0.top {
                same.0 = o;
            }
            continue;
        }
        nodes += cost;
        chosen.push((o, q));
    }
    chosen.sort_by(|a, b| a.0.top.total_cmp(&b.0.top));
    for (o, q) in &chosen {
        let outer = o.area > largest * 0.3;
        match is_round(&o.pts) {
            Some((c, r)) => arc(&mut out, c, r, [0., TAU], true, outer, false),
            None => path(&mut out, q, true, true, outer, false),
        };
    }
    for k in &m.marks {
        match k {
            Mark::Path(q, closed, dash) => path(&mut out, q, *closed, false, false, *dash),
            Mark::Arc(c, r, a0, a1, dash) => {
                arc(&mut out, *c, *r, [*a0, *a1], false, false, *dash)
            }
        };
    }
    assert!(!chosen.is_empty());
    out.push(']');
    out
}

/// Starting finish for each part name. A model includes only those it uses.
const FINISHES: &[(&str, &str)] = &[
    ("pan", "plastic-white"),
    ("walls", "tile-subway-white"),
    ("curb", "stone-marble-white"),
    ("glass", "glass-clear"),
    ("metal", "metal-chrome"),
    ("frame", "metal-black"),
    ("tub", "porcelain-white"),
    ("shell", "porcelain-white"),
    ("deck", "tile-marble"),
    ("sink", "porcelain-white"),
    ("body", "ceramic-white"),
    ("seat", "plastic-white"),
    ("top", "counter-quartz-white"),
    ("cabinet", "cabinet-white"),
    ("wood", "wood-teak"),
    ("fabric", "fabric-white"),
    ("curtain", "fabric-white"),
    ("mirror", "mirror"),
    ("light", "light-diffuser"),
    ("paper", "fabric-white"),
    ("soap", "glass-frosted"),
    ("rubber", "rubber-black"),
    ("accent", "metal-brushed"),
    ("plant", "foliage-green"),
    ("masonry", "brick-red"),
    ("chase", "paint-white"),
    ("surround", "stone-marble-white"),
    ("mantel", "trim-white"),
    ("hearth", "stone-slate"),
    ("firebox", "fx-firebrick"),
    ("unit", "metal-black"),
    ("firescreen", "fx-fireplace-glass"),
    ("mesh", "metal-iron"),
    ("grate", "metal-iron"),
    ("logs", "fx-logs"),
    ("embers", "fx-embers"),
    ("flame", "fx-flame"),
    ("flameCore", "fx-flame-core"),
    ("media", "glass-tinted"),
    ("stove", "metal-iron"),
    ("trim", "metal-black"),
    ("pipe", "metal-black"),
    ("chimney", "metal-stainless"),
    ("crown", "concrete"),
    ("flue", "tile-terracotta"),
    ("stone", "stone-limestone"),
    ("concrete", "concrete-polished"),
    ("screen", "furn-tv-screen"),
    ("firewood", "wood-pine"),
    ("bark", "bark-brown"),
    ("brass", "metal-brass"),
];

struct Item {
    key: String,
    name: String,
    category: &'static str,
    family: &'static str,
    kind: &'static str,
    layer: &'static str,
    mount: &'static str,
    elevation: f64,
    finishes: Vec<(&'static str, &'static str)>,
    words: &'static str,
    note: String,
    cost: f64,
    props: Vec<&'static str>,
    /// Hot, cold, drain, supply height, drain from back and drain size.
    water: Option<(bool, bool, bool, f64, f64, f64)>,
    gas: bool,
    glow: Option<(f64, P3)>,
    lamp: bool,
    chimney: &'static str,
    island: bool,
    /// The advertised footprint. The model must fill it exactly.
    nominal: Option<P2>,
}
fn item(key: impl Into<String>, name: impl Into<String>, category: &'static str) -> Item {
    let fire = category.starts_with("Fireplaces");
    let plumbing = category.starts_with("Plumbing");
    Item {
        key: key.into(),
        name: name.into(),
        category,
        family: "",
        kind: if fire {
            "Fireplace"
        } else if plumbing {
            "Plumbing"
        } else {
            "Accessory"
        },
        layer: if fire {
            "fireplaces"
        } else if plumbing {
            "fixtures"
        } else {
            "furniture"
        },
        mount: "",
        elevation: 0.,
        finishes: Vec::new(),
        words: "",
        note: String::new(),
        cost: 100.,
        props: Vec::new(),
        water: None,
        gas: false,
        glow: None,
        lamp: false,
        chimney: "",
        island: false,
        nominal: None,
    }
}
fn x_item(row: Row, category: &'static str) -> Item {
    item(row.id(), row.name, category)
        .family(row.kind)
        .words("X18")
        .note(format!("HomeCraft interpretation, {}", row.folder))
        .cost(0.)
}

impl Item {
    fn family(mut self, family: &'static str) -> Self {
        self.family = family;
        self
    }
    fn wall(mut self, elevation: f64) -> Self {
        self.mount = "wall";
        self.elevation = elevation;
        self
    }
    fn ceiling(mut self) -> Self {
        self.mount = "ceiling";
        self
    }
    fn raised(mut self, z: f64) -> Self {
        self.elevation = z;
        self
    }
    fn paint(mut self, finishes: &[(&'static str, &'static str)]) -> Self {
        for f in finishes {
            self.finishes.retain(|old| old.0 != f.0);
            self.finishes.push(*f);
        }
        self
    }
    fn words(mut self, words: &'static str) -> Self {
        self.words = words;
        self
    }
    fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }
    fn cost(mut self, cost: f64) -> Self {
        self.cost = (cost / 5.).round() * 5.;
        self
    }
    fn water(mut self, supply: f64, back: f64, drain: f64) -> Self {
        self.water = Some((true, true, true, supply, back, drain));
        self
    }
    fn supply(mut self, height: f64) -> Self {
        self.water = Some((true, true, false, height, 0., 0.));
        self
    }
    fn nominal(mut self, w: f64, d: f64) -> Self {
        self.nominal = Some([w, d]);
        self
    }
    fn gas(mut self) -> Self {
        self.gas = true;
        self
    }
    fn prop(mut self, prop: &'static str) -> Self {
        self.props.push(prop);
        self
    }
    fn fire(mut self, lumens: f64, p: P3) -> Self {
        self.glow = Some((lumens, p));
        self.prop(r#""fire":true"#)
    }
    fn lamp(mut self, lumens: f64, p: P3) -> Self {
        self.glow = Some((lumens, p));
        self.lamp = true;
        self
    }
    fn chimney(mut self, kind: &'static str) -> Self {
        self.chimney = kind;
        self
    }
    fn island(mut self) -> Self {
        self.island = true;
        self
    }
}

struct Catalog<'a> {
    root: super::json::PlanEdit<'a>,
    names: HashSet<String>,
    shapes: HashMap<Vec<u8>, usize>,
    bytes: usize,
    faces: usize,
    groups: [(&'static str, usize); 4],
}
fn quoted(s: &str) -> String {
    assert!(!s.chars().any(char::is_control), "Invalid text {s}");
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Catalog<'_> {
    fn add(&mut self, it: Item, draw: impl FnOnce(&mut Mesh)) {
        let mut m = Mesh::new();
        draw(&mut m);
        // The runtime ties the fire switch of a lit unit to this ID prefix.
        let fire = it.glow.is_some() && !it.lamp;
        let indexed = it.key.starts_with("x18-");
        let id = if indexed {
            it.key.clone()
        } else {
            format!("{ID}{}{}", if fire { "fx-fireplace-" } else { "" }, it.key)
        };
        assert!(
            id.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
            "Invalid ID {id}"
        );
        assert!(indexed || self.names.insert(it.name.clone()), "Repeated name {}", it.name);
        assert!(
            (1..=MAX_FACES).contains(&m.faces.len()) && m.points.len() <= 65536,
            "{id} has {} faces",
            m.faces.len()
        );
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for p in &m.points {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let size: P3 = std::array::from_fn(|i| ((hi[i] - lo[i]) * 1000.).round() / 1000.);
        assert!(size.iter().all(|s| (0.02..400.).contains(s)), "{id} is {size:?}");
        if let Some([w, d]) = it.nominal {
            assert!(
                (size[0] - w).abs() < 0.02 && (size[1] - d).abs() < 0.02,
                "{id} is {size:?} instead of {w} x {d}"
            );
        }
        let center = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
        let scale = (size[0] * 0.5).max(size[1] * 0.5).max(size[2]) * 1.0001 / 32767.;
        let words: Vec<[i16; 3]> = m
            .points
            .iter()
            .map(|p| {
                [p[0] - center[0], p[2] - lo[2], p[1] - center[1]]
                    .map(|v| (v / scale).round() as i16)
            })
            .collect();
        // A tiny face can still collapse when its coordinates are rounded.
        let faces: Vec<_> = m
            .faces
            .iter()
            .filter(|(f, _)| {
                let [a, b, c] = f.map(|i| words[i as usize].map(f64::from));
                let n = cross(sub(b, a), sub(c, a));
                dot(n, n) > 0.
            })
            .collect();
        assert!(faces.len() * 10 >= m.faces.len() * 9, "{id} is too finely detailed");
        for i in 0..m.slots.len() {
            assert!(faces.iter().any(|f| f.1 as usize == i), "{id} has an empty part");
        }
        let mut data = Vec::with_capacity(words.len() * 6 + faces.len() * 8);
        for w in words.iter().flatten() {
            data.extend_from_slice(&w.to_le_bytes());
        }
        for (f, slot) in &faces {
            for i in f {
                data.extend_from_slice(&(*i as u16).to_le_bytes());
            }
            data.extend_from_slice(&slot.to_le_bytes());
        }
        // Named variants can share a mesh while keeping their own dimensions,
        // finishes and mounting options. Store the identical bytes just once.
        let offset = if let Some(&offset) = self.shapes.get(&data) {
            assert!(indexed, "{id} repeats another model");
            offset
        } else {
            self.bytes += data.len();
            let offset = super::append_mesh(&data);
            self.shapes.insert(data, offset);
            offset
        };
        self.faces += faces.len();

        let mut parts = m.slots.clone();
        if it.chimney == "pipe" {
            parts.extend(["pipe", "chimney"]);
        } else if it.chimney == "masonry" {
            parts.extend(["masonry", "crown", "flue"]);
        }
        let mut seen = HashSet::new();
        parts.retain(|p| seen.insert(*p));
        for (slot, _) in &it.finishes {
            assert!(parts.contains(slot), "{id} has no {slot} part");
        }
        let mut slots = String::new();
        for (i, slot) in parts.iter().enumerate() {
            let material = it
                .finishes
                .iter()
                .chain(FINISHES)
                .find(|f| f.0 == *slot)
                .unwrap_or_else(|| panic!("No finish for {slot} in {id}"))
                .1;
            let key = CString::new(material).unwrap();
            assert!(
                !self.root.view().field(c"materials").field(&key).is_null(),
                "{id} needs missing material {material}"
            );
            let comma = if i > 0 { "," } else { "" };
            write!(slots, r#"{comma}"{slot}":"{material}""#).unwrap();
        }
        let list = |s: Vec<&str>| s.into_iter().map(quoted).collect::<Vec<_>>().join(",");
        let mut j = String::from("{");
        write!(
            j,
            r#""id":"{id}","name":{},"category":"{}","width":{},"height":{},"depth":{},"layer":"{}","#,
            quoted(&it.name),
            it.category,
            size[0],
            size[2],
            size[1],
            it.layer
        )
        .unwrap();
        if !it.mount.is_empty() {
            write!(j, r#""mount":"{}","#, it.mount).unwrap();
        }
        if it.elevation != 0. {
            write!(j, r#""elevation":{},"#, it.elevation).unwrap();
        }
        if it.island {
            j.push_str(r#""snapToWalls":false,"#);
        }
        if !it.props.is_empty() {
            write!(j, r#""defaultProps":{{{}}},"#, it.props.join(",")).unwrap();
        }
        let keywords: Vec<&str> = it.words.split(',').map(str::trim).collect();
        assert!(keywords.iter().all(|w| !w.is_empty()), "{id} has no keywords");
        write!(
            j,
            r#""slots":{{{slots}}},"keywords":[{}],"symbol":{},"mesh":{{"offset":{offset},"count":{},"triangles":{},"scale":{scale},"slots":[{}]}},"#,
            list(keywords),
            symbol(&m, center),
            words.len(),
            faces.len(),
            list(m.slots.clone())
        )
        .unwrap();
        if let Some((hot, cold, drain, height, back, pipe)) = it.water {
            write!(j, r#""fixtureProfile":{{"hot":{hot},"cold":{cold},"drain":{drain},"vented":{drain},"supplyHeight":{height},"supplySize":0.5,"drainHeight":0,"drainFromBack":{back},"drainSize":{pipe}}},"#).unwrap();
        }
        if it.gas {
            j.push_str(r#""gasProfile":{"size":0.5,"height":6},"#);
        }
        if let Some((lumens, p)) = it.glow {
            let color = if fire { r##""#ff9b4d""## } else { r##""#fff1df""## };
            write!(
                j,
                r#""lights":[{{"name":"Light 1","type":"point","lumens":{lumens},"kelvin":null,"color":{color},"tilt":-90,"direction":0,"cutoff":90,"dropoff":0.65,"fromBase":{},"x":{},"y":{},"on":true,"shadows":false,"showPosition":false}}],"#,
                short(p[2] - lo[2]),
                short(p[0] - center[0]),
                short(p[1] - center[1])
            )
            .unwrap();
        }
        assert!(!it.family.is_empty() && !it.note.is_empty(), "{id} is incomplete");
        let chimney = if it.chimney.is_empty() {
            String::new()
        } else {
            format!(r#""chimney":"{}","#, it.chimney)
        };
        write!(
            j,
            r#""fx":{{"family":"{}","kind":"{}",{chimney}"cost":{},"spec":{}}}}}"#,
            it.family,
            it.kind,
            it.cost,
            quoted(&it.note)
        )
        .unwrap();
        let row = super::json::Owned::from_bytes(j.as_bytes())
            .unwrap_or_else(|| panic!("Invalid definition: {j}"));
        let key = CString::new(id.as_str()).unwrap();
        let mut items = self.root.field(c"items");
        assert!(items.view().field(&key).is_null(), "Repeated ID {id}");
        items.replace(&key, row);
        let group = match it.category {
            c if c.starts_with("Fireplaces") => 3,
            c if c.ends_with("/Showers") => 0,
            c if c.ends_with("/Bathtubs") => 1,
            _ => 2,
        };
        self.groups[group].1 += 1;
    }
}

fn catalog(root: super::json::PlanEdit<'_>) -> Catalog<'_> {
    Catalog {
        root,
        names: HashSet::new(),
        shapes: HashMap::new(),
        bytes: 0,
        faces: 0,
        groups: [("showers", 0), ("baths", 0), ("bath extras", 0), ("fireplaces", 0)],
    }
}

pub(super) fn extend(root: super::json::PlanEdit<'_>) {
    let mut c = catalog(root);
    let before = c.root.view().field(c"items").count() as usize;
    showers(&mut c);
    baths(&mut c);
    shower_parts(&mut c);
    accessories(&mut c);
    vanity_area(&mut c);
    fireplaces(&mut c);
    mantels(&mut c);
    stoves(&mut c);
    hearth_parts(&mut c);
    outdoor_fires(&mut c);
    let added: usize = c.groups.iter().map(|g| g.1).sum();
    assert_eq!(c.root.view().field(c"items").count() as usize, before + added);
    assert!(c.groups[0].1 >= 91 && c.groups[2].1 >= 224 && c.groups[3].1 >= 249, "{:?}", c.groups);
    assert!(c.bytes <= MAX_BANK, "Assembly meshes need {} bytes", c.bytes);
    println!(
        "Assemblies: {added} models {:?}, {} faces, {} mesh bytes",
        c.groups, c.faces, c.bytes
    );
}

// Append after all previous generators so existing object command numbers
// and offsets stay unchanged.
pub(super) fn extend_inventory(root: super::json::PlanEdit<'_>) {
    let mut c = catalog(root);
    for row in inventory::rows() {
        match row.kind {
            "Furniture / Interior Object" => x_furniture::add(&mut c, row),
            "Fixture" => x_fixtures::add(&mut c, row),
            "Electrical" => x_electrical::add(&mut c, row),
            "Cabinet Door / Drawer" | "Hardware" => x_parts::add(&mut c, row),
            "Architectural Block" | "Object Assembly" => x_groups::add(&mut c, row),
            "Millwork" | "3D Object" | "Solid" | "Stair" | "3D Detail Object"
            | "Terrain Feature" => x_building::add(&mut c, row),
            _ => continue,
        }
    }
    println!("Indexed assemblies: {} distinct meshes, {} bytes", c.shapes.len(), c.bytes);
}

// Showers

const PLUMB_WORDS: &str = "shower,bathroom,enclosure,stall,assembly";
const SHOWERS: &str = "Plumbing/Bath/Showers";
const BATHS: &str = "Plumbing/Bath/Bathtubs";

/// Finish pairs that give each group of models a coherent look.
const TILES: [(&str, &str, &str); 8] = [
    ("tile-subway-white", "plastic-white", "metal-chrome"),
    ("tile-marble", "tile-mosaic-marble", "metal-brushed"),
    ("tile-gray-24", "tile-penny-white", "metal-black"),
    ("tile-zellige-white", "tile-hex-white", "metal-brass"),
    ("tile-travertine", "tile-mosaic-marble", "metal-bronze"),
    ("tile-subway-gray", "tile-slate", "metal-stainless"),
    ("tile-zellige-green", "tile-hex-white", "metal-gold"),
    ("tile-terrazzo", "tile-white-12", "metal-nickel-polished"),
];

#[derive(Clone, Copy)]
enum Pane {
    Fixed,
    Door(bool),
    Slider,
    Grid(usize, usize),
    GridDoor(usize, usize),
    Fluted,
}

/// Draws glass from p to q. Its local y axis faces out of the shower.
fn pane(m: &mut Mesh, p: P2, q: P2, z: P2, kind: Pane) {
    let l = (q[0] - p[0]).hypot(q[1] - p[1]);
    let turn = (q[1] - p[1]).atan2(q[0] - p[0]);
    m.place(at(p[0], p[1], 0.), turn, |m| {
        let grab = |m: &mut Mesh, x: f64| {
            let c = (z[0] + z[1]) * 0.5;
            for s in [-1., 1.] {
                let y = s * 1.5;
                let path = [
                    at(x, s * 0.15, c - 5.),
                    at(x, y, c - 5.),
                    at(x, y, c + 5.),
                    at(x, s * 0.15, c + 5.),
                ];
                m.tube("metal", &bend(&path, 0.8), 0.32, 8);
            }
        };
        let hinges = |m: &mut Mesh, x: P2| {
            for h in [z[0] + 9., z[1] - 9.] {
                m.block("metal", x, [-0.45, 0.45], [h - 1.6, h + 1.6]);
            }
        };
        let swing = |m: &mut Mesh, left: bool| {
            let (x, a) = if left { (0., 0.) } else { (l, FRAC_PI_2) };
            m.mark(&[[x, 0.], [x, l]], false, false);
            m.mark_arc([x, 0.], l, a, a + FRAC_PI_2, true);
        };
        match kind {
            Pane::Fixed => {
                m.block("metal", [0., l], [-0.4, 0.4], [z[0], z[0] + 0.7]);
                m.block("glass", [0.05, l - 0.05], [-0.19, 0.19], [z[0] + 0.3, z[1]]);
            }
            Pane::Door(left) => {
                m.block("glass", [0.2, l - 0.2], [-0.19, 0.19], [z[0] + 0.5, z[1]]);
                m.block("metal", [0.2, l - 0.2], [-0.25, 0.3], [z[0] + 0.15, z[0] + 0.6]);
                hinges(m, if left { [0., 2.2] } else { [l - 2.2, l] });
                grab(m, if left { l - 3. } else { 3. });
                swing(m, left);
            }
            Pane::Slider => {
                let half = l * 0.5 + 1.5;
                m.block("metal", [0., l], [-1.1, 1.1], [z[1] - 1., z[1] + 1.2]);
                m.block("metal", [0., l], [-1.1, 1.1], [z[0], z[0] + 0.9]);
                for (x, y) in [(0.3, -0.5), (l - half - 0.3, 0.5)] {
                    m.block("glass", [x, x + half], [y - 0.16, y + 0.16], [z[0] + 0.5, z[1]]);
                    for r in [x + 5., x + half - 5.] {
                        m.disc("metal", at(r, y - 0.3, z[1] - 2.2), at(r, y + 0.3, z[1] - 2.2), 1.);
                    }
                }
                let h = (z[0] + z[1]) * 0.5;
                let bar = [
                    at(l - half + 4., 0.6, h),
                    at(l - half + 4., 1.7, h),
                    at(l - 4., 1.7, h),
                    at(l - 4., 0.6, h),
                ];
                m.tube("metal", &bend(&bar, 0.6), 0.35, 8);
            }
            Pane::Grid(cols, rows) | Pane::GridDoor(cols, rows) => {
                let door = matches!(kind, Pane::GridDoor(..));
                m.block("glass", [0.5, l - 0.5], [-0.12, 0.12], [z[0] + 0.5, z[1] - 0.5]);
                for x in [[0., 1.1], [l - 1.1, l]] {
                    m.block("frame", x, [-0.7, 0.7], z);
                }
                for y in [[z[0], z[0] + 1.1], [z[1] - 1.1, z[1]]] {
                    m.block("frame", [1.1, l - 1.1], [-0.7, 0.7], y);
                }
                for i in 1..cols {
                    let x = l * i as f64 / cols as f64;
                    m.block("frame", [x - 0.4, x + 0.4], [-0.45, 0.45], [z[0] + 1.1, z[1] - 1.1]);
                }
                for i in 1..rows {
                    let y = lerp(z[0], z[1], i as f64 / rows as f64);
                    m.block("frame", [1.1, l - 1.1], [-0.4, 0.4], [y - 0.4, y + 0.4]);
                }
                if door {
                    grab(m, l - 0.6);
                    swing(m, true);
                }
            }
            Pane::Fluted => {
                m.block("metal", [0., l], [-0.6, 0.6], [z[0], z[0] + 0.8]);
                m.block("metal", [0., l], [-0.6, 0.6], [z[1] - 0.5, z[1] + 0.3]);
                let n = (l / 1.5).round() as usize;
                let edge = |s: f64| {
                    (0..=n * 2).map(move |i| {
                        let y = if i % 2 == 0 { 0.12 } else { 0.34 };
                        [l * i as f64 / (n * 2) as f64, s * y]
                    })
                };
                let q: Vec<P2> = edge(-1.).chain(edge(1.).rev()).collect();
                m.prism("glass", &q, z[0] + 0.4, z[1] - 0.2);
            }
        }
    });
}

/// Rain head on a wall arm. The wall is at y = 0.
fn rain_head(m: &mut Mesh, x: f64, z: f64, size: f64, square: bool, reach: f64) {
    m.disc("metal", at(x, 0., z), at(x, 0.35, z), 1.2);
    let arm = [at(x, 0.2, z), at(x, reach, z), at(x, reach, z - 2.6)];
    m.tube("metal", &bend(&arm, 1.6), 0.42, 10);
    plate(m, [x, reach], z - 3.2, size, square);
}
fn plate(m: &mut Mesh, c: P2, z: f64, size: f64, square: bool) {
    let r = size * 0.5;
    if square {
        m.soft(
            "metal",
            [c[0] - r, c[0] + r],
            [c[1] - r, c[1] + r],
            [z, z + 0.45],
            0.4,
        );
    } else {
        let q = [[r * 0.94, z], [r, z + 0.12], [r, z + 0.4], [r * 0.3, z + 0.75], [0.6, z + 1.]];
        m.lathe("metal", c, &q, 24);
    }
    m.disc("rubber", at(c[0], c[1], z - 0.06), at(c[0], c[1], z + 0.1), r * 0.8);
}
fn wall_head(m: &mut Mesh, x: f64, z: f64) {
    m.disc("metal", at(x, 0., z), at(x, 0.35, z), 1.2);
    let arm = [at(x, 0.2, z), at(x, 3., z), at(x, 6., z - 3.2)];
    m.tube("metal", &bend(&arm, 1.5), 0.42, 10);
    m.tilt(at(x, 6., z - 3.), 0.6, |m| {
        let q = [[1.9, -3.2], [2.1, -2.9], [1.8, -2.], [0.8, -0.8], [0.6, 0.2]];
        m.lathe("metal", [0., 0.], &q, 18);
    });
}
fn valve(m: &mut Mesh, x: f64, z: f64, kind: usize) {
    match kind % 4 {
        0 => {
            m.disc("metal", at(x, 0., z), at(x, 0.4, z), 3.);
            m.disc("metal", at(x, 0.3, z), at(x, 2., z), 1.);
            let lever = [at(x, 1.7, z), at(x + 1.4, 2.1, z - 2.7)];
            m.tube("metal", &lever, 0.34, 8);
        }
        1 => {
            let (x, z) = ([x - 2.8, x + 2.8], [z - 2.8, z + 2.8]);
            m.block("metal", x, [0., 0.35], z);
            let c = [(x[0] + x[1]) * 0.5, (z[0] + z[1]) * 0.5];
            m.block("metal", [c[0] - 0.8, c[0] + 0.8], [0.3, 1.8], [c[1] - 0.8, c[1] + 0.8]);
            m.block("metal", [c[0] - 0.35, c[0] + 0.35], [1.3, 1.9], [c[1] - 3.4, c[1]]);
        }
        2 => {
            m.disc("metal", at(x, 0., z), at(x, 0.35, z), 1.8);
            m.disc("metal", at(x, 0.3, z), at(x, 1.6, z), 0.6);
            m.rod("metal", at(x - 1.7, 1.7, z), at(x + 1.7, 1.7, z), 0.3);
            m.rod("metal", at(x, 1.7, z - 1.7), at(x, 1.7, z + 1.7), 0.3);
        }
        _ => {
            m.rod("metal", at(x - 5.5, 2., z), at(x + 5.5, 2., z), 0.85);
            for s in [-1., 1.] {
                m.disc("metal", at(x + s * 3., 0., z), at(x + s * 3., 0.35, z), 1.25);
                m.rod("metal", at(x + s * 3., 0.2, z), at(x + s * 3., 2., z), 0.55);
                m.disc("metal", at(x + s * 5.4, 2., z), at(x + s * 7., 2., z), 1.05);
            }
        }
    }
}
fn slide_bar(m: &mut Mesh, x: f64, z: f64, h: f64) {
    m.rod("metal", at(x, 2.2, z), at(x, 2.2, z + h), 0.36);
    for y in [z + 1., z + h - 1.] {
        m.disc("metal", at(x, 0., y), at(x, 0.3, y), 0.9);
        m.rod("metal", at(x, 0.2, y), at(x, 2.2, y), 0.42);
    }
    let y = z + h - 5.;
    m.soft("metal", [x - 0.7, x + 0.7], [1.5, 3.4], [y - 0.8, y + 0.8], 0.4);
    m.tilt(at(x, 3.4, y - 3.), 0.35, |m| {
        let q = [[0.4, 0.], [0.5, 1.], [0.45, 5.], [0.55, 6.6]];
        m.lathe("metal", [0., 0.], &q, 10);
        m.disc("metal", at(0., -0.2, 7.4), at(0., 0.8, 7.2), 1.9);
        m.disc("rubber", at(0., 0.7, 7.2), at(0., 0.86, 7.17), 1.5);
    });
    let hose = [
        at(x, 3.4, y - 3.),
        at(x + 0.6, 3.6, z - 2.),
        at(x + 2.6, 3., z - 7.),
        at(x + 4.4, 2., z - 2.),
        at(x + 4.4, 0.4, z + 1.),
    ];
    m.tube("metal", &bend(&hose, 5.), 0.24, 6);
    m.disc("metal", at(x + 4.4, 0., z + 1.), at(x + 4.4, 0.35, z + 1.), 0.9);
}
fn spray_column(m: &mut Mesh, x: f64, z: f64, size: f64, square: bool) {
    valve(m, x, z, 3);
    let path = [at(x, 2., z), at(x, 2., z + 38.), at(x, 15., z + 38.), at(x, 15., z + 35.)];
    m.tube("metal", &bend(&path, 3.), 0.45, 10);
    m.rod("metal", at(x, 0., z + 30.), at(x, 2., z + 30.), 0.4);
    plate(m, [x, 15.], z + 34.6, size, square);
    m.soft("metal", [x - 0.8, x + 0.8], [1.4, 3.4], [z + 17.2, z + 18.8], 0.4);
    m.rod("metal", at(x, 3.4, z + 14.), at(x, 4.2, z + 21.), 0.5);
    m.disc("metal", at(x, 4., z + 21.6), at(x, 4.9, z + 21.3), 1.8);
    let hose = [
        at(x, 3.4, z + 14.),
        at(x - 1., 3.8, z - 4.),
        at(x - 3., 3., z - 5.),
        at(x - 3., 2., z - 0.4),
    ];
    m.tube("metal", &bend(&hose, 3.), 0.24, 6);
}
fn body_jet(m: &mut Mesh, x: f64, z: f64, square: bool) {
    if square {
        m.block("metal", [x - 2.1, x + 2.1], [0., 0.35], [z - 2.1, z + 2.1]);
    } else {
        m.disc("metal", at(x, 0., z), at(x, 0.35, z), 2.1);
    }
    m.disc("metal", at(x, 0.3, z), at(x, 1., z), 1.3);
    m.disc("rubber", at(x, 0.9, z), at(x, 1.08, z), 1.);
}
fn tower(m: &mut Mesh, x: f64, z: f64) {
    m.soft("accent", [x - 4., x + 4.], [0., 1.8], [z, z + 52.], 0.6);
    m.soft("accent", [x - 4., x + 4.], [0., 16.], [z + 50.5, z + 52.], 0.5);
    m.block("rubber", [x - 3., x + 3.], [6., 15.], [z + 50.35, z + 50.6]);
    for i in 0..4 {
        for s in [-1., 1.] {
            let h = z + 14. + i as f64 * 7.;
            m.disc("metal", at(x + s * 2., 1.7, h), at(x + s * 2., 2.2, h), 0.85);
        }
    }
    for h in [z + 4., z + 8.5] {
        m.disc("metal", at(x, 1.7, h), at(x, 3.2, h), 1.2);
    }
    m.soft("metal", [x + 2., x + 3.4], [1.7, 3.], [z + 5., z + 13.], 0.4);
}
/// Complete set of fittings on a wall at y = 0, centered on x.
fn fittings(m: &mut Mesh, kind: usize, x: f64, floor: f64) {
    let z = floor + 42.;
    match kind % 6 {
        0 => {
            wall_head(m, x, floor + 78.);
            valve(m, x, z, 0);
        }
        1 => {
            rain_head(m, x, floor + 79., 9., false, 13.);
            slide_bar(m, x + 8., floor + 40., 26.);
            valve(m, x - 2., z, 1);
        }
        2 => spray_column(m, x, floor + 40., 9., false),
        3 => {
            rain_head(m, x, floor + 79., 11., true, 14.);
            valve(m, x - 4., z, 1);
            valve(m, x - 4., z + 8., 1);
            slide_bar(m, x + 6., floor + 38., 24.);
        }
        4 => tower(m, x, floor + 26.),
        _ => {
            rain_head(m, x, floor + 79., 10., false, 13.);
            valve(m, x, z, 0);
            for h in [floor + 30., floor + 52., floor + 62.] {
                body_jet(m, x - 7., h, false);
                body_jet(m, x + 7., h, false);
            }
        }
    }
}
fn grab_bar(m: &mut Mesh, a: P3, b: P3) {
    let end = |p: P3| at(p[0], 0., p[2]);
    m.tube("metal", &bend(&[end(a), a, b, end(b)], 1.4), 0.62, 10);
    for p in [a, b] {
        m.disc("metal", end(p), at(p[0], 0.25, p[2]), 1.5);
    }
}
fn slats(m: &mut Mesh, x: P2, y: P2, z: f64, n: usize) {
    let w = (x[1] - x[0]) / n as f64;
    for i in 0..n {
        let a = x[0] + w * i as f64;
        m.soft("wood", [a + 0.15, a + w - 0.15], y, [z, z + 1.1], 0.2);
    }
}
fn linear_drain(m: &mut Mesh, x: P2, y: f64, z: f64) {
    m.block("metal", x, [y - 1.3, y + 1.3], [z, z + 0.12]);
    let n = ((x[1] - x[0]) / 1.6) as usize;
    for i in 0..n {
        let a = x[0] + 0.6 + (x[1] - x[0] - 1.2) * i as f64 / n as f64;
        m.block("rubber", [a, a + 0.6], [y - 0.8, y + 0.8], [z + 0.08, z + 0.18]);
    }
}
fn drain(m: &mut Mesh, x: f64, y: f64, z: f64) {
    m.disc("metal", at(x, y, z), at(x, y, z + 0.15), 2.1);
    for i in -2..=2 {
        let o = i as f64 * 0.7;
        m.block(
            "rubber",
            [x + o - 0.16, x + o + 0.16],
            [y - 1.2, y + 1.2],
            [z + 0.1, z + 0.2],
        );
    }
}
/// Shower receptor with a raised lip and a shallow well.
fn receptor(m: &mut Mesh, q: &[P2], h: f64, lip: f64) {
    let rings = [
        lift(q, 0.),
        lift(q, h - 0.4),
        lift(&inset(q, 0.4), h),
        lift(&inset(q, lip), h),
        lift(&inset(q, lip + 0.8), h - 1.2),
        lift(&inset(q, lip + 5.), h - 1.6),
    ];
    m.loft("pan", &rings, false);
}

#[derive(Clone, Copy, PartialEq)]
enum Base {
    Pan,
    Tile,
    Flat,
}
#[derive(Clone, Copy)]
enum Front {
    Curtain,
    Hinged(f64),
    Slide,
    Bifold,
    Screen(f64),
    Fluted(f64),
    Gap(f64),
    Grid(f64),
    GridHinged,
    Corner,
    Half,
    Pony(f64),
}
#[derive(Clone, Copy)]
struct Shower {
    w: f64,
    d: f64,
    h: f64,
    base: Base,
    /// Left and right sides are walls. Otherwise the side is glass.
    left: bool,
    right: bool,
    back: bool,
    fit: usize,
    fit_side: bool,
    niche: f64,
    bench: usize,
    front: Front,
    steam: bool,
}
const PLAIN: Shower = Shower {
    w: 36.,
    d: 36.,
    h: 82.,
    base: Base::Pan,
    left: true,
    right: true,
    back: true,
    fit: 0,
    fit_side: false,
    niche: 0.,
    bench: 0,
    front: Front::Hinged(26.),
    steam: false,
};

fn niche_wall(m: &mut Mesh, x: P2, y: P2, z: P2, hole: Option<(P2, P2)>) {
    let Some((hx, hz)) = hole else {
        return m.block("walls", x, y, z);
    };
    m.block("walls", [x[0], hx[0]], y, z);
    m.block("walls", [hx[1], x[1]], y, z);
    m.block("walls", hx, y, [z[0], hz[0]]);
    m.block("walls", hx, y, [hz[1], z[1]]);
    m.block("walls", hx, [y[0], y[0] + 0.5], hz);
    m.block("curb", hx, [y[0] + 0.5, y[1] + 0.25], [hz[0], hz[0] + 0.7]);
    if hz[1] - hz[0] > 20. {
        let c = (hz[0] + hz[1]) * 0.5;
        m.block("curb", hx, [y[0] + 0.5, y[1] - 0.2], [c, c + 0.6]);
    }
}
fn curtain(m: &mut Mesh, x: P2, y: f64, z: P2) {
    m.rod("metal", at(x[0], y, z[1] + 1.4), at(x[1], y, z[1] + 1.4), 0.5);
    for (e, s) in [(x[0], 1.), (x[1], -1.)] {
        m.disc("metal", at(e, y, z[1] + 1.4), at(e + s * 0.5, y, z[1] + 1.4), 1.2);
    }
    cloth(m, "curtain", [x[0] + 1., lerp(x[0], x[1], 0.62)], y, z, 3.2, 1.1);
    let n = 7;
    for i in 0..n {
        let a = lerp(x[0] + 2., lerp(x[0], x[1], 0.62) - 1., i as f64 / (n - 1) as f64);
        let ring: Vec<P3> = (0..8)
            .map(|k| {
                let (s, c) = (TAU * k as f64 / 8.).sin_cos();
                at(a, y + 0.85 * c, z[1] + 1.2 + 0.95 * s)
            })
            .collect();
        m.hoop("metal", &ring, 0.1, 5);
    }
}
/// Hanging fabric with folds.
fn cloth(m: &mut Mesh, slot: &'static str, x: P2, y: f64, z: P2, fold: f64, depth: f64) {
    let n = ((x[1] - x[0]) / fold * 4.).ceil() as usize;
    let edge = |s: f64, open: f64| {
        (0..=n).map(move |i| {
            let wave = (i as f64 * FRAC_PI_2).sin() * depth * open;
            [lerp(x[0], x[1], i as f64 / n as f64), y + wave + s * 0.09]
        })
    };
    let ring = |open: f64| -> Vec<P2> { edge(-1., open).chain(edge(1., open).rev()).collect() };
    m.loft(
        slot,
        &[
            lift(&ring(1.), z[0]),
            lift(&ring(0.85), lerp(z[0], z[1], 0.5)),
            lift(&ring(0.55), z[1]),
        ],
        false,
    );
}

fn draw_shower(m: &mut Mesh, s: Shower) {
    let (a, b) = (s.w * 0.5, s.d * 0.5);
    let t = 1.5;
    let back = if s.niche > 0. { 4. } else { t };
    let floor = match s.base {
        Base::Pan => {
            receptor(m, &rect(-a, a, -b, b), 4., 2.6);
            2.4
        }
        Base::Tile => {
            m.block("pan", [-a, a], [-b, b], [0., 1.5]);
            m.soft("curb", [-a, a], [b - 4.5, b], [1.4, 5.], 0.4);
            1.5
        }
        Base::Flat => {
            m.block("pan", [-a, a], [-b, b], [0., 0.75]);
            0.75
        }
    };
    let rim = match s.base {
        Base::Pan => 4.,
        Base::Tile => 5.,
        Base::Flat => 0.75,
    };
    let (x0, x1) = (
        if s.left { -a + t } else { -a + 2.4 },
        if s.right { a - t } else { a - 2.4 },
    );
    let y0 = if s.back { -b + back } else { -b + 2.4 };
    if s.base == Base::Flat {
        linear_drain(m, [x0 + 3., x1 - 3.], y0 + 4., floor - 0.02);
    } else {
        drain(m, 0., -1., floor - 0.05);
    }
    if s.back {
        let hole = (s.niche > 0.).then(|| {
            let c = if s.bench == 1 { a * 0.35 } else { -a * 0.3 };
            ([c - s.niche * 0.5, c + s.niche * 0.5], [floor + 42., floor + 56.])
        });
        let base = if s.base == Base::Pan { 3.9 } else { floor - 0.1 };
        niche_wall(m, [-a, a], [-b, -b + back], [base, s.h], hole);
    }
    let side = |m: &mut Mesh, x: P2| {
        let base = if s.base == Base::Pan { 3.9 } else { floor - 0.1 };
        let y = if s.back { -b + back } else { -b };
        m.block("walls", x, [y, b], [base, s.h]);
        m.block("metal", [x[0], x[1]], [b - 0.35, b], [rim, s.h + 0.02]);
    };
    if s.left {
        side(m, [-a, -a + t]);
    }
    if s.right {
        side(m, [a - t, a]);
    }
    match s.bench {
        1 => {
            let q = [
                [x0, y0],
                [x0 + 17., y0],
                [x0 + 16.5, y0 + 1.5],
                [x0 + 1.5, y0 + 16.5],
                [x0, y0 + 17.],
            ];
            m.prism("walls", &q, floor, floor + 17.);
            m.prism(
                "curb",
                &q.map(|p| [p[0] + (p[0] - x0) * 0.05, p[1] + (p[1] - y0) * 0.05]),
                floor + 17.,
                floor + 18.2,
            );
        }
        2 => {
            m.block("walls", [x0, x1], [y0, y0 + 13.5], [floor, floor + 17.]);
            m.soft("curb", [x0, x1], [y0, y0 + 14.2], [floor + 16.9, floor + 18.2], 0.3);
        }
        3 => {
            m.place(at(x0, 2., floor), -FRAC_PI_2, |m| {
                slats(m, [-8., 8.], [0.6, 15.], 17., 7);
                for x in [-6., 6.] {
                    m.block("metal", [x - 0.6, x + 0.6], [0., 14.], [16.2, 17.]);
                    m.rod("metal", at(x, 13., 16.3), at(x, 0.2, 9.), 0.4);
                }
            });
        }
        4 => {
            // Folding seat, support bars and a hand shower within reach.
            m.place(at(x0, -b * 0.25, floor), -FRAC_PI_2, |m| {
                m.soft("seat", [-9., 9.], [1., 16.], [16.8, 18.3], 1.8);
                for x in [-7., 7.] {
                    m.rod("metal", at(x, 14., 17.), at(x, 0.2, 10.), 0.45);
                }
            });
            m.place(at(0., y0, floor), 0., |m| {
                let r = (x1 - x0) * 0.5 - 4.;
                grab_bar(m, at(-r, 2., 34.), at(r, 2., 34.));
            });
            m.place(at(x1, 0., floor), FRAC_PI_2, |m| {
                let r = b - 5.;
                grab_bar(m, at(-r, 2., 34.), at(r, 2., 34.));
            });
        }
        _ => {}
    }
    let (o, turn) = if s.fit_side {
        (at(x1, y0 * 0.15, 0.), FRAC_PI_2)
    } else {
        (at(if s.bench == 1 { a * 0.25 } else { 0. }, y0, 0.), 0.)
    };
    m.place(o, turn, |m| {
        fittings(m, s.fit, 0., floor);
        if s.w >= 72. && !s.fit_side && !matches!(s.front, Front::Screen(_)) {
            wall_head(m, a * 0.6, floor + 78.);
            valve(m, a * 0.6, floor + 42., 0);
        }
    });
    let y = b - 2.2;
    let top = if s.steam { s.h - 1. } else { s.h - 4. };
    let z = [rim, top];
    let g0 = if s.left { x0 } else { -a + 2.2 };
    let g1 = if s.right { x1 } else { a - 2.2 };
    let stay = |m: &mut Mesh, x: f64| {
        m.rod("metal", at(x, y, top - 0.6), at(x, y0, top - 0.6), 0.35);
        m.soft("metal", [x - 0.7, x + 0.7], [y - 0.6, y + 0.6], [top - 1.4, top + 0.2], 0.2);
    };
    match s.front {
        Front::Curtain => curtain(m, [g0, g1], y, [rim + 2., s.h - 6.]),
        Front::Hinged(door) => {
            let split = (g1 - door).max(g0);
            if split > g0 + 3. {
                pane(m, [g0, y], [split, y], z, Pane::Fixed);
                pane(m, [split, y], [g1, y], z, Pane::Door(!s.right));
            } else {
                pane(m, [g0, y], [g1, y], z, Pane::Door(!s.right));
            }
        }
        Front::Slide => pane(m, [g0, y], [g1, y], [rim, top - 1.], Pane::Slider),
        Front::Bifold => {
            // Drawn partly folded, to show how the leaves clear the opening.
            let l = (g1 - g0) * 0.5;
            let fold = [g0 + l * 0.9, y - l * 0.43];
            m.block("metal", [g0, g1], [y - 0.8, y + 0.8], [top, top + 1.4]);
            pane(m, [g0, y], fold, z, Pane::Fixed);
            pane(m, fold, [g0 + l * 1.8, y], z, Pane::Fixed);
            m.soft(
                "metal",
                [fold[0] - 0.7, fold[0] + 0.7],
                [fold[1] - 0.7, fold[1] + 0.7],
                [40., 48.],
                0.3,
            );
        }
        Front::Screen(l) => {
            pane(m, [g0, y], [g0 + l, y], z, Pane::Fixed);
            stay(m, g0 + l - 1.);
        }
        Front::Fluted(l) => {
            pane(m, [g0, y], [g0 + l, y], z, Pane::Fluted);
            stay(m, g0 + l - 1.);
        }
        Front::Gap(l) => {
            pane(m, [g0, y], [g0 + l, y], z, Pane::Fixed);
            pane(m, [g1 - l, y], [g1, y], z, Pane::Fixed);
            m.rod("metal", at(g0, y, top + 0.4), at(g1, y, top + 0.4), 0.45);
        }
        Front::Grid(l) => pane(
            m,
            [g0, y],
            [g0 + l, y],
            z,
            Pane::Grid((l / 11.).round() as usize, 4),
        ),
        Front::GridHinged => {
            let split = g1 - 26.;
            if split > g0 + 6. {
                let cols = ((split - g0) / 12.).round().max(1.) as usize;
                pane(m, [g0, y], [split, y], z, Pane::Grid(cols, 5));
            }
            pane(m, [split.max(g0), y], [g1, y], z, Pane::GridDoor(2, 5));
        }
        Front::Corner => {
            pane(m, [g0, y], [g1, y], [rim, top - 1.], Pane::Slider);
        }
        Front::Half => {
            let c = (g0 + g1) * 0.5;
            pane(m, [g0, y], [c, y], [rim, 36.], Pane::Door(true));
            pane(m, [c, y], [g1, y], [rim, 36.], Pane::Door(false));
        }
        Front::Pony(l) => {
            m.block("walls", [g0, g0 + l], [b - 4.4, b], [rim, 40.]);
            m.soft("curb", [g0, g0 + l], [b - 4.8, b], [39.9, 41.2], 0.3);
            pane(m, [g0, y], [g0 + l, y], [41.2, top], Pane::Fixed);
        }
    }
    let slide = matches!(s.front, Front::Corner);
    for (glass, p, q) in [
        (!s.right, [g1, y - 0.3], [g1, y0]),
        (!s.left, [g0, y0], [g0, y - 0.3]),
    ] {
        if glass {
            let kind = if slide { Pane::Slider } else { Pane::Fixed };
            let kind = if matches!(s.front, Front::Grid(_) | Front::GridHinged) {
                Pane::Grid((s.d / 12.).round() as usize, 5)
            } else {
                kind
            };
            pane(m, p, q, if slide { [rim, top - 1.] } else { z }, kind);
        }
    }
    if !s.back {
        pane(m, [g1, y0], [g0, y0], z, Pane::Fixed);
    }
    if s.steam {
        m.block("walls", [-a, a], [-b, b], [s.h, s.h + 1.5]);
        m.place(at(x0, b * 0.2, floor), -FRAC_PI_2, |m| {
            m.soft("metal", [-2., 2.], [0., 2.2], [9., 12.], 0.5);
            m.soft("metal", [-2.4, 2.4], [0., 0.7], [46., 52.], 0.5);
            m.block("screen", [-1.7, 1.7], [0.6, 0.8], [48., 51.]);
        });
        m.disc("light", at(0., 0., s.h - 0.25), at(0., 0., s.h + 0.1), 2.6);
    }
}

/// Glass bent to a radius, with a rail at each end.
fn curved_pane(m: &mut Mesh, c: P2, r: f64, a: P2, z: P2) {
    let n = 12;
    m.prism("glass", &strip(c, r - 0.19, r + 0.19, a[0], a[1], n), z[0], z[1]);
    m.prism("metal", &strip(c, r - 0.8, r + 0.8, a[0], a[1], n), z[0], z[0] + 1.);
    m.prism("metal", &strip(c, r - 0.8, r + 0.8, a[0], a[1], n), z[1], z[1] + 1.3);
}
fn neo_angle(m: &mut Mesh, s: f64, side: f64, fit: usize) {
    let a = s * 0.5;
    let q = [[-a, -a], [a, -a], [a, side - a], [side - a, a], [-a, a]];
    receptor(m, &q, 4., 2.8);
    drain(m, -3., -3., 2.4);
    m.block("walls", [-a, a], [-a, -a + 1.5], [3.9, 82.]);
    m.block("walls", [-a, -a + 1.5], [-a + 1.5, a], [3.9, 82.]);
    let g = inset(&q, 2.2);
    let z = [4., 78.];
    pane(m, [g[4][0], g[4][1]], g[3], z, Pane::Fixed);
    pane(m, g[3], g[2], z, Pane::Door(true));
    pane(m, g[2], [g[1][0], -a + 1.5], z, Pane::Fixed);
    m.place(at(-2., -a + 1.5, 0.), 0., |m| fittings(m, fit, 0., 2.4));
    corner_shelves(m, -a + 1.5, -a + 1.5, 46.);
}
fn corner_shelves(m: &mut Mesh, x: f64, y: f64, z: f64) {
    for h in [z, z + 13.] {
        let mut q = vec![[x, y]];
        q.extend(strip([x, y], 1., 8., 0., FRAC_PI_2, 5).into_iter().take(6));
        m.prism("curb", &q, h, h + 0.6);
    }
}
fn quadrant(m: &mut Mesh, w: f64, d: f64, fit: usize) {
    let (a, b) = (w * 0.5, d * 0.5);
    let r = 21.;
    let c = [a - r, b - r];
    let mut q = vec![[-a, -b], [a, -b]];
    q.extend((0..=12).map(|i| {
        let (s, k) = (FRAC_PI_2 * i as f64 / 12.).sin_cos();
        [c[0] + r * k, c[1] + r * s]
    }));
    q.push([-a, b]);
    receptor(m, &q, 4., 2.8);
    drain(m, -2., -2., 2.4);
    m.block("walls", [-a, a], [-b, -b + 1.5], [3.9, 82.]);
    m.block("walls", [-a, -a + 1.5], [-b + 1.5, b], [3.9, 82.]);
    let z = [4., 76.];
    curved_pane(m, c, r - 2.2, [0., FRAC_PI_2], z);
    pane(m, [-a + 1.5, b - 2.2], [c[0], b - 2.2], z, Pane::Fixed);
    pane(m, [a - 2.2, c[1]], [a - 2.2, -b + 1.5], z, Pane::Fixed);
    for t in [FRAC_PI_2 * 0.44, FRAC_PI_2 * 0.56] {
        let (s, k) = t.sin_cos();
        let p = |r: f64, z: f64| at(c[0] + r * k, c[1] + r * s, z);
        let path = [p(r - 2., 34.), p(r - 0.7, 34.), p(r - 0.7, 48.), p(r - 2., 48.)];
        m.tube("metal", &bend(&path, 0.7), 0.3, 8);
    }
    m.place(at(-3., -b + 1.5, 0.), 0., |m| fittings(m, fit, 0., 2.4));
    corner_shelves(m, -a + 1.5, -b + 1.5, 46.);
}
/// One-piece unit with molded walls, shelves and a seat.
fn molded_shower(m: &mut Mesh, w: f64, d: f64, seats: usize) {
    let (a, b) = (w * 0.5, d * 0.5);
    receptor(m, &rect(-a, a, -b, b), 4.5, 3.);
    drain(m, 0., -1., 2.9);
    let r = 5.;
    // Inside and outside of the wall, open to the front.
    let mut q = vec![[-a, b], [-a, -b], [a, -b], [a, b], [a - 2., b]];
    for (c, a0) in [([a - 2. - r, -b + 2. + r], 0.), ([-a + 2. + r, -b + 2. + r], -FRAC_PI_2)] {
        q.extend((0..=5).map(|i| {
            let (s, k) = (a0 - FRAC_PI_2 * i as f64 / 5.).sin_cos();
            [c[0] + r * k, c[1] + r * s]
        }));
    }
    q.push([-a + 2., b]);
    m.prism("shell", &q, 4.4, 77.);
    for (s, on) in [(-1., seats > 0), (1., seats > 1)] {
        let x = [(a - 2.2) * s, (a - 14.) * s];
        let (x0, x1) = (x[0].min(x[1]), x[0].max(x[1]));
        if on {
            m.soft("shell", [x0, x1], [-b + 2.2, b - 6.], [3., 19.], 2.5);
        }
        let (x0, x1) = (x0.max((a - 9.) * s), x1.min((a - 2.2) * s).max(x0 + 5.));
        for z in [38., 50.] {
            m.soft("shell", [x0.min(x1 - 5.), x1], [-b + 2.2, -b + 9.], [z, z + 1.2], 1.);
        }
    }
    m.place(at(0., -b + 2., 0.), 0., |m| fittings(m, 0, 0., 3.));
    m.rod("metal", at(-a + 2., b - 3., 75.), at(a - 2., b - 3., 75.), 0.5);
}

fn showers(c: &mut Catalog) {
    let mut n = 0;
    let mut add = |c: &mut Catalog, key: &str, title: &str, note: &str, s: Shower, cost: f64| {
        let (tile, pan, metal) = TILES[n % TILES.len()];
        n += 1;
        let pan = if s.base == Base::Pan { "plastic-white" } else { pan };
        let mut paint = vec![("walls", tile), ("pan", pan), ("metal", metal)];
        if matches!(s.front, Front::Grid(_) | Front::GridHinged) {
            paint[2].1 = "metal-black";
        }
        let it = item(
            format!("shower-{key}-{}x{}", s.w, s.d),
            format!("Shower, {title} {}\" x {}\"", s.w, s.d),
            SHOWERS,
        )
        .family("shower-assembly")
        .paint(&paint)
        .words(PLUMB_WORDS)
        .note(note)
        .water(48., (s.d * 0.5).min(18.), 2.)
        .cost(cost + s.w * s.d * 0.45)
        .nominal(s.w, s.d);
        let it = if s.back { it } else { it.island() };
        c.add(it, |m| draw_shower(m, s));
    };
    for (i, (w, d)) in [(32., 32.), (36., 36.), (42., 36.), (48., 36.), (48., 42.), (54., 36.), (60., 36.)]
        .into_iter()
        .enumerate()
    {
        let s = Shower {
            w,
            d,
            base: if i % 2 == 0 { Base::Tile } else { Base::Pan },
            fit: i % 4,
            fit_side: w > 45.,
            niche: if w >= 42. { 14. } else { 0. },
            ..PLAIN
        };
        add(c, "alcove-hinged", "Alcove Hinged Door", "Three tiled walls, frameless hinged door", s, 1500.);
    }
    for (i, (w, d)) in [(44., 32.), (48., 34.), (48., 36.), (54., 34.), (60., 30.), (60., 32.), (60., 36.), (72., 36.)]
        .into_iter()
        .enumerate()
    {
        let s = Shower {
            w,
            d,
            fit: [0, 1, 2, 5][i % 4],
            fit_side: true,
            niche: if i % 2 == 0 { 24. } else { 0. },
            front: Front::Slide,
            ..PLAIN
        };
        add(c, "alcove-sliding", "Alcove Sliding Doors", "Three tiled walls, bypass glass on rollers", s, 1450.);
    }
    for (i, (w, d)) in [(30., 30.), (32., 32.), (36., 32.), (36., 36.)].into_iter().enumerate() {
        let s = Shower { w, d, fit: i % 3, front: Front::Bifold, ..PLAIN };
        add(c, "alcove-bifold", "Alcove Folding Door", "Space-saving bifold glass door, shown ajar", s, 1300.);
    }
    for (i, (w, d)) in [(36., 36.), (48., 36.), (60., 32.), (60., 36.)].into_iter().enumerate() {
        let s = Shower {
            w,
            d,
            fit: i % 3,
            fit_side: i > 1,
            bench: if i == 3 { 1 } else { 0 },
            front: Front::Curtain,
            ..PLAIN
        };
        add(c, "alcove-curtain", "Alcove Curtain", "Three tiled walls, rod and fabric curtain", s, 900.);
    }
    for (i, (w, d)) in [(48., 36.), (54., 36.), (60., 32.), (60., 42.), (66., 36.), (72., 36.), (72., 42.), (84., 42.)]
        .into_iter()
        .enumerate()
    {
        let s = Shower {
            w,
            d,
            base: Base::Flat,
            fit: [3, 1, 2, 5][i % 4],
            niche: if i % 2 == 1 { 28. } else { 0. },
            bench: if w > 70. { 3 } else { 0 },
            front: Front::Screen((w * 0.6).min(48.)),
            ..PLAIN
        };
        add(c, "walk-in", "Walk-In Fixed Screen", "Curbless floor, linear drain, single glass screen", s, 2900.);
    }
    for (i, (w, d)) in [(60., 36.), (72., 36.), (72., 42.)].into_iter().enumerate() {
        let s = Shower { w, d, base: Base::Flat, fit: 3 - i, front: Front::Gap(w * 0.29), ..PLAIN };
        add(c, "walk-in-center", "Walk-In Center Opening", "Curbless floor between two fixed screens", s, 3100.);
    }
    for (i, (w, d)) in [(54., 36.), (60., 36.), (72., 42.)].into_iter().enumerate() {
        let s = Shower {
            w,
            d,
            base: Base::Flat,
            fit: 1 + i,
            niche: 14.,
            front: Front::Fluted(w * 0.55),
            ..PLAIN
        };
        add(c, "walk-in-fluted", "Walk-In Reeded Glass", "Curbless floor, reeded privacy screen", s, 3300.);
    }
    for (i, (w, d)) in [(36., 36.), (42., 36.), (42., 42.), (48., 36.), (48., 48.), (60., 36.), (60., 42.)]
        .into_iter()
        .enumerate()
    {
        let s = Shower {
            w,
            d,
            right: false,
            base: if i % 2 == 0 { Base::Pan } else { Base::Tile },
            fit: [0, 1, 2, 3][i % 4],
            niche: if i % 2 == 1 { 14. } else { 0. },
            bench: if i == 4 { 1 } else { 0 },
            front: Front::Hinged(27.),
            ..PLAIN
        };
        add(c, "corner-hinged", "Corner Hinged Door", "Two tiled walls, glass return and hinged door", s, 1700.);
    }
    for (i, (w, d)) in [(32., 32.), (36., 36.), (40., 40.), (48., 32.)].into_iter().enumerate() {
        let s = Shower { w, d, right: false, fit: i, front: Front::Corner, ..PLAIN };
        add(c, "corner-sliding", "Corner Entry Sliding", "Two tiled walls, sliding glass on both open sides", s, 1500.);
    }
    for (i, (w, d)) in [(42., 36.), (48., 36.), (60., 36.), (60., 42.)].into_iter().enumerate() {
        let s = Shower {
            w,
            d,
            right: i % 2 == 0,
            base: Base::Tile,
            fit: 3 - i,
            front: Front::GridHinged,
            ..PLAIN
        };
        add(c, "grid-hinged", "Black Grid Hinged Door", "Steel-look divided glass door", s, 2400.);
    }
    for (i, (w, d)) in [(48., 36.), (60., 36.), (72., 42.)].into_iter().enumerate() {
        let s = Shower { w, d, base: Base::Flat, fit: 1 + i, front: Front::Grid(w * 0.6), ..PLAIN };
        add(c, "grid-screen", "Black Grid Walk-In", "Curbless floor, steel-look divided screen", s, 2600.);
    }
    for (i, (w, d)) in [(48., 36.), (60., 36.), (60., 42.), (72., 48.)].into_iter().enumerate() {
        let s = Shower {
            w,
            d,
            h: 88.,
            base: Base::Tile,
            fit: [1, 5, 3, 5][i],
            fit_side: i % 2 == 1,
            niche: 14.,
            bench: 2,
            front: Front::Hinged(28.),
            steam: true,
            ..PLAIN
        };
        add(c, "steam", "Steam Room", "Sealed ceiling, tiled bench, steam head and control", s, 5200.);
    }
    for (i, (w, d, front, title)) in [
        (36., 36., Front::Curtain, "transfer"),
        (60., 30., Front::Curtain, "roll-in"),
        (60., 36., Front::Half, "half-door"),
        (64., 36., Front::Curtain, "roll-in"),
    ]
    .into_iter()
    .enumerate()
    {
        let s = Shower { w, d, base: Base::Flat, fit: if i == 0 { 0 } else { 1 }, bench: 4, front, ..PLAIN };
        let name = match title {
            "transfer" => "Accessible Transfer",
            "roll-in" => "Accessible Roll-In",
            _ => "Accessible Caregiver Half Door",
        };
        let key = format!("accessible-{title}");
        add(c, &key, name, "Level entry, folding seat, support bars", s, 2700.);
    }
    for (i, (w, d)) in [(72., 34.), (72., 48.), (84., 36.), (96., 48.)].into_iter().enumerate() {
        let s = Shower {
            w,
            d,
            base: Base::Tile,
            fit: [1, 3, 2, 5][i],
            niche: 28.,
            bench: if i % 2 == 1 { 1 } else { 0 },
            front: Front::Gap(w * 0.3),
            ..PLAIN
        };
        add(c, "double", "Double Shower", "Two shower stations with a shared entry", s, 3900.);
    }
    for (i, (w, d)) in [(48., 36.), (60., 36.), (72., 42.)].into_iter().enumerate() {
        let s = Shower {
            w,
            d,
            right: i != 1,
            base: Base::Tile,
            fit: i + 1,
            niche: 14.,
            front: Front::Pony(w * 0.45),
            ..PLAIN
        };
        add(c, "pony-wall", "Half Wall and Glass", "Tiled half wall with glass above, open entry", s, 2500.);
    }
    for (i, (w, d)) in [(48., 36.), (60., 36.), (60., 48.)].into_iter().enumerate() {
        let s = Shower {
            w,
            d,
            left: false,
            right: false,
            base: Base::Flat,
            fit: 1 + i,
            front: Front::Hinged(28.),
            ..PLAIN
        };
        add(c, "peninsula", "Three-Sided Glass", "One tiled wall and glass on three sides", s, 2800.);
    }

    for (i, (s, side)) in [(36., 16.), (38., 17.), (40., 18.), (42., 19.), (48., 24.)].into_iter().enumerate() {
        let (tile, _, metal) = TILES[(i * 3) % 8];
        c.add(
            item(format!("shower-neo-angle-{s}"), format!("Shower, Neo-Angle {s}\""), SHOWERS)
                .family("shower-assembly")
                .paint(&[("walls", tile), ("metal", metal)])
                .words(PLUMB_WORDS)
                .note("Corner receptor with a diagonal hinged door")
                .water(48., 14., 2.)
                .cost(1500. + s * 14.)
                .nominal(s, s),
            |m| neo_angle(m, s, side, i % 3),
        );
    }
    for (i, (w, d)) in [(32., 32.), (34., 34.), (36., 36.), (38., 38.), (40., 40.), (48., 36.)].into_iter().enumerate() {
        let (tile, _, metal) = TILES[(i * 5 + 1) % 8];
        c.add(
            item(
                format!("shower-quadrant-{w}x{d}"),
                format!("Shower, Curved Quadrant {w}\" x {d}\""),
                SHOWERS,
            )
            .family("shower-assembly")
            .paint(&[("walls", tile), ("metal", metal)])
            .words("shower,round,curved,corner,enclosure,assembly")
            .note("Corner receptor with curved sliding glass")
            .water(48., 14., 2.)
            .cost(1400. + w * 15.)
            .nominal(w, d),
            |m| quadrant(m, w, d, i % 3),
        );
    }
    for (w, d, seats) in [(32., 32., 0), (36., 36., 1), (48., 34., 1), (60., 34., 2)] {
        c.add(
            item(
                format!("shower-one-piece-{w}x{d}"),
                format!("Shower, One-Piece Molded {w}\" x {d}\""),
                SHOWERS,
            )
            .family("shower-assembly")
            .words("shower,fiberglass,acrylic,prefabricated,molded,stall")
            .note("Seamless molded walls with shelves and seating")
            .water(48., d * 0.5, 2.)
            .cost(600. + w * 9.)
            .nominal(w, d),
            |m| molded_shower(m, w, d, seats),
        );
    }
    for (w, d, tub) in [(96., 60., 59.), (108., 60., 63.), (120., 72., 67.)] {
        c.add(
            item(
                format!("shower-wet-room-{w}x{d}"),
                format!("Shower, Wet Room with Tub {w}\" x {d}\""),
                SHOWERS,
            )
            .family("shower-assembly")
            .paint(&[("walls", "tile-gray-24"), ("pan", "tile-slate"), ("metal", "metal-black")])
            .words("shower,wet room,freestanding tub,bathtub,open,luxury,assembly")
            .note("Open tiled room with rain shower and freestanding tub")
            .water(48., 18., 2.)
            .cost(8500. + w * 20.)
            .nominal(w, d),
            |m| {
                let (a, b) = (w * 0.5, d * 0.5);
                m.block("pan", [-a, a], [-b, b], [0., 0.75]);
                niche_wall(
                    m,
                    [-a, a],
                    [-b, -b + 4.],
                    [0.6, 84.],
                    Some(([-a + 10., -a + 38.], [43., 57.])),
                );
                m.block("walls", [-a, -a + 1.5], [-b + 4., b], [0.6, 84.]);
                m.block("walls", [a - 1.5, a], [-b + 4., b], [0.6, 84.]);
                linear_drain(m, [-a + 6., -a + 42.], b - 8., 0.73);
                let x = -a + 24.;
                m.place(at(x, -b + 4., 0.), 0., |m| fittings(m, 3, 0., 0.75));
                pane(m, [-a + 1.5, b - 2.], [-a + 30., b - 2.], [0.75, 80.], Pane::Fixed);
                m.place(at(a - 4. - tub * 0.5, 2., 0.75), 0., |m| {
                    free_tub(m, tub, 30., 23., 2.6, 0., 0.);
                });
                m.place(at(a - 4. - tub * 0.5, -b + 10., 0.75), 0., |m| floor_filler(m, 0., 0.));
            },
        );
    }
    for (key, title, posts) in [("cedar", "Outdoor Cedar Screen", 3), ("corner-cedar", "Outdoor Corner Cedar Screen", 4)] {
        c.add(
            item(format!("shower-outdoor-{key}"), format!("Shower, {title}"), SHOWERS)
                .family("shower-assembly")
                .paint(&[("wood", "wood-cedar"), ("metal", "metal-copper"), ("pan", "decking-cedar")])
                .words("shower,outdoor,garden,pool,cedar,rinse")
                .note("Slatted privacy screen, slat floor and exposed riser")
                .supply(42.)
                .cost(1400. + posts as f64 * 150.)
                .island(),
            |m| {
                for i in 0..8 {
                    let y = -21. + i as f64 * 5.3;
                    m.soft("pan", [-22., 22.], [y, y + 4.8], [1.5, 2.6], 0.2);
                }
                for x in [-20., 0., 20.] {
                    m.block("wood", [x - 1.5, x + 1.5], [-21., 21.], [0., 1.5]);
                }
                let screen = |m: &mut Mesh| {
                    for x in [-22., 22.] {
                        m.block("wood", [x - 1.75, x + 1.75], [-24.5, -21.], [0., 80.]);
                    }
                    for i in 0..12 {
                        let z = 8. + i as f64 * 5.8;
                        m.block("wood", [-24., 24.], [-21., -20.2], [z, z + 4.6]);
                    }
                };
                screen(m);
                if posts == 4 {
                    m.place(at(0., 0., 0.), -FRAC_PI_2, screen);
                }
                m.place(at(0., -20.2, 0.), 0., |m| {
                    spray_column(m, 0., 40., 8., false);
                    m.block("wood", [8., 18.], [0., 5.], [40., 41.]);
                });
            },
        );
    }
}

// Bathtubs

/// Closed tub shell. The rim rises toward each end by the given heights.
fn free_tub(m: &mut Mesh, w: f64, d: f64, h: f64, e: f64, left: f64, right: f64) {
    let (a, b) = (w * 0.5, d * 0.5);
    let q = rays(a, b, 5);
    let ring = |i: f64, foot: f64, z: f64, rim: f64| -> Vec<P3> {
        oval(&q, [0., 0.], (a - i) * foot, (b - i) * foot, e)
            .iter()
            .map(|p| {
                let t = p[0] / a;
                let rise = if t < 0. { left } else { right } * t.abs().powf(2.2);
                at(p[0], p[1], z + rise * rim)
            })
            .collect()
    };
    m.loft(
        "tub",
        &[
            ring(0.6, 0.8, 0., 0.),
            ring(0., 0.82, 0.8, 0.),
            ring(0., 0.88, h * 0.4, 0.35),
            ring(0., 0.96, h * 0.8, 0.8),
            ring(0., 1., h - 0.7, 1.),
            ring(0.4, 1., h, 1.),
            ring(1.7, 1., h, 1.),
            ring(2.2, 1., h - 0.8, 1.),
            ring(3.6, 0.94, h * 0.6, 0.55),
            ring(4.4, 0.84, h * 0.3, 0.2),
            ring(7., 0.76, 4.6, 0.),
            ring(9.5, 0.7, 4., 0.),
        ],
        false,
    );
    m.disc("metal", at(0., 0., 3.9), at(0., 0., 4.15), 1.5);
    let inner: Vec<P2> = oval(&rays(a - 2.2, b - 2.2, 2), [0., 0.], a - 2.2, b - 2.2, e);
    m.mark(&inner, true, false);
    m.mark_ring([0., 0.], 1.5);
}
/// Rectangular tub or deck with an oval or square basin.
fn box_tub(m: &mut Mesh, slot: &'static str, x: P2, y: P2, h: f64, basin: (P2, P2, f64), z0: f64) {
    let c = [(x[0] + x[1]) * 0.5, (y[0] + y[1]) * 0.5];
    let (a, b) = ((x[1] - x[0]) * 0.5, (y[1] - y[0]) * 0.5);
    let q = rays(a, b, 5);
    let (o, half, e) = basin;
    let o = [c[0] + o[0], c[1] + o[1]];
    let outer = |i: f64, z: f64| lift(&oval(&q, c, a - i, b - i, 99.), z);
    let well = |i: f64, z: f64| lift(&oval(&q, o, half[0] - i, half[1] - i, e), z);
    m.loft(
        slot,
        &[
            outer(0., z0),
            outer(0., h - 0.5),
            outer(0.4, h),
            well(-0.8, h),
            well(0., h - 0.7),
            well(1.2, h * 0.6),
            well(2.6, 6.),
            well(5., 4.2),
        ],
        false,
    );
    let x = o[0] - half[0] + 8.;
    m.disc("metal", at(x, o[1], 4.1), at(x, o[1], 4.4), 1.5);
    m.mark(&oval(&rays(half[0], half[1], 2), o, half[0], half[1], e), true, false);
    m.mark_ring([x, o[1]], 1.5);
}
fn apron(m: &mut Mesh, w: f64, y: f64, h: f64, kind: usize) {
    let a = w * 0.5;
    match kind % 4 {
        1 => {
            for i in 0..3 {
                let x = lerp(-a + 3., a - 3., i as f64 / 3.);
                let l = (w - 6.) / 3.;
                let q = |k: f64| rect(x + 1. + k, x + l - 1. - k, 3. + k, h - 4. - k);
                m.border("tub", &q(0.), &q(0.8), y - 0.2, y + 0.35);
            }
        }
        2 => {
            for z in spread(3., h - 5., 2.4) {
                m.soft("tub", [-a + 2., a - 2.], [y - 0.4, y + 0.35], [z, z + 1.2], 0.2);
            }
        }
        3 => m.soft("tub", [-a + 5., a - 5.], [y - 0.4, y + 0.4], [2.5, h - 4.], 0.35),
        _ => {}
    }
}
fn floor_filler(m: &mut Mesh, x: f64, y: f64) {
    m.disc("metal", at(x, y, 0.), at(x, y, 0.5), 2.6);
    let path = [at(x, y, 0.3), at(x, y, 39.), at(x, y + 9., 39.), at(x, y + 9., 35.)];
    m.tube("metal", &bend(&path, 3.), 0.62, 12);
    m.rod("metal", at(x - 2.6, y, 31.), at(x + 2.6, y, 31.), 0.8);
    m.rod("metal", at(x + 2.4, y, 31.), at(x + 2.9, y, 35.), 0.25);
    m.rod("metal", at(x - 2.6, y + 1.4, 26.), at(x - 2.6, y + 1.8, 33.), 0.5);
    m.rod("metal", at(x - 2.6, y, 31.), at(x - 2.6, y + 1.6, 31.), 0.4);
    let hose = [
        at(x - 2.6, y + 1.4, 26.),
        at(x - 3.4, y + 1.6, 12.),
        at(x - 1., y + 1., 11.),
        at(x, y + 0.5, 24.),
    ];
    m.tube("metal", &bend(&hose, 4.), 0.24, 6);
}
fn deck_filler(m: &mut Mesh, x: f64, y: f64, z: f64, turn: f64) {
    m.place(at(x, y, z), turn, |m| {
        m.disc("metal", at(0., 0., 0.), at(0., 0., 0.4), 1.4);
        let path = [at(0., 0., 0.2), at(0., 0., 6.5), at(0., 6.5, 6.5), at(0., 6.5, 5.)];
        m.tube("metal", &bend(&path, 2.5), 0.65, 10);
        for s in [-1., 1.] {
            let x = s * 4.5;
            m.lathe(
                "metal",
                [x, 0.],
                &[[1.3, 0.], [1.3, 0.3], [0.6, 0.8], [0.6, 2.2], [0.8, 2.6]],
                12,
            );
            m.rod("metal", at(x, 0., 2.3), at(x + s * 2.6, 0., 2.6), 0.28);
        }
    });
}
fn tub_wall_set(m: &mut Mesh, z: f64) {
    m.disc("metal", at(0., 0., z), at(0., 0.4, z), 1.4);
    let path = [at(0., 0.2, z), at(0., 6.5, z), at(0., 6.5, z - 1.4)];
    m.tube("metal", &bend(&path, 1.2), 0.75, 10);
    valve(m, 0., z + 9., 0);
}
fn claw(m: &mut Mesh, x: f64, y: f64) {
    m.ball("metal", at(x, y, 1.4), 1.4);
    let s = [x.signum(), y.signum()];
    let path = [
        at(x, y, 1.6),
        at(x + s[0], y + s[1], 3.6),
        at(x - s[0] * 0.8, y - s[1] * 0.8, 6.6),
    ];
    m.pipe("metal", &bend(&path, 2.), |i| 0.8 + i as f64 * 0.12, 8, false);
}
/// Straight tub in three walls, with a tiled surround and optional glass.
fn tub_shower(m: &mut Mesh, w: f64, d: f64, front: usize, fit: usize) {
    let (a, b) = (w * 0.5, d * 0.5);
    box_tub(
        m,
        "tub",
        [-a + 1.5, a - 1.5],
        [-b + 1.5, b],
        20.,
        ([0., -0.5], [a - 6.5, b - 4.5], 3.),
        0.,
    );
    apron(m, w - 3., b - 0.36, 20., 0);
    let hole = Some(([-7., 7.], [48., 62.]));
    m.block("walls", [-a, a], [-b, -b + 0.1], [0., 20.1]);
    if front == 2 {
        niche_wall(m, [-a, a], [-b, -b + 1.5], [20., 84.], None);
    } else {
        niche_wall(m, [-a, a], [-b, -b + 3.6], [20., 84.], hole);
    }
    for x in [[-a, -a + 1.5], [a - 1.5, a]] {
        m.block("walls", x, [-b, b], [0., 84.]);
        m.block("metal", x, [b - 0.3, b], [20., 84.02]);
    }
    m.place(at(-a + 1.5, -1., 0.), -FRAC_PI_2, |m| {
        tub_wall_set(m, 25.);
        if fit == 0 {
            wall_head(m, 0., 76.);
        } else {
            rain_head(m, 0., 78., 9., false, 12.);
            slide_bar(m, 8., 38., 24.);
        }
    });
    let y = b - 2.6;
    match front {
        0 => curtain(m, [-a + 1.5, a - 1.5], b - 1.4, [10., 76.]),
        1 => pane(m, [-a + 1.5, y], [a - 1.5, y], [20., 78.], Pane::Slider),
        2 => {
            pane(m, [-a + 1.5, y], [-a + 34.5, y], [20., 78.], Pane::Fixed);
            m.block("metal", [-a + 1.5, -a + 2.5], [y - 0.6, y + 0.6], [20., 78.]);
        }
        _ => pane(m, [-a + 1.5, y], [-a + 34.5, y], [20., 78.], Pane::Grid(3, 4)),
    }
}

fn baths(c: &mut Catalog) {
    const WORDS: &str = "bathtub,tub,bath,soaking,bathroom";
    let metals = ["metal-chrome", "metal-black", "metal-brass", "metal-brushed", "metal-bronze"];
    let mut n = 0;
    let mut tub = |key: String, title: String, note: &str, cost: f64, metal: bool| {
        n += 1;
        let it = item(format!("tub-{key}"), format!("Bathtub, {title}"), BATHS)
            .family("bath-assembly")
            .words(WORDS)
            .note(note)
            .water(28., 6., 1.5)
            .cost(cost);
        if metal {
            it.paint(&[("metal", metals[n % metals.len()])])
        } else {
            it
        }
    };
    for (i, (w, d)) in [(48., 28.), (54., 30.), (60., 30.), (60., 34.), (66., 32.), (72., 36.)].into_iter().enumerate() {
        let style = ["Flat", "Paneled", "Ribbed", "Raised"][i % 4];
        let it = tub(
            format!("alcove-{}-{w}x{d}", style.to_lowercase()),
            format!("{style} Apron Alcove {w}\" x {d}\""),
            "Integral apron and tiling flange, end drain",
            500. + w * 7.,
            false,
        );
        c.add(it, |m| {
            let (a, b) = (w * 0.5, d * 0.5);
            box_tub(m, "tub", [-a, a], [-b, b - 0.4], 19., ([0., 0.], [a - 4.5, b - 3.6], 3.), 0.);
            apron(m, w, b - 0.4, 19., i);
            m.block("tub", [-a, a], [-b, -b + 0.4], [18.9, 20.2]);
            m.place(at(-a, 0., 0.), -FRAC_PI_2, |m| {
                m.disc("metal", at(0., 5.2, 14.), at(0., 5.9, 14.), 1.6);
            });
        });
    }
    for (style, e, h, sizes) in [
        ("Oval", 2.1, 23., [55., 59., 65., 71.]),
        ("Soft Rectangle", 4.5, 22., [57., 61., 67., 73.]),
        ("Square Edge", 14., 22.5, [59., 63., 67., 70.]),
    ] {
        for w in sizes {
            let it = tub(
                format!("freestanding-{}-{w}", style.to_lowercase().replace(' ', "-")),
                format!("Freestanding {style} {w}\""),
                "Double-ended freestanding shell with center drain",
                900. + w * 18.,
                true,
            )
            .island();
            c.add(it, |m| free_tub(m, w, (w * 0.46_f64).round(), h, e, 0., 0.));
        }
    }
    for (style, w, l, r) in [
        ("Single Slipper", 60., 0., 7.),
        ("Single Slipper", 67., 0., 8.),
        ("Double Slipper", 66., 6., 6.),
        ("Double Slipper", 72., 7., 7.),
    ] {
        let it = tub(
            format!("{}-{w}", style.to_lowercase().replace(' ', "-")),
            format!("{style} {w}\""),
            "Raised back rest and sculpted rim",
            1200. + w * 16.,
            true,
        )
        .island();
        c.add(it, |m| free_tub(m, w, 30., 22., 2.3, l, r));
    }
    for (style, w, l, r) in [
        ("Clawfoot Roll-Top", 54., 0., 0.),
        ("Clawfoot Roll-Top", 66., 0., 0.),
        ("Clawfoot Slipper", 61., 0., 7.),
        ("Clawfoot Double Slipper", 71., 6., 6.),
    ] {
        let it = tub(
            format!("{}-{w}", style.to_lowercase().replace(' ', "-")),
            format!("{style} {w}\""),
            "Raised shell on four cast feet with floor risers",
            1400. + w * 14.,
            true,
        )
        .island();
        c.add(it, |m| {
            m.place(at(0., 0., 5.), 0., |m| free_tub(m, w, 30., 19., 2.4, l, r));
            for x in [-w * 0.3, w * 0.3] {
                for y in [-9., 9.] {
                    claw(m, x, y);
                }
            }
            for x in [-3.5, 3.5] {
                let path = [at(x, -17.5, 0.), at(x, -17.5, 27.), at(x * 0.4, -14.5, 27.)];
                m.tube("metal", &bend(&path, 2.), 0.4, 8);
                m.disc("metal", at(x, -17.5, 0.), at(x, -17.5, 0.4), 1.3);
            }
            let spout = [at(0., -15., 26.8), at(0., -10., 28.), at(0., -9., 25.5)];
            m.tube("metal", &bend(&spout, 2.), 0.55, 8);
        });
    }
    for (style, slot, w) in [("Pedestal", "metal", 60.), ("Pedestal", "metal", 67.), ("Timber Cradle", "wood", 63.), ("Timber Cradle", "wood", 69.)] {
        let it = tub(
            format!("{}-{w}", style.to_lowercase().replace(' ', "-")),
            format!("{style} {w}\""),
            "Double-ended bath raised on a contrasting base",
            1700. + w * 15.,
            slot == "metal",
        )
        .island();
        c.add(it, |m| {
            m.place(at(0., 0., 4.), 0., |m| free_tub(m, w, 31., 20., 2.5, 2., 2.));
            if slot == "metal" {
                let q = rays(w * 0.36, 11., 4);
                let r = |k: f64, z: f64| lift(&oval(&q, [0., 0.], w * 0.36 * k, 11. * k, 2.5), z);
                m.loft("metal", &[r(1.08, 0.), r(1.08, 1.4), r(0.96, 2.), r(1., 5.)], false);
            } else {
                for x in [-w * 0.27, w * 0.27] {
                    let q = [[-14., 0.], [14., 0.], [15., 9.], [12.5, 9.], [10., 5.], [-10., 5.], [-12.5, 9.], [-15., 9.]];
                    m.run("wood", &q, x - 1.3, x + 1.3);
                }
                m.block("wood", [-w * 0.27, w * 0.27], [-1.5, 1.5], [1., 4.]);
            }
        });
    }
    for w in [59., 63., 67.] {
        let it = tub(
            format!("back-to-wall-{w}"),
            format!("Back-to-Wall Curved {w}\""),
            "Flat wall side with a curved room side and rim filler",
            1100. + w * 15.,
            true,
        );
        c.add(it, |m| {
            let (a, d) = (w * 0.5, 30.);
            let q = rays(a, d * 0.55, 5);
            let ring = |i: f64, foot: f64, z: f64| {
                let y0 = -d * 0.5 + i.min(6.);
                let o: Vec<P2> = oval(&q, [0., -1.5], (a - i) * foot, (d * 0.55 - i) * foot, 3.)
                    .iter()
                    .map(|p| [p[0], p[1].max(y0)])
                    .collect();
                lift(&o, z)
            };
            m.loft(
                "tub",
                &[
                    ring(0., 0.86, 0.),
                    ring(0., 0.94, 10.),
                    ring(0., 1., 21.5),
                    ring(0.4, 1., 22.),
                    ring(3.5, 1., 22.),
                    ring(4.2, 1., 21.),
                    ring(6., 0.9, 10.),
                    ring(9., 0.8, 4.),
                ],
                false,
            );
            m.mark(
                &oval(&rays(a - 5., 11.5, 2), [0., 0.5], a - 5., 11.5, 3.),
                true,
                false,
            );
            m.disc("metal", at(0., 0., 3.9), at(0., 0., 4.2), 1.5);
            deck_filler(m, 0., -13., 22., 0.);
        });
    }
    for s in [48., 54., 60.] {
        let it = tub(
            format!("corner-{s}"),
            format!("Corner Soaker {s}\" x {s}\""),
            "Corner bath with curved apron and molded seat",
            1100. + s * 14.,
            true,
        )
        .nominal(s, s);
        c.add(it, |m| {
            let a = s * 0.5;
            let mut q = vec![[-a, -a], [a, -a]];
            let (p, k) = (-a + s * 0.42, a * 0.86);
            q.extend((0..=12).map(|i| {
                let t = i as f64 / 12.;
                let (u, v, w) = ((1. - t) * (1. - t), 2. * t * (1. - t), t * t);
                [u * a + v * k + w * p, u * p + v * k + w * a]
            }));
            q.push([-a, a]);
            let n = |i: f64, z: f64| lift(&inset(&q, i), z);
            m.loft(
                "tub",
                &[n(0., 0.), n(0., 20.5), n(0.5, 21.), n(4.8, 21.), n(5.5, 20.), n(8., 12.), n(10., 5.)],
                false,
            );
            m.soft("tub", [-a + 7., -a + 18.], [-a + 7., -a + 18.], [4.9, 13.], 3.);
            m.mark(&inset(&q, 5.), true, false);
            m.disc("metal", at(2., 2., 4.9), at(2., 2., 5.2), 1.5);
            m.mark_ring([2., 2.], 1.5);
            deck_filler(m, -a + s * 0.36, -a + 2.4, 21., 0.);
        });
    }
    for (w, d, jets) in [(66., 42., 0), (72., 42., 0), (78., 48., 0), (66., 38., 6), (72., 44., 8), (84., 60., 12)] {
        let (key, style) = if jets > 0 { ("whirlpool", "Whirlpool in Deck") } else { ("drop-in", "Drop-In Deck") };
        let it = tub(
            format!("{key}-{w}x{d}"),
            format!("{style} {w}\" x {d}\""),
            if jets > 0 {
                "Jetted bath in a tiled deck with access panel"
            } else {
                "Oval bath in a tiled deck with Roman filler"
            },
            1900. + w * 12. + jets as f64 * 110.,
            true,
        )
        .paint(&[("deck", if jets > 0 { "tile-travertine" } else { "tile-marble" })])
        .nominal(w, d);
        c.add(it, |m| {
            let (a, b) = (w * 0.5, d * 0.5);
            let (p, q) = (a - 6., b - 5.5);
            box_tub(m, "deck", [-a, a], [-b, b], 21., ([0., 0.], [p, q], 2.4), 0.);
            let r = rays(p, q, 5);
            let ring = |k: f64, z: f64| lift(&oval(&r, [0., 0.], p + k, q + k, 2.4), z);
            m.loft(
                "tub",
                &[
                    ring(1.8, 21.),
                    ring(1.8, 21.8),
                    ring(1.2, 22.4),
                    ring(0., 22.4),
                    ring(-0.9, 21.5),
                    ring(-3.4, 7.),
                    ring(-6., 5.),
                    ring(-6., 4.5),
                    ring(-3., 5.5),
                    ring(-0.1, 20.5),
                ],
                true,
            );
            m.loft("tub", &[ring(-5.8, 4.4), ring(-5.8, 5.2)], false);
            for i in 0..jets {
                let t = TAU * (i as f64 + 0.5) / jets as f64;
                let e = |k: f64| {
                    let v = oval(&[t.rem_euclid(TAU)], [0., 0.], p + k, q + k, 2.4)[0];
                    at(v[0], v[1], 13.)
                };
                m.disc("metal", e(-1.4), e(-3.), 1.3);
            }
            deck_filler(m, a - 4.4, 0., 21., FRAC_PI_2);
        });
    }
    for (w, d) in [(48., 28.), (52., 30.), (60., 32.)] {
        let it = tub(
            format!("walk-in-{w}x{d}"),
            format!("Walk-In Safety {w}\" x {d}\""),
            "Low threshold, sealed door, molded seat and grab bar",
            3400. + w * 20.,
            false,
        );
        c.add(it, |m| {
            let (a, b) = (w * 0.5, d * 0.5);
            box_tub(m, "tub", [-a, a], [-b, b - 0.4], 38., ([0., 0.], [a - 3.5, b - 3.], 8.), 0.);
            m.soft("seat", [a - 20., a - 5.], [-b + 5., b - 5.], [4., 17.], 1.5);
            let x = [-a + 5., -a + 27.];
            let q = |k: f64| rounded(x[0] + k, x[1] - k, 4. + k, 35.5 - k, 2.5 - k, 3);
            m.border("tub", &q(0.), &q(1.2), b - 0.5, b + 0.2);
            m.block("metal", [x[0] + 2., x[0] + 3.4], [b - 0.5, b + 0.9], [14., 22.]);
            m.place(at(0., b - 3., 38.), 0., |m| {
                let path = [at(4., 0., 0.), at(4., 0., 3.), at(16., 0., 3.), at(16., 0., 0.)];
                m.tube("metal", &bend(&path, 1.2), 0.5, 8);
            });
            deck_filler(m, -a + 2.6, 0., 38., -FRAC_PI_2);
        });
    }
    for (shape, s, h) in [("Round", 42., 27.), ("Round", 50., 28.), ("Square", 40., 27.), ("Hexagon", 48., 27.)] {
        let it = tub(
            format!("soaking-{}-{s}", shape.to_lowercase()),
            format!("Deep {shape} Soaking {s}\""),
            "Compact deep bath with an inner seat",
            1600. + s * 22.,
            true,
        )
        .paint(&[("tub", if shape == "Hexagon" { "metal-copper" } else { "concrete-polished" })])
        .island();
        c.add(it, |m| {
            let r = s * 0.5;
            let q = match shape {
                "Round" => circle(0., 0., r, 32),
                "Square" => rounded(-r, r, -r, r, 4., 5),
                _ => circle(0., 0., r, 6),
            };
            let n = |i: f64, z: f64| lift(&inset(&q, i), z);
            m.loft(
                "tub",
                &[n(1.5, 0.), n(0., h * 0.5), n(0., h - 0.6), n(0.5, h), n(2.2, h), n(2.8, h - 0.6), n(4., 5.)],
                false,
            );
            m.soft("tub", [-r * 0.6, r * 0.6], [-r * 0.72, -r * 0.25], [4.9, 15.], 2.);
            m.mark(&inset(&q, 2.8), true, false);
            m.disc("metal", at(0., 5., 4.9), at(0., 5., 5.2), 1.5);
        });
    }
    for (s, h) in [(44., 28.), (54., 30.)] {
        let it = tub(
            format!("ofuro-{s}"),
            format!("Ofuro Timber Barrel {s}\""),
            "Stave-built soaking tub with metal hoops and step",
            2600. + s * 25.,
            false,
        )
        .paint(&[("wood", "wood-cedar"), ("metal", "metal-copper")])
        .island();
        c.add(it, |m| {
            let r = s * 0.5;
            let n = 28;
            for i in 0..n {
                let a = TAU * i as f64 / n as f64;
                let e = PI / n as f64 * 0.96;
                m.prism("wood", &strip([0., 0.], r - 1.6, r, a - e, a + e, 1), 0., h);
            }
            m.lathe("wood", [0., 0.], &[[r - 1.5, 2.], [r - 1.5, 3.5]], n);
            for z in [5., h - 6.] {
                let q = |k: f64| circle(0., 0., r + k, 28);
                m.loft(
                    "metal",
                    &[
                        lift(&q(0.02), z),
                        lift(&q(0.35), z),
                        lift(&q(0.35), z + 1.4),
                        lift(&q(0.02), z + 1.4),
                    ],
                    true,
                );
            }
            m.block("wood", [-9., 9.], [-r + 4., -r + 14.], [15., 16.2]);
            m.block("wood", [-10., 10.], [r + 2., r + 12.], [12., 13.2]);
            for x in [-9., 9.] {
                m.block("wood", [x - 0.7, x + 0.7], [r + 2.5, r + 11.5], [0., 12.]);
            }
            m.mark_ring([0., 0.], r - 1.6);
        });
    }
    for (i, (w, d, front, fit)) in [
        (60., 30., 0, 0),
        (60., 32., 0, 1),
        (66., 32., 0, 0),
        (60., 31., 1, 0),
        (60., 34., 1, 1),
        (66., 34., 1, 1),
        (60., 33., 2, 1),
        (66., 36., 2, 0),
        (60., 36., 3, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let title = ["Shower Curtain", "Sliding Glass", "Glass Screen", "Black Grid Screen"][front];
        let (tile, _, metal) = TILES[(i * 3 + 2) % 8];
        let it = tub(
            format!("shower-{}-{w}x{d}", title.to_lowercase().replace(' ', "-")),
            format!("Tub Shower, {title} {w}\" x {d}\""),
            "Alcove bath, tiled surround, spout and shower",
            1900. + w * 8. + front as f64 * 350.,
            false,
        )
        .paint(&[("walls", tile), ("metal", metal)])
        .nominal(w, d);
        c.add(it, |m| tub_shower(m, w, d, front, fit));
    }
}

// Modular shower and bath pieces

const PARTS: &str = "Plumbing/Bath/Shower and Tub Parts";
const FINISH_CYCLE: [&str; 6] = [
    "metal-chrome",
    "metal-brushed",
    "metal-black",
    "metal-brass",
    "metal-bronze",
    "metal-nickel-polished",
];

fn part(n: &mut usize, key: String, name: String, family: &'static str, note: &str, cost: f64) -> Item {
    *n += 1;
    item(key, name, PARTS)
        .family(family)
        .note(note)
        .words("shower,bath,tub,module,component,bathroom")
        .cost(cost)
}

fn shower_parts(c: &mut Catalog) {
    let n = &mut 0;
    let metal = |n: usize| [("metal", FINISH_CYCLE[n % 6])];

    for (w, d) in [(32., 32.), (36., 36.), (42., 36.), (48., 34.), (48., 36.), (60., 30.), (60., 32.), (60., 36.), (72., 36.)] {
        let it = part(n, format!("shower-base-{w}x{d}"), format!("Shower Base {w}\" x {d}\""), "shower-base", "Low-profile receptor with center drain", 180. + w * 5.)
            .water(48., d * 0.5, 2.)
            .nominal(w, d);
        c.add(it, |m| {
            receptor(m, &rect(-w * 0.5, w * 0.5, -d * 0.5, d * 0.5), 4., 2.6);
            drain(m, 0., 0., 2.35);
        });
    }
    for (w, d) in [(48., 36.), (60., 36.), (72., 42.)] {
        let it = part(n, format!("shower-tray-slate-{w}x{d}"), format!("Shower Tray, Stone Linear Drain {w}\" x {d}\""), "shower-base", "Thin stone-look tray with full-width drain", 420. + w * 6.)
            .paint(&[("pan", "stone-slate")])
            .water(48., 5., 2.)
            .nominal(w, d);
        c.add(it, |m| {
            m.soft("pan", [-w * 0.5, w * 0.5], [-d * 0.5, d * 0.5], [0., 1.4], 0.6);
            linear_drain(m, [-w * 0.5 + 3., w * 0.5 - 3.], -d * 0.5 + 4., 1.38);
        });
    }
    for w in [24., 30., 36., 42., 48., 60.] {
        let it = part(n, format!("glass-panel-{w}"), format!("Shower Glass Panel {w}\""), "shower-glass", "Fixed glass, floor channel and support arm", 260. + w * 9.)
            .paint(&metal(*n));
        c.add(it, |m| {
            pane(m, [-w * 0.5, 0.], [w * 0.5, 0.], [0., 78.], Pane::Fixed);
            m.block("metal", [-w * 0.5 - 0.6, -w * 0.5 + 0.3], [-0.6, 0.6], [0., 78.]);
            m.soft("metal", [w * 0.5 - 2.6, w * 0.5 - 1.2], [-0.6, 0.6], [77., 78.6], 0.2);
        });
    }
    for w in [24., 26., 28., 30., 36.] {
        let it = part(n, format!("glass-door-{w}"), format!("Shower Glass Door {w}\""), "shower-glass", "Hinged frameless door with pull", 420. + w * 9.)
            .paint(&metal(*n));
        c.add(it, |m| pane(m, [-w * 0.5, 0.], [w * 0.5, 0.], [0., 78.], Pane::Door(true)));
    }
    for w in [48., 60., 72.] {
        let it = part(n, format!("glass-slider-{w}"), format!("Shower Sliding Doors {w}\""), "shower-glass", "Bypass glass pair on exposed rollers", 520. + w * 7.)
            .paint(&metal(*n));
        c.add(it, |m| pane(m, [-w * 0.5, 0.], [w * 0.5, 0.], [0., 76.], Pane::Slider));
    }
    for w in [30., 36., 48.] {
        let it = part(n, format!("glass-reeded-{w}"), format!("Shower Reeded Glass Screen {w}\""), "shower-glass", "Vertical reeded glass for privacy", 420. + w * 10.)
            .paint(&metal(*n));
        c.add(it, |m| pane(m, [-w * 0.5, 0.], [w * 0.5, 0.], [0., 78.], Pane::Fluted));
    }
    for (w, cols) in [(30., 3), (36., 3), (48., 4)] {
        let it = part(n, format!("glass-grid-{w}"), format!("Shower Black Grid Screen {w}\""), "shower-glass", "Divided screen with a metal frame", 480. + w * 9.);
        c.add(it, |m| pane(m, [-w * 0.5, 0.], [w * 0.5, 0.], [0., 80.], Pane::Grid(cols, 5)));
    }
    for w in [30., 34.] {
        let it = part(n, format!("tub-screen-{w}"), format!("Tub Glass Screen {w}\""), "shower-glass", "Pivoting screen with a rounded corner", 260. + w * 5.)
            .raised(20.)
            .paint(&metal(*n));
        c.add(it, |m| {
            let mut q = vec![[0., 0.], [w, 0.], [w, 46.]];
            q.extend(strip([w - 10., 46.], 1., 10., 0., FRAC_PI_2, 6).into_iter().take(7).skip(1));
            q.push([0., 56.]);
            m.face("glass", &q, -0.16, 0.16);
            m.rod("metal", at(-0.3, 0., 0.), at(-0.3, 0., 56.), 0.6);
            m.block("metal", [0., w], [-0.3, 0.3], [-0.4, 0.1]);
        });
    }

    for size in [8., 10., 12., 16.] {
        for square in [false, true] {
            let shape = if square { "Square" } else { "Round" };
            let it = part(n, format!("rain-head-{}-{size}", shape.to_lowercase()), format!("Rain Shower Head, {shape} {size}\""), "shower-head", "Wall arm and rain head", 90. + size * 14.)
                .wall(76.)
                .supply(80.)
                .paint(&metal(*n));
            c.add(it, |m| rain_head(m, 0., 4., size, square, 8. + size * 0.5));
        }
    }
    for size in [10., 14., 20.] {
        let it = part(n, format!("ceiling-rain-{size}"), format!("Rain Shower Head, Ceiling {size}\""), "shower-head", "Ceiling drop and wide rain head", 150. + size * 18.)
            .ceiling()
            .supply(96.)
            .paint(&metal(*n));
        c.add(it, |m| {
            m.disc("metal", at(0., 0., 9.6), at(0., 0., 10.), 1.4);
            m.rod("metal", at(0., 0., 1.), at(0., 0., 9.8), 0.45);
            plate(m, [0., 0.], 0., size, size > 15.);
        });
    }
    let it = part(n, "wall-head-classic".into(), "Shower Head, Classic Bell".into(), "shower-head", "Angled arm and compact spray head", 70.)
        .wall(70.)
        .supply(76.);
    c.add(it, |m| wall_head(m, 0., 6.));
    let it = part(n, "wall-head-dual".into(), "Shower Head, Dual with Hand Shower".into(), "shower-head", "Fixed and hand sprays on one arm", 140.)
        .wall(64.)
        .supply(76.)
        .paint(&metal(*n));
    c.add(it, |m| {
        wall_head(m, 0., 12.);
        m.rod("metal", at(0., 4., 10.8), at(4., 4.6, 10.8), 0.5);
        m.tilt(at(4., 5., 5.), 0.4, |m| {
            m.rod("metal", at(0., 0., 0.), at(0., 0., 7.), 0.5);
            m.disc("metal", at(0., -0.2, 8.), at(0., 0.9, 7.8), 1.9);
        });
    });
    for (h, title) in [(24., "Compact"), (30., "Standard"), (38., "Tall")] {
        let it = part(n, format!("slide-bar-{h}"), format!("Hand Shower on {title} Slide Bar {h}\""), "shower-head", "Adjustable rail, hand spray and hose", 120. + h * 3.)
            .wall(38.)
            .supply(40.)
            .paint(&metal(*n));
        c.add(it, |m| slide_bar(m, 0., 8., h));
    }
    for (size, square) in [(8., false), (10., true), (12., false)] {
        let shape = if square { "Square" } else { "Round" };
        let it = part(n, format!("shower-column-{size}"), format!("Shower Column, {shape} {size}\" Head"), "shower-head", "Exposed thermostatic riser with hand spray", 360. + size * 16.)
            .wall(34.)
            .supply(42.)
            .paint(&metal(*n));
        c.add(it, |m| spray_column(m, 0., 8., size, square));
    }
    let it = part(n, "shower-tower".into(), "Shower Tower Panel with Jets".into(), "shower-head", "Panel with rain head, jets and hand spray", 520.)
        .wall(28.)
        .supply(40.);
    c.add(it, |m| tower(m, 0., 0.));
    for square in [false, true] {
        let shape = if square { "Square" } else { "Round" };
        let it = part(n, format!("body-spray-{}", shape.to_lowercase()), format!("Body Spray, {shape}"), "shower-valve", "Adjustable wall spray", 85.)
            .wall(42.)
            .paint(&metal(*n));
        c.add(it, |m| body_jet(m, 0., 3., square));
    }
    for (i, (key, title)) in [
        ("lever", "Round Lever"),
        ("square", "Square Lever"),
        ("cross", "Cross Handle"),
        ("thermostatic", "Thermostatic Bar"),
    ]
    .into_iter()
    .enumerate()
    {
        let it = part(n, format!("valve-{key}"), format!("Shower Valve, {title}"), "shower-valve", "Wall valve trim", 140. + i as f64 * 45.)
            .wall(42.)
            .supply(44.)
            .paint(&metal(*n));
        c.add(it, |m| valve(m, 0., 4., i));
    }
    let it = part(n, "valve-triple".into(), "Shower Valve, Three-Outlet Plate".into(), "shower-valve", "Vertical plate with three controls", 460.)
        .wall(38.)
        .supply(44.)
        .paint(&metal(*n));
    c.add(it, |m| {
        m.soft("metal", [-2.6, 2.6], [0., 0.5], [0., 15.], 0.24);
        for z in [2.8, 7.5, 12.2] {
            m.disc("metal", at(0., 0.4, z), at(0., 2.2, z), 1.2);
            m.rod("metal", at(0., 1.8, z), at(2.4, 2.1, z), 0.24);
        }
    });

    let it = part(n, "tub-filler-floor".into(), "Tub Filler, Floor Mounted".into(), "tub-filler", "Freestanding spout with hand spray", 620.)
        .supply(4.)
        .paint(&metal(*n))
        .island();
    c.add(it, |m| floor_filler(m, 0., 0.));
    let it = part(n, "tub-filler-deck".into(), "Tub Filler, Roman Deck Set".into(), "tub-filler", "Three-piece deck spout and levers", 340.)
        .raised(21.)
        .supply(21.)
        .paint(&metal(*n));
    c.add(it, |m| deck_filler(m, 0., 0., 0., 0.));
    let it = part(n, "tub-filler-wall".into(), "Tub Filler, Wall Spout and Valve".into(), "tub-filler", "Wall spout with single lever valve", 210.)
        .wall(24.)
        .supply(28.)
        .paint(&metal(*n));
    c.add(it, |m| tub_wall_set(m, 2.));
    let it = part(n, "tub-filler-waterfall".into(), "Tub Filler, Waterfall Spout".into(), "tub-filler", "Broad open spout with twin controls", 380.)
        .wall(25.)
        .supply(28.)
        .paint(&metal(*n));
    c.add(it, |m| {
        m.block("metal", [-9., 9.], [0., 0.4], [0., 4.]);
        let q = [[0.3, 1.4], [7.5, 1.], [7.5, 1.5], [0.3, 2.]];
        m.run("metal", &q, -3.5, 3.5);
        for s in [-1., 1.] {
            m.block("metal", [s * 3.5 - 0.15, s * 3.5 + 0.15], [0.3, 7.5], [1., 2.5]);
            m.disc("metal", at(s * 6.6, 0.3, 2.), at(s * 6.6, 1.8, 2.), 1.1);
        }
    });
    let it = part(n, "tub-filler-telephone".into(), "Tub Filler, Traditional Telephone".into(), "tub-filler", "Cross handles with cradle hand spray", 480.)
        .wall(22.)
        .supply(28.)
        .paint(&metal(*n));
    c.add(it, |m| {
        m.rod("metal", at(-4.5, 3.4, 3.), at(4.5, 3.4, 3.), 0.8);
        for s in [-1., 1.] {
            m.disc("metal", at(s * 3.6, 0., 3.), at(s * 3.6, 0.4, 3.), 1.4);
            m.rod("metal", at(s * 3.6, 0.3, 3.), at(s * 3.6, 3.4, 3.), 0.6);
            m.rod("metal", at(s * 5.4, 1.7, 3.), at(s * 5.4, 5.1, 3.), 0.3);
            m.rod("metal", at(s * 5.4, 3.4, 1.3), at(s * 5.4, 3.4, 4.7), 0.3);
            m.rod("metal", at(s * 4.4, 3.4, 3.), at(s * 5.7, 3.4, 3.), 0.45);
        }
        let spout = [at(0., 3.4, 3.), at(0., 8., 3.), at(0., 8., 0.8)];
        m.tube("metal", &bend(&spout, 1.8), 0.6, 10);
        m.rod("metal", at(0., 3.4, 3.), at(0., 3.4, 9.), 0.45);
        for s in [-1., 1.] {
            m.rod("metal", at(0., 3.4, 8.6), at(s * 2., 3.4, 9.6), 0.3);
        }
        m.rod("metal", at(-4., 3.4, 10.), at(3., 3.4, 10.), 0.5);
        m.lathe("metal", [-4.5, 3.4], &[[0.7, 10.8], [1.7, 8.8], [1.6, 8.5]], 14);
    });

    for l in [24., 30., 36., 48., 60.] {
        let it = part(n, format!("linear-drain-{l}"), format!("Linear Shower Drain {l}\""), "shower-drain", "Slotted channel drain", 120. + l * 4.)
            .paint(&metal(*n))
            .island();
        c.add(it, |m| linear_drain(m, [-l * 0.5, l * 0.5], 0., 0.));
    }
    let it = part(n, "square-drain".into(), "Square Shower Drain".into(), "shower-drain", "Point drain with slotted cover", 60.)
        .island();
    c.add(it, |m| {
        m.block("metal", [-2.2, 2.2], [-2.2, 2.2], [0., 0.15]);
        for i in -2..=2 {
            let y = i as f64 * 0.75;
            m.block("rubber", [-1.7, 1.7], [y - 0.18, y + 0.18], [0.1, 0.22]);
        }
    });

    for (w, h) in [(12., 12.), (14., 28.), (24., 12.), (36., 12.), (48., 14.)] {
        let it = part(n, format!("niche-{w}x{h}"), format!("Shower Niche {w}\" x {h}\""), "shower-storage", "Recessed shelf box with stone sill", 110. + w * 4.)
            .wall(44.)
            .paint(&[("walls", TILES[*n % 8].0)]);
        c.add(it, |m| {
            let a = w * 0.5;
            m.block("walls", [-a, a], [0., 0.5], [0., h]);
            for x in [[-a, -a + 0.6], [a - 0.6, a]] {
                m.block("walls", x, [0.5, 3.6], [0., h]);
            }
            m.block("walls", [-a + 0.6, a - 0.6], [0.5, 3.6], [h - 0.6, h]);
            m.block("curb", [-a + 0.6, a - 0.6], [0.5, 3.8], [0., 0.8]);
            if h > 20. {
                m.block("curb", [-a + 0.6, a - 0.6], [0.5, 3.4], [h * 0.42, h * 0.42 + 0.6]);
            }
            let q = |k: f64| rect(-a - k, a + k, -k, h + k);
            m.border("metal", &q(0.5), &q(0.), 3.3, 3.7);
        });
    }
    for w in [36., 48., 60.] {
        let it = part(n, format!("shower-bench-{w}"), format!("Shower Bench, Tiled {w}\""), "shower-seat", "Built-in bench with stone seat", 260. + w * 5.)
            .paint(&[("walls", TILES[*n % 8].0)]);
        c.add(it, |m| {
            m.block("walls", [-w * 0.5, w * 0.5], [0., 14.], [0., 17.]);
            m.soft("curb", [-w * 0.5, w * 0.5], [0., 15.], [16.9, 18.4], 0.3);
        });
    }
    let it = part(n, "shower-bench-corner".into(), "Shower Bench, Tiled Corner".into(), "shower-seat", "Triangular built-in corner seat", 220.);
    c.add(it, |m| {
        let q = |k: f64| [[0., 0.], [20. + k, 0.], [18.5 + k, 3.], [3., 18.5 + k], [0., 20. + k]];
        m.prism("walls", &q(0.), 0., 17.);
        m.prism("curb", &q(0.8), 17., 18.4);
    });
    for w in [18., 24., 32.] {
        let it = part(n, format!("shower-seat-folding-{w}"), format!("Folding Teak Shower Seat {w}\""), "shower-seat", "Wall seat with slats and brackets", 180. + w * 5.)
            .wall(14.);
        c.add(it, |m| {
            let k = w * 0.5;
            slats(m, [-k, k], [0.6, 14.], 4., (w / 2.6).round() as usize);
            for x in [-k + 3., k - 3.] {
                m.block("metal", [x - 0.7, x + 0.7], [0., 13.], [3.2, 4.05]);
                m.block("metal", [x - 1.2, x + 1.2], [0., 0.3], [0., 5.2]);
            }
        });
    }
    for (w, h) in [(36., 84.), (48., 84.), (60., 84.)] {
        let it = part(n, format!("wall-panel-{w}"), format!("Shower Wall Panel, Tiled {w}\""), "shower-wall", "Backed tile panel with edge trims", 240. + w * 7.)
            .paint(&[("walls", TILES[*n % 8].0), ("metal", TILES[*n % 8].2)]);
        c.add(it, |m| {
            m.block("walls", [-w * 0.5 + 0.3, w * 0.5 - 0.3], [0., 1.5], [0., h]);
            for x in [[-w * 0.5, -w * 0.5 + 0.3], [w * 0.5 - 0.3, w * 0.5]] {
                m.block("metal", x, [0., 1.6], [0., h]);
            }
        });
    }
    for (w, d) in [(48., 36.), (60., 32.)] {
        let it = part(n, format!("wall-surround-{w}x{d}"), format!("Shower Wall Surround {w}\" x {d}\""), "shower-wall", "Three molded walls with corner shelves", 380. + w * 7.)
            .nominal(w, d);
        c.add(it, |m| {
            let (a, b) = (w * 0.5, d * 0.5);
            m.block("shell", [-a, a], [-b, -b + 0.8], [0., 60.]);
            for x in [[-a, -a + 0.8], [a - 0.8, a]] {
                m.block("shell", x, [-b + 0.8, b], [0., 60.]);
            }
            for s in [-1., 1.] {
                for z in [20., 34., 46.] {
                    let k = s * (a - 0.8);
                    let q = [[k, -b + 0.8], [k - s * 8., -b + 0.8], [k - s * 5.5, -b + 6.3], [k, -b + 8.8]];
                    m.prism("shell", &q, z, z + 1.);
                }
            }
        });
    }
    let it = part(n, "half-wall-36".into(), "Shower Half Wall 36\"".into(), "shower-wall", "Tiled low wall with stone cap", 420.);
    c.add(it, |m| {
        m.block("walls", [-18., 18.], [-2.4, 2.4], [0., 40.]);
        m.soft("curb", [-18.4, 18.4], [-2.9, 2.9], [39.9, 41.2], 0.3);
    });
    for l in [36., 48., 60.] {
        let it = part(n, format!("curb-{l}"), format!("Shower Curb, Stone Cap {l}\""), "shower-base", "Tiled threshold with stone cap", 70. + l * 2.);
        c.add(it, |m| {
            m.block("walls", [-l * 0.5, l * 0.5], [-2., 2.], [0., 3.8]);
            m.soft("curb", [-l * 0.5, l * 0.5], [-2.4, 2.4], [3.7, 5.], 0.3);
        });
    }
    for (key, title, w) in [("straight-36", "Straight 36\"", 36.), ("straight-60", "Straight 60\"", 60.), ("straight-72", "Straight 72\"", 72.)] {
        let it = part(n, format!("curtain-{key}"), format!("Shower Curtain, {title}"), "shower-curtain", "Wall rod, rings and pleated curtain", 60. + w)
            .raised(8.)
            .paint(&[("curtain", ["fabric-linen", "fabric-chambray", "fabric-gray"][*n % 3])]);
        c.add(it, |m| curtain(m, [-w * 0.5, w * 0.5], 0., [0., 68.]));
    }
    for (key, title) in [("curved", "Curved 60\" Rod"), ("corner", "Corner 36\" Rod"), ("hoop", "Clawfoot Hoop")] {
        let it = part(n, format!("curtain-{key}"), format!("Shower Curtain, {title}"), "shower-curtain", "Shaped rod with gathered curtain", 160.)
            .raised(8.)
            .paint(&metal(*n));
        c.add(it, |m| {
            let mut rod: Vec<P3> = match key {
                "curved" => (0..=12)
                    .map(|i| {
                        let t = i as f64 / 12.;
                        at(lerp(-30., 30., t), 7. * (PI * t).sin(), 70.)
                    })
                    .collect(),
                "corner" => bend(&[at(-18., -18., 70.), at(18., -18., 70.), at(18., 18., 70.)], 8.)
                    .into_iter()
                    .map(|p| at(-p[0], p[1], p[2]))
                    .collect(),
                _ => rays(27., 13., 3)
                    .iter()
                    .map(|a| {
                        let p = oval(&[*a], [0., 0.], 27., 13., 3.)[0];
                        at(p[0], p[1], 70.)
                    })
                    .collect(),
            };
            let folds = |m: &mut Mesh, a: P3, b: P3| {
                let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                m.place(at(a[0], a[1], 0.), (b[1] - a[1]).atan2(b[0] - a[0]), |m| {
                    cloth(m, "curtain", [0.2, l - 0.2], 0., [0., 69.2], 2.8, 0.9);
                });
            };
            if key == "hoop" {
                m.hoop("metal", &rod, 0.5, 8);
                for p in [at(0., 13., 70.), at(0., -13., 70.)] {
                    m.rod("metal", p, at(0., p[1], 84.), 0.35);
                    m.disc("metal", at(0., p[1], 83.6), at(0., p[1], 84.), 1.3);
                }
                folds(m, at(-24., 10.5, 0.), at(4., 13., 0.));
                folds(m, at(-24., -10.5, 0.), at(-4., -13., 0.));
            } else {
                m.tube("metal", &rod, 0.5, 8);
                let (a, b) = (rod[0], rod[rod.len() - 1]);
                if key == "curved" {
                    for p in [a, b] {
                        let s = p[0].signum();
                        m.disc("metal", p, at(p[0] - s * 0.5, p[1], p[2]), 1.4);
                    }
                    folds(m, rod[1], rod[5]);
                    folds(m, rod[5], rod[7]);
                } else {
                    m.rod("metal", at(-18., -18., 70.), at(-18., -18., 84.), 0.3);
                    rod.truncate(2);
                    folds(m, at(-17., 16., 0.), at(-17., -8., 0.));
                    folds(m, at(-8., -17.5, 0.), at(8., -17.5, 0.));
                }
            }
        });
    }
}

// Bath accessories

const EXTRAS: &str = "Decor/Bath Accessories/Fittings";
const MIRRORS: &str = "Decor/Bath Accessories/Mirrors and Cabinets";
const SAFETY: &str = "Decor/Bath Accessories/Safety";
const COUNTER: &str = "Decor/Bath Accessories/Counter and Storage";

/// Wall bracket with a flange. The arm ends at depth y.
fn bracket(m: &mut Mesh, x: f64, z: f64, y: f64, style: usize) {
    match style % 3 {
        0 => {
            m.disc("metal", at(x, 0., z), at(x, 0.35, z), 1.15);
            m.rod("metal", at(x, 0.2, z), at(x, y, z), 0.42);
        }
        1 => {
            m.block("metal", [x - 1., x + 1.], [0., 0.35], [z - 1., z + 1.]);
            m.block("metal", [x - 0.4, x + 0.4], [0.3, y], [z - 0.4, z + 0.4]);
        }
        _ => {
            m.disc("metal", at(x, 0., z), at(x, 0.25, z), 1.35);
            m.disc("metal", at(x, 0.2, z), at(x, 0.7, z), 0.9);
            m.rod("metal", at(x, 0.6, z), at(x, y, z), 0.45);
            m.ball("metal", at(x, y, z), 0.75);
        }
    }
}
fn bar(m: &mut Mesh, x: f64, y: f64, z: f64, style: usize) {
    if style % 3 == 1 {
        m.block("metal", [-x, x], [y - 0.35, y + 0.35], [z - 0.35, z + 0.35]);
    } else {
        m.rod("metal", at(-x, y, z), at(x, y, z), 0.38);
    }
}
/// Folded towel over a bar.
fn towel(m: &mut Mesh, x: P2, y: f64, z: f64, drop: f64) {
    let q = [
        [y + 1.05, z - drop],
        [y + 1.05, z + 0.4],
        [y + 0.55, z + 1.],
        [y - 0.55, z + 1.],
        [y - 1.05, z + 0.4],
        [y - 1.05, z - drop * 0.8],
        [y - 0.5, z - drop * 0.8],
        [y - 0.5, z + 0.1],
        [y - 0.2, z + 0.45],
        [y + 0.2, z + 0.45],
        [y + 0.5, z + 0.1],
        [y + 0.5, z - drop],
    ];
    m.run("fabric", &q, x[0], x[1]);
    m.block(
        "accent",
        [x[0] - 0.02, x[1] + 0.02],
        [y + 0.9, y + 1.1],
        [z - drop + 2., z - drop + 2.8],
    );
}
fn paper_roll(m: &mut Mesh, x: P2, y: f64, z: f64) {
    m.disc("paper", at(x[0], y, z), at(x[1], y, z), 2.1);
    m.rod("rubber", at(x[0] - 0.03, y, z), at(x[1] + 0.03, y, z), 0.7);
    m.block("paper", [x[0] + 0.05, x[1] - 0.05], [y + 1.9, y + 2.12], [z - 3.6, z]);
}
fn stack(m: &mut Mesh, x: P2, y: P2, z: f64, n: usize) {
    for i in 0..n {
        let a = z + i as f64 * 1.5;
        m.soft("fabric", x, y, [a, a + 1.4], 0.7);
    }
}

/// Outline of a mirror in elevation. All shapes have the same point count.
fn shape(kind: &str, w: f64, h: f64, k: f64) -> Vec<P2> {
    let (a, c) = (w * 0.5 - k, h * 0.5);
    match kind {
        "Round" | "Oval" => circle(0., 0., 1., 28)
            .into_iter()
            .map(|p| [p[0] * a, c + p[1] * (c - k)])
            .collect(),
        "Pill" => rounded(-a, a, k, h - k, a, 6),
        "Arched" => {
            let mut q = vec![[-a, k], [a, k]];
            q.extend((0..=24).map(|i| {
                let (s, t) = (PI * i as f64 / 24.).sin_cos();
                [a * t, h - w * 0.5 + (w * 0.5 - k) * s]
            }));
            q
        }
        "Rounded" => rounded(-a, a, k, h - k, 3. - k.min(2.), 6),
        _ => rounded(-a, a, k, h - k, 0.05, 1),
    }
}

fn accessories(c: &mut Catalog) {
    let mut n = 0;
    let mut acc = |key: String, name: String, cat, family, note: &str, z: f64, cost: f64| {
        n += 1;
        let it = item(key, name, cat)
            .family(family)
            .note(note)
            .words("bath,bathroom,accessory,hardware,wall mounted")
            .cost(cost)
            .paint(&[("metal", FINISH_CYCLE[n % 6])]);
        if z > 0. {
            it.wall(z)
        } else {
            it
        }
    };
    let styles = ["Round", "Square", "Classic"];
    for (s, style) in styles.into_iter().enumerate() {
        let k = style.to_lowercase();
        for l in [18., 24., 30.] {
            let it = acc(format!("towel-bar-{k}-{l}"), format!("Towel Bar, {style} {l}\""), EXTRAS, "bath-towel", "Single wall bar", 47., 30. + l * 1.5);
            c.add(it, |m| {
                for x in [-1., 1.] {
                    bracket(m, x * l * 0.5, 1.3, 2.8, s);
                }
                bar(m, l * 0.5, 2.8, 1.3, s);
            });
        }
        let it = acc(format!("towel-bar-double-{k}"), format!("Towel Bar, {style} Double 24\""), EXTRAS, "bath-towel", "Two staggered bars", 46., 95.);
        c.add(it, |m| {
            for x in [-12., 12.] {
                bracket(m, x, 1.3, 5.6, s);
                m.rod("metal", at(x, 2.8, 1.3), at(x, 2.8, 3.6), 0.35);
            }
            bar(m, 12., 5.6, 1.3, s);
            bar(m, 12., 2.8, 3.6, s);
        });
        let it = acc(format!("towel-ring-{k}"), format!("Towel Ring, {style}"), EXTRAS, "bath-towel", "Hinged hand towel ring", 44., 35.);
        c.add(it, |m| {
            bracket(m, 0., 7., 2.2, s);
            let path: Vec<P3> = if s == 1 {
                rounded(-3.2, 3.2, 0.4, 6.8, 0.6, 3)
            } else {
                circle(0., 3.6, 3.2, 24)
            }
            .iter()
            .map(|p| at(p[0], 2.2, p[1]))
            .collect();
            m.hoop("metal", &path, 0.24, 8);
        });
        let it = acc(format!("robe-hook-{k}"), format!("Robe Hook, {style} Double"), EXTRAS, "bath-hook", "Two-prong wall hook", 66., 22.);
        c.add(it, |m| {
            bracket(m, 0., 3., 1.2, s);
            for x in [-1., 1.] {
                let path = [at(0., 1.1, 3.), at(x * 1.4, 2.2, 1.6), at(x * 1.8, 3., 3.6)];
                m.tube("metal", &bend(&path, 0.9), 0.28, 8);
                m.ball("metal", at(x * 1.8, 3., 3.7), 0.45);
            }
        });
        let it = acc(format!("paper-holder-{k}"), format!("Toilet Paper Holder, {style}"), EXTRAS, "bath-paper", "Open-arm holder with paper roll", 24., 35.);
        c.add(it, |m| {
            bracket(m, 3.4, 4.2, 2.9, s);
            m.rod("metal", at(-2.6, 2.9, 4.2), at(3.4, 2.9, 4.2), 0.36);
            paper_roll(m, [-2.2, 2.2], 2.9, 4.);
        });
    }
    for (count, l) in [(3, 14.), (4, 20.), (6, 30.)] {
        let it = acc(format!("hook-rail-{count}"), format!("Hook Rail, {count} Hooks"), EXTRAS, "bath-hook", "Timber rail with metal hooks", 62., 30. + l * 2.)
            .paint(&[("wood", "wood-oak")]);
        c.add(it, |m| {
            m.soft("wood", [-l * 0.5, l * 0.5], [0., 0.8], [1., 4.2], 0.3);
            for i in 0..count {
                let x = lerp(-l * 0.5 + 2.2, l * 0.5 - 2.2, i as f64 / (count - 1) as f64);
                let path = [at(x, 0.7, 2.8), at(x, 2., 1.), at(x, 3., 2.8)];
                m.tube("metal", &bend(&path, 1.), 0.26, 8);
                m.ball("metal", at(x, 3., 2.9), 0.42);
                m.disc("metal", at(x, 0.7, 2.8), at(x, 0.95, 2.8), 0.7);
            }
        });
    }
    for (key, title) in [("towel-hung-24", "Towel Bar with Bath Towel 24\""), ("towel-pair-30", "Towel Bar with Towel Pair 30\"")] {
        let it = acc(key.into(), title.into(), EXTRAS, "bath-towel", "Dressed towel bar", 26., 90.)
            .paint(&[("fabric", if key == "towel-hung-24" { "fabric-gray" } else { "fabric-cream" })]);
        c.add(it, |m| {
            let l = if key == "towel-hung-24" { 24. } else { 30. };
            for x in [-l * 0.5, l * 0.5] {
                bracket(m, x, 22., 2.8, 0);
            }
            bar(m, l * 0.5, 2.8, 22., 0);
            if l < 25. {
                towel(m, [-8., 8.], 2.8, 22., 21.);
            } else {
                towel(m, [-13., -1.], 2.8, 22., 21.);
                towel(m, [1.5, 11.5], 2.8, 22., 15.);
            }
        });
    }
    for l in [20., 24.] {
        let it = acc(format!("hotel-shelf-{l}"), format!("Hotel Towel Shelf {l}\""), EXTRAS, "bath-towel", "Wire shelf, folded towels and lower bar", 58., 90. + l * 2.);
        c.add(it, |m| {
            let k = l * 0.5;
            for i in 0..6 {
                let y = 1.2 + i as f64 * 1.7;
                m.rod("metal", at(-k, y, 6.), at(k, y, 6.), 0.26);
            }
            for x in [-k, k] {
                m.rod("metal", at(x, 0.2, 6.), at(x, 9.7, 6.), 0.36);
                m.rod("metal", at(x, 0.2, 1.4), at(x, 4., 1.4), 0.3);
                m.block("metal", [x - 0.6, x + 0.6], [0., 0.3], [0., 7.]);
            }
            m.rod("metal", at(-k, 4., 1.4), at(k, 4., 1.4), 0.34);
            stack(m, [-k + 2., k - 2.], [1., 9.4], 6.3, 3);
        });
    }
    for (w, h, count) in [(20., 28., 7), (20., 40., 9), (24., 47., 11), (24., 60., 14), (30., 71., 16)] {
        let it = acc(format!("heated-rail-{w}x{h}"), format!("Heated Towel Rail {w}\" x {h}\""), EXTRAS, "bath-warmer", "Ladder radiator with grouped rungs", 20., 180. + h * 5.);
        c.add(it, |m| {
            for x in [-w * 0.5 + 0.8, w * 0.5 - 0.8] {
                m.block("metal", [x - 0.7, x + 0.7], [2., 3.3], [0., h]);
                for z in [4., h - 4.] {
                    m.rod("metal", at(x, 0., z), at(x, 2.1, z), 0.5);
                }
            }
            for i in 0..count {
                // Leave gaps between groups of rungs for towels.
                let z = 2. + (h - 4.) * (i + i / 4) as f64 / (count - 1 + (count - 1) / 4) as f64;
                m.rod("metal", at(-w * 0.5 + 0.8, 2.8, z), at(w * 0.5 - 0.8, 2.8, z), 0.46);
            }
        });
    }
    let it = acc("heated-rail-swivel".into(), "Heated Towel Rail, Swivel Arms".into(), EXTRAS, "bath-warmer", "Four independent swivel arms", 36., 190.);
    c.add(it, |m| {
        m.rod("metal", at(-9., 2., 0.), at(-9., 2., 22.), 0.6);
        for z in [2., 20.] {
            m.disc("metal", at(-9., 0., z), at(-9., 2., z), 0.9);
        }
        for (i, a) in [0.15, 0.35, 0.6, 0.85_f64].into_iter().enumerate() {
            let z = 3. + i as f64 * 5.2;
            let e = at(-9. + 18. * a.cos(), 2. + 18. * a.sin(), z);
            m.tube("metal", &[at(-9., 2., z), e, at(e[0], e[1], z + 2.4), at(-9., 2., z + 2.4)], 0.34, 8);
        }
    });
    for h in [60., 72.] {
        let it = acc(format!("towel-ladder-{h}"), format!("Leaning Towel Ladder {h}\""), EXTRAS, "bath-towel", "Freestanding leaning timber ladder", 0., 110. + h)
            .paint(&[("wood", if h > 65. { "wood-walnut" } else { "wood-white-oak" }), ("fabric", "fabric-linen")]);
        let mut it = it;
        it.finishes.retain(|f| f.0 != "metal");
        c.add(it, |m| {
            let lean = |z: f64| lerp(14., 1.2, z / h);
            for x in [-9.5, 9.5] {
                m.pipe("wood", &[at(x, lean(0.), 0.), at(x, lean(h), h)], |_| 0.9, 8, false);
            }
            for i in 0..5 {
                let z = h * (0.18 + 0.18 * i as f64);
                m.rod("wood", at(-9.5, lean(z), z), at(9.5, lean(z), z), 0.6);
            }
            let z = h * 0.54;
            towel(m, [-6., 6.], lean(z), z, 16.);
        });
    }
    let it = acc("towel-stand".into(), "Towel Stand, Two Bars".into(), EXTRAS, "bath-towel", "Weighted base with two swing bars", 0., 120.);
    c.add(it, |m| {
        m.soft("metal", [-8., 8.], [-5., 5.], [0., 0.8], 0.4);
        for (x, z, s) in [(-1.5, 38., -1.), (1.5, 33., 1.)] {
            m.tube("metal", &bend(&[at(x, 0., 0.6), at(x, 0., z), at(x + s * 11., 0., z)], 2.), 0.45, 8);
        }
    });
    for (key, title) in [("stand", "Freestanding"), ("reserve", "Reserve Stand"), ("shelf", "Shelf Top"), ("double", "Double Roll")] {
        let wall = matches!(key, "shelf" | "double");
        let it = acc(format!("paper-{key}"), format!("Toilet Paper Holder, {title}"), EXTRAS, "bath-paper", "Paper holder with spare roll capacity", if wall { 24. } else { 0. }, 55.);
        c.add(it, |m| match key {
            "stand" => {
                m.lathe("metal", [0., 0.], &[[3.8, 0.], [3.8, 0.5], [0.5, 0.9], [0.4, 1.4]], 20);
                m.tube("metal", &bend(&[at(0., 0., 1.), at(0., 0., 25.), at(6.5, 0., 25.)], 1.5), 0.36, 8);
                paper_roll(m, [1.8, 6.], 0., 24.7);
            }
            "reserve" => {
                m.lathe("metal", [0., 0.], &[[3.6, 0.], [3.6, 0.6], [0.4, 0.8]], 20);
                m.rod("metal", at(0., 0., 0.7), at(0., 0., 21.), 0.4);
                for i in 0..4 {
                    let z = 0.8 + i as f64 * 4.4;
                    m.disc("paper", at(0., 0., z), at(0., 0., z + 4.2), 2.3);
                }
                m.ball("metal", at(0., 0., 21.), 0.8);
            }
            "shelf" => {
                m.soft("metal", [-5., 5.], [0., 4.6], [6.6, 7.1], 0.4);
                m.block("metal", [-5., 5.], [0., 0.3], [3., 7.]);
                m.tube("metal", &bend(&[at(3.6, 0.2, 4.), at(3.6, 2.9, 4.), at(-3., 2.9, 4.)], 0.8), 0.36, 8);
                paper_roll(m, [-2.4, 1.8], 2.9, 3.8);
            }
            _ => {
                m.block("metal", [-0.4, 0.4], [0., 3.], [2.8, 4.8]);
                m.rod("metal", at(-5.4, 2.9, 4.), at(5.4, 2.9, 4.), 0.36);
                paper_roll(m, [-5., -0.8], 2.9, 3.8);
                paper_roll(m, [0.8, 5.], 2.9, 3.8);
            }
        });
    }
    for (key, title) in [("round", "Round Canister"), ("square", "Square Canister"), ("wall", "Wall Mounted")] {
        let it = acc(format!("toilet-brush-{key}"), format!("Toilet Brush, {title}"), EXTRAS, "bath-paper", "Lidded brush holder", if key == "wall" { 6. } else { 0. }, 40.);
        c.add(it, |m| {
            let y = if key == "wall" { 3. } else { 0. };
            if key == "square" {
                m.soft("metal", [-1.9, 1.9], [-1.9, 1.9], [0., 11.], 0.4);
            } else {
                m.lathe("metal", [0., y], &[[1.9, 0.], [2., 0.3], [2., 10.6], [1.6, 11.]], 18);
            }
            if key == "wall" {
                bracket(m, 0., 9., 1.2, 1);
            }
            m.rod("metal", at(0., y, 11.), at(0., y, 17.), 0.35);
            m.disc("accent", at(0., y, 16.), at(0., y, 17.4), 0.55);
        });
    }

    // Safety hardware
    for l in [12., 16., 18., 24., 30., 42., 48.] {
        let it = acc(format!("grab-bar-{l}"), format!("Grab Bar, Straight {l}\""), SAFETY, "bath-safety", "1.25 in. round support bar", 33., 30. + l * 1.4)
            .words("grab bar,accessible,ada,safety,bath,support");
        c.add(it, |m| grab_bar(m, at(-l * 0.5, 2.2, 1.5), at(l * 0.5, 2.2, 1.5)));
    }
    for (key, title) in [
        ("vertical", "Vertical 18\""),
        ("diagonal", "Diagonal 24\""),
        ("elbow", "L-Shaped 24\" x 24\""),
        ("corner", "Two-Wall 36\" x 24\""),
        ("flip", "Flip-Up 30\""),
        ("floor", "Wall to Floor 30\""),
        ("suction-tub", "Tub Edge Rail"),
    ] {
        let floor = matches!(key, "floor" | "suction-tub");
        let it = acc(format!("grab-bar-{key}"), format!("Grab Bar, {title}"), SAFETY, "bath-safety", "Reinforced support rail", if floor { 0. } else { 30. }, 110.)
            .words("grab bar,accessible,ada,safety,bath,support");
        c.add(it, |m| match key {
            "vertical" => m.place(at(0., 0., 0.), 0., |m| {
                let q = [at(0., 0., 1.5), at(0., 2.2, 1.5), at(0., 2.2, 19.5), at(0., 0., 19.5)];
                m.tube("metal", &bend(&q, 1.4), 0.62, 10);
                for z in [1.5, 19.5] {
                    m.disc("metal", at(0., 0., z), at(0., 0.25, z), 1.5);
                }
            }),
            "diagonal" => grab_bar(m, at(-8.5, 2.2, 1.5), at(8.5, 2.2, 18.5)),
            "elbow" => {
                let q = [at(-12., 0., 1.5), at(-12., 2.2, 1.5), at(12., 2.2, 1.5), at(12., 2.2, 25.5), at(12., 0., 25.5)];
                m.tube("metal", &bend(&q, 1.6), 0.62, 10);
                for p in [at(-12., 0., 1.5), at(12., 0., 25.5), at(12., 0., 1.5)] {
                    m.disc("metal", p, at(p[0], 0.25, p[2]), 1.5);
                }
                m.rod("metal", at(12., 0., 1.5), at(12., 2.2, 1.5), 0.6);
            }
            "corner" => {
                let q = [at(36., 0., 1.5), at(36., 2.2, 1.5), at(2.2, 2.2, 1.5), at(2.2, 24., 1.5), at(0., 24., 1.5)];
                m.tube("metal", &bend(&q, 1.8), 0.62, 10);
                m.disc("metal", at(36., 0., 1.5), at(36., 0.25, 1.5), 1.5);
                m.disc("metal", at(0., 24., 1.5), at(0.25, 24., 1.5), 1.5);
            }
            "flip" => {
                m.soft("metal", [-2., 2.], [0., 0.5], [0., 9.], 0.2);
                let q = [at(0., 0.4, 7.5), at(0., 30., 7.5), at(0., 30., 2.5), at(0., 0.4, 2.)];
                m.tube("metal", &bend(&q, 2.4), 0.62, 10);
                m.rod("rubber", at(0., 20., 7.5), at(0., 27., 7.5), 0.72);
            }
            "floor" => {
                let q = [at(0., 0., 32.), at(0., 27., 32.), at(0., 27., 0.)];
                m.tube("metal", &bend(&q, 4.), 0.62, 10);
                m.disc("metal", at(0., 0., 32.), at(0., 0.25, 32.), 1.5);
                m.disc("metal", at(0., 27., 0.), at(0., 27., 0.25), 1.6);
            }
            _ => {
                let q = [at(-4., 0., 0.), at(-4., 0., 14.), at(4., 0., 14.), at(4., 0., 0.)];
                m.tube("metal", &bend(&q, 3.), 0.6, 10);
                m.soft("metal", [-6., 6.], [-1.2, 1.2], [0., 1.6], 0.4);
                m.soft("rubber", [-6., 6.], [-2.4, -1.1], [-5., 1.6], 0.4);
                m.soft("rubber", [-6., 6.], [1.1, 2.4], [-5., 1.6], 0.4);
            }
        });
    }
    for (key, title, back) in [("stool", "Adjustable Shower Stool", false), ("chair", "Shower Chair with Back", true), ("transfer", "Tub Transfer Bench", true)] {
        let it = acc(format!("bath-{key}"), title.into(), SAFETY, "bath-safety", "Slip-resistant feet and drained seat", 0., 70.)
            .paint(&[("metal", "metal-aluminum")])
            .words("shower chair,stool,accessible,safety,seat,bath")
            .island();
        c.add(it, |m| {
            let w = if key == "transfer" { 15. } else { 9. };
            m.soft("seat", [-w, w], [-7., 7.], [17., 18.4], 2.2);
            for i in -3..=3 {
                m.disc("rubber", at(i as f64 * 2., 0., 18.3), at(i as f64 * 2., 0., 18.44), 0.4);
            }
            for x in [-w + 1.5, w - 1.5] {
                for y in [-5.5, 5.5] {
                    m.rod("metal", at(x * 1.05, y * 1.2, 0.8), at(x, y, 17.), 0.5);
                    m.disc("rubber", at(x * 1.05, y * 1.2, 0.), at(x * 1.05, y * 1.2, 1.2), 0.9);
                }
                m.rod("metal", at(x * 1.02, -6.2, 8.), at(x * 1.02, 6.2, 8.), 0.35);
            }
            if back {
                m.soft("seat", [-w * 0.8, w * 0.8], [-7.6, -6.4], [23., 32.], 1.);
                for x in [-w * 0.6, w * 0.6] {
                    m.rod("metal", at(x, -6.6, 17.), at(x, -7.8, 31.), 0.45);
                }
            }
        });
    }
    let it = acc("toilet-frame".into(), "Toilet Safety Frame".into(), SAFETY, "bath-safety", "Freestanding frame with padded arms", 0., 75.)
        .paint(&[("metal", "metal-aluminum")])
        .words("toilet,rail,accessible,safety,support");
    c.add(it, |m| {
        for x in [-11., 11.] {
            let q = [at(x, -8., 0.), at(x, -8., 27.), at(x, 9., 27.), at(x, 9., 0.)];
            m.tube("metal", &bend(&q, 2.5), 0.55, 10);
            m.soft("rubber", [x - 1.2, x + 1.2], [-3.5, 7.], [27.2, 28.6], 0.6);
        }
        m.rod("metal", at(-11., -8., 14.), at(11., -8., 14.), 0.5);
    });

    // Mirrors and cabinets
    for (i, (kind, w, h)) in [
        ("Round", 24., 24.),
        ("Round", 30., 30.),
        ("Round", 36., 36.),
        ("Oval", 20., 30.),
        ("Oval", 24., 36.),
        ("Pill", 18., 36.),
        ("Pill", 24., 40.),
        ("Arched", 24., 36.),
        ("Arched", 30., 40.),
        ("Rounded", 24., 36.),
        ("Rounded", 36., 30.),
        ("Rounded", 60., 32.),
        ("Beveled", 24., 30.),
        ("Beveled", 48., 32.),
    ]
    .into_iter()
    .enumerate()
    {
        let slot = if i % 3 == 0 { "wood" } else { "metal" };
        let mut it = acc(format!("mirror-{}-{w}x{h}", kind.to_lowercase()), format!("Bath Mirror, {kind} {w}\" x {h}\""), MIRRORS, "bath-mirror", "Framed wall mirror", 42., 60. + w * h * 0.12)
            .words("mirror,vanity,bath,framed,wall");
        if slot == "wood" {
            it.finishes.clear();
            it = it.paint(&[("wood", "wood-oak")]);
        }
        c.add(it, |m| {
            let f = if slot == "wood" { 1.3 } else { 0.6 };
            m.border(slot, &shape(kind, w, h, 0.), &shape(kind, w, h, f), 0., 1.1);
            m.face("mirror", &shape(kind, w, h, f * 0.8), 0.2, 0.7);
        });
    }
    for (kind, w, h) in [("Round", 28., 28.), ("Pill", 22., 38.), ("Rounded", 24., 32.), ("Rounded", 36., 28.), ("Rounded", 48., 30.), ("Rounded", 60., 30.)] {
        let mut it = acc(format!("mirror-lit-{}-{w}x{h}", kind.to_lowercase()), format!("Lighted Mirror, {kind} {w}\" x {h}\""), MIRRORS, "bath-mirror", "Edge-lit mirror with halo and touch control", 42., 160. + w * h * 0.2)
            .words("mirror,led,lighted,vanity,backlit,bath")
            .lamp(500. + w * 12., at(0., 4., h * 0.5));
        it.finishes.clear();
        c.add(it, |m| {
            m.border("light", &shape(kind, w, h, 1.2), &shape(kind, w, h, 3.), 0., 0.9);
            m.face("mirror", &shape(kind, w, h, 0.), 0.9, 1.3);
            let band = |k: f64| shape(kind, w, h, k);
            m.border("light", &band(1.4), &band(2.), 1.25, 1.36);
            m.disc("light", at(0., 1.2, 4.2), at(0., 1.38, 4.2), 0.4);
        });
    }
    for (key, title) in [("magnifying", "Extending Magnifying"), ("tilting", "Tilting Pivot"), ("tabletop", "Tabletop Magnifying")] {
        let it = acc(format!("mirror-{key}"), format!("Bath Mirror, {title}"), MIRRORS, "bath-mirror", "Adjustable mirror", if key == "tabletop" { 0. } else { 46. }, 80.)
            .words("mirror,magnifying,shaving,makeup,bath");
        c.add(it, |m| {
            let glass = |m: &mut Mesh, y: f64, z: f64, r: f64| {
                let q: Vec<P3> = circle(0., z, r, 24).iter().map(|p| at(p[0], y, p[1])).collect();
                m.hoop("metal", &q, 0.32, 8);
                m.disc("mirror", at(0., y - 0.15, z), at(0., y + 0.15, z), r - 0.1);
            };
            match key {
                "magnifying" => {
                    m.soft("metal", [-1.6, 1.6], [0., 0.6], [1., 8.], 0.25);
                    for z in [3.4, 5.6] {
                        m.rod("metal", at(0., 0.6, z), at(5.5, 4., z), 0.22);
                        m.rod("metal", at(5.5, 4., z), at(0., 7.4, z), 0.22);
                    }
                    m.rod("metal", at(5.5, 4., 3.), at(5.5, 4., 6.), 0.4);
                    glass(m, 7.8, 4.6, 4.2);
                }
                "tilting" => {
                    for x in [-13., 13.] {
                        bracket(m, x, 15., 3., 2);
                    }
                    m.tilt(at(0., 3., 15.), 0.08, |m| {
                        let q = |k: f64| -> Vec<P2> {
                            shape("Rounded", 25., 30., k).iter().map(|p| [p[0], p[1] - 15.]).collect()
                        };
                        m.border("metal", &q(0.), &q(0.8), -0.5, 0.5);
                        m.face("mirror", &q(0.6), -0.3, 0.2);
                    });
                }
                _ => {
                    m.lathe("metal", [0., 0.], &[[3., 0.], [3., 0.4], [0.6, 1.], [0.4, 5.], [0.5, 8.]], 20);
                    let fork: Vec<P3> = (0..=10)
                        .map(|i| {
                            let (s, k) = (PI + PI * i as f64 / 10.).sin_cos();
                            at(4.6 * k, 0., 12.6 + 4.6 * s)
                        })
                        .collect();
                    m.tube("metal", &fork, 0.25, 6);
                    glass(m, 0., 12.6, 4.1);
                }
            }
        });
    }
    for (doors, w, h) in [(1, 15., 26.), (1, 20., 30.), (2, 24., 26.), (2, 30., 28.), (2, 36., 30.), (3, 48., 30.), (3, 60., 32.)] {
        let mut it = acc(format!("medicine-cabinet-{w}x{h}"), format!("Medicine Cabinet, {doors}-Door {w}\" x {h}\""), MIRRORS, "bath-cabinet", "Surface cabinet with beveled mirror doors", 44., 90. + w * 7.)
            .words("medicine cabinet,mirror,storage,vanity,bath");
        it.finishes.clear();
        c.add(it, |m| {
            m.block("cabinet", [-w * 0.5, w * 0.5], [0., 4.2], [0., h]);
            let l = w / doors as f64;
            for i in 0..doors {
                let x = -w * 0.5 + l * (i as f64 + 0.5);
                m.place(at(x, 0., 0.), 0., |m| {
                    let q = |k: f64| rect(-l * 0.5 + k, l * 0.5 - k, k, h - k);
                    m.border("metal", &q(0.08), &q(0.7), 4.2, 5.);
                    m.face("mirror", &q(0.6), 4.2, 4.8);
                });
            }
        });
    }
    for (key, title, w) in [("glass-18", "Glass 18\"", 18.), ("glass-24", "Glass 24\"", 24.), ("wood-24", "Timber 24\"", 24.), ("wood-36", "Timber 36\"", 36.), ("rail-20", "Railed 20\"", 20.)] {
        let glass = !key.starts_with("wood");
        let mut it = acc(format!("bath-shelf-{key}"), format!("Bath Shelf, {title}"), COUNTER, "bath-shelf", "Wall shelf", 50., 40. + w * 1.5)
            .words("shelf,bath,storage,wall,glass");
        if !glass {
            it.finishes.clear();
        }
        c.add(it, |m| {
            let k = w * 0.5;
            if !glass {
                m.soft("wood", [-k, k], [0., 6.], [0., 1.6], 0.3);
                if w > 30. {
                    m.soft("fabric", [-k + 3., -k + 13.], [0.8, 5.4], [1.6, 4.6], 0.8);
                }
                return m.lathe("soap", [k - 5., 3.], &[[1.4, 1.6], [1.5, 2.2], [1.4, 5.6], [0.5, 6.4], [0.5, 7.2]], 14);
            }
            m.soft("glass", [-k, k], [0.6, 5.6], [1., 1.35], 0.8);
            for x in [-k + 2.5, k - 2.5] {
                m.disc("metal", at(x, 0., 1.), at(x, 0.35, 1.), 1.);
                m.soft("metal", [x - 0.45, x + 0.45], [0.2, 2.6], [0.4, 1.7], 0.2);
            }
            if key.starts_with("rail") {
                let q = [at(-k + 0.5, 0.8, 2.6), at(-k + 0.5, 5.4, 2.6), at(k - 0.5, 5.4, 2.6), at(k - 0.5, 0.8, 2.6)];
                m.tube("metal", &bend(&q, 1.), 0.2, 8);
                for x in [-k + 1.5, 0., k - 1.5] {
                    m.rod("metal", at(x, 5.4, 1.2), at(x, 5.4, 2.6), 0.16);
                }
            }
        });
    }
    for (tiers, title) in [(1, "Single"), (2, "Two-Tier"), (3, "Three-Tier")] {
        let it = acc(format!("shower-caddy-corner-{tiers}"), format!("Shower Caddy, Corner {title}"), COUNTER, "bath-shelf", "Wire corner baskets", 44., 30. + tiers as f64 * 18.)
            .words("shower caddy,basket,corner,storage,bath");
        c.add(it, |m| {
            for t in 0..tiers {
                let z = t as f64 * 12.;
                for (r, h) in [(8.4, z + 3.), (8.4, z + 0.3)] {
                    // Clipped corners keep the wire from folding on itself.
                    let mut q = vec![at(0.4, 1., h), at(1., 0.4, h), at(r - 0.2, 0.4, h), at(r + 0.37, 0.95, h)];
                    q.extend((1..8).map(|i| {
                        let (s, k) = (FRAC_PI_2 * i as f64 / 8.).sin_cos();
                        at(0.4 + r * k, 0.4 + r * s, h)
                    }));
                    q.extend([at(0.95, r + 0.37, h), at(0.4, r - 0.2, h)]);
                    m.hoop("metal", &q, 0.2, 6);
                }
                for i in 1..6 {
                    let x = 0.4 + i as f64 * 1.35;
                    let y = 0.4 + (8.4f64.powi(2) - (x - 0.4).powi(2)).sqrt();
                    m.rod("metal", at(x, 0.4, z + 0.3), at(x, y, z + 0.3), 0.12);
                }
                m.lathe("soap", [3., 3.], &[[1.2, z + 0.4], [1.2, z + 5.], [0.4, z + 5.8], [0.4, z + 6.8]], 12);
            }
            if tiers > 1 {
                m.rod("metal", at(0.6, 0.6, 0.), at(0.6, 0.6, tiers as f64 * 12. - 8.), 0.3);
            }
        });
    }
    let it = acc("shower-caddy-hanging".into(), "Shower Caddy, Over the Head".into(), COUNTER, "bath-shelf", "Two baskets hung from a shower arm", 50., 35.)
        .words("shower caddy,basket,hanging,storage,bath");
    c.add(it, |m| {
        let q = [at(-1.6, 0.8, 0.), at(-1.6, 0.8, 24.), at(1.6, 0.8, 24.), at(1.6, 0.8, 0.)];
        m.tube("metal", &bend(&q, 1.6), 0.24, 6);
        for z in [0.2, 11.] {
            for h in [z, z + 2.6] {
                let q: Vec<P3> = rounded(-5., 5., 0.6, 5., 1., 2).iter().map(|p| at(p[0], p[1], h)).collect();
                m.hoop("metal", &q, 0.17, 6);
            }
            for i in 0..8 {
                let x = -4.2 + i as f64 * 1.2;
                m.rod("metal", at(x, 0.6, z), at(x, 5., z), 0.1);
            }
        }
    });

    // Freestanding and counter items
    for (key, title) in [
        ("dispenser", "Soap Dispenser"),
        ("dispenser-wall", "Soap Dispenser, Wall Mounted"),
        ("dispenser-trio", "Soap Dispenser, Triple Wall Bar"),
        ("tumbler", "Tumbler and Toothbrushes"),
        ("tumbler-wall", "Tumbler Holder, Wall Mounted"),
        ("soap-dish", "Soap Dish with Bar"),
        ("soap-dish-wall", "Soap Dish, Wall Mounted"),
        ("cotton-jars", "Cotton Jar Set"),
        ("tray-set", "Vanity Tray Set"),
        ("tissue-cube", "Tissue Box Cover"),
        ("guest-towels", "Guest Towel Tray"),
        ("reed-diffuser", "Reed Diffuser"),
    ] {
        let wall = key.ends_with("wall") || key == "dispenser-trio";
        let mut it = item(format!("counter-{key}"), title, COUNTER)
            .family("bath-counter")
            .note("Coordinated counter accessory")
            .words("bath,vanity,counter,soap,accessory,decor")
            .cost(28.);
        if wall {
            it = it.wall(42.);
        }
        c.add(it, |m| {
            let bottle = |m: &mut Mesh, x: f64, y: f64, z: f64| {
                let q = [[1.35, z], [1.5, z + 0.3], [1.5, z + 4.6], [0.7, z + 5.3], [0.7, z + 5.7]];
                m.lathe("body", [x, y], &q, 18);
                m.disc("metal", at(x, y, z + 5.6), at(x, y, z + 6.2), 0.75);
                m.rod("metal", at(x, y, z + 6.1), at(x, y, z + 7.2), 0.22);
                m.tube("metal", &[at(x, y - 0.3, z + 7.2), at(x, y + 1.8, z + 7.2), at(x, y + 2., z + 6.7)], 0.24, 8);
            };
            let cup = |m: &mut Mesh, y: f64| {
                let q = [[1.3, 0.], [1.5, 0.3], [1.6, 4.2], [1.4, 4.2], [1.25, 0.5]];
                m.lathe("body", [0., y], &q, 18);
                for (i, s) in ["accent", "rubber"].into_iter().enumerate() {
                    let k = i as f64 * 1.4 - 0.7;
                    m.rod(s, at(-k, y, 0.6), at(k * 1.6, y + 0.4, 7.), 0.17);
                    m.block("soap", [k * 1.6 - 0.2, k * 1.6 + 0.2], [y + 0.2, y + 0.8], [6.5, 7.6]);
                }
            };
            let dish = |m: &mut Mesh, y: f64| {
                m.loft(
                    "body",
                    &[(1.8, 1.3, 0.), (2.5, 1.8, 0.9), (2.2, 1.5, 0.9), (1.6, 1.1, 0.4)].map(|(a, b, z)| {
                        lift(&rounded(-a, a, y - b, y + b, 0.9, 4), z)
                    }),
                    false,
                );
                m.soft("soap", [-1.5, 1.5], [y - 0.9, y + 0.9], [0.45, 1.4], 0.8);
            };
            match key {
                "dispenser" => bottle(m, 0., 0., 0.),
                "dispenser-wall" => {
                    bracket(m, 0., 2.6, 1.5, 0);
                    bottle(m, 0., 3., 0.);
                }
                "dispenser-trio" => {
                    m.block("metal", [-6.4, 6.4], [0., 0.5], [2., 3.2]);
                    for x in [-4.2, 0., 4.2] {
                        m.block("metal", [x - 0.5, x + 0.5], [0.4, 1.6], [2.2, 3.]);
                        bottle(m, x, 2.9, 0.);
                    }
                }
                "tumbler" => cup(m, 0.),
                "tumbler-wall" => {
                    bracket(m, 0., 2.4, 1.6, 0);
                    cup(m, 3.);
                    let q: Vec<P3> = circle(0., 3., 1.65, 20).iter().map(|p| at(p[0], p[1], 2.8)).collect();
                    m.hoop("metal", &q, 0.18, 6);
                }
                "soap-dish" => dish(m, 0.),
                "soap-dish-wall" => {
                    bracket(m, 0., 0.5, 1.5, 0);
                    dish(m, 2.9);
                }
                "cotton-jars" => {
                    for (x, r, h) in [(-2.2, 1.9, 5.), (2., 1.6, 3.6)] {
                        m.lathe("glass", [x, 0.], &[[r, 0.], [r, h], [r - 0.15, h], [r - 0.15, 0.2]], 18);
                        m.lathe("metal", [x, 0.], &[[r + 0.1, h], [r + 0.1, h + 0.5], [0.4, h + 0.7]], 18);
                        m.ball("metal", at(x, 0., h + 1.), 0.4);
                        for i in 0..5 {
                            let a = i as f64 * 2.4;
                            m.ball("fabric", at(x + a.cos() * 0.8, a.sin() * 0.8, 0.8 + i as f64 * 0.45), 0.65);
                        }
                    }
                }
                "tray-set" => {
                    let q = |k: f64| rounded(-6.5 + k, 6.5 - k, -3.5 + k, 3.5 - k, 1., 3);
                    m.loft("wood", &[lift(&q(0.), 0.), lift(&q(0.), 1.), lift(&q(0.4), 1.), lift(&q(0.4), 0.4)], false);
                    bottle(m, -3.8, 0., 0.4);
                    bottle(m, -0.4, 0., 0.4);
                    m.lathe("soap", [3.6, 0.], &[[1.6, 0.4], [1.6, 3.2], [1.4, 3.2], [1.4, 2.6]], 16);
                    m.rod("rubber", at(3.6, 0., 2.6), at(3.6, 0., 3.), 0.06);
                }
                "tissue-cube" => {
                    let q = |k: f64| rounded(-2.6 + k, 2.6 - k, -2.6 + k, 2.6 - k, 0.5, 3);
                    m.loft("body", &[lift(&q(0.), 0.), lift(&q(0.), 5.4), lift(&q(1.4), 5.5), lift(&q(1.5), 5.)], false);
                    m.loft("paper", &[lift(&q(1.6), 4.9), lift(&rounded(-0.6, 0.9, -0.5, 0.5, 0.2, 3), 6.4), lift(&rounded(-1.4, 1.1, -0.2, 0.2, 0.1, 3), 7.8)], false);
                }
                "guest-towels" => {
                    m.soft("wood", [-4.6, 4.6], [-2.8, 2.8], [0., 0.6], 0.5);
                    stack(m, [-4., 4.], [-2.2, 2.2], 0.6, 3);
                    m.block("metal", [-4.6, 4.6], [-0.3, 0.3], [5., 5.4]);
                }
                _ => {
                    m.lathe("glass", [0., 0.], &[[1.3, 0.], [1.5, 0.3], [1.5, 3.], [0.6, 3.8], [0.6, 4.8]], 18);
                    for i in 0..6 {
                        let a = TAU * i as f64 / 6.;
                        m.tube("wood", &[at(-a.cos() * 0.25, -a.sin() * 0.25, 4.6), at(a.cos() * 1.9, a.sin() * 1.9, 11.)], 0.07, 5);
                    }
                }
            }
        });
    }
    for (key, title, r, h) in [("step-round", "Round Step Can", 4.8, 12.), ("step-tall", "Tall Step Can", 5.6, 24.), ("open", "Open Waste Basket", 4.6, 11.)] {
        let it = item(format!("waste-{key}"), title, COUNTER)
            .family("bath-storage")
            .note("Bath waste bin")
            .words("waste basket,trash,bin,bath")
            .cost(35. + h * 2.)
            .paint(&[("metal", if h > 20. { "metal-stainless" } else { "metal-brushed" })]);
        c.add(it, |m| {
            if key == "open" {
                m.lathe("metal", [0., 0.], &[[r * 0.8, 0.], [r, h], [r - 0.2, h], [r * 0.8 - 0.2, 0.4]], 24);
                return;
            }
            m.lathe("rubber", [0., 0.], &[[r, 0.], [r, 0.8]], 24);
            m.lathe("metal", [0., 0.], &[[r - 0.2, 0.7], [r - 0.2, h]], 24);
            m.lathe("metal", [0., 0.], &[[r, h], [r, h + 0.6], [r * 0.6, h + 1.4], [0.2, h + 1.6]], 24);
            m.soft("metal", [-1.6, 1.6], [r - 0.6, r + 1.8], [0.3, 0.9], 0.3);
        });
    }
    for (key, title) in [("round-wicker", "Round Hamper"), ("divided", "Divided Laundry Hamper"), ("bench", "Hamper Bench")] {
        let it = item(format!("hamper-{key}"), title, COUNTER)
            .family("bath-storage")
            .note("Lidded laundry storage")
            .words("hamper,laundry,basket,storage,bath")
            .cost(90.);
        c.add(it, |m| match key {
            "round-wicker" => {
                let mut q = vec![[7., 0.]];
                for i in 0..14 {
                    let z = 0.8 + i as f64 * 1.5;
                    let r = 7. + 1.6 * (z / 22. * PI * 0.8).sin();
                    q.push([r + 0.25, z]);
                    q.push([r - 0.1, z + 0.75]);
                }
                q.push([7.4, 22.]);
                m.lathe("wood", [0., 0.], &q, 20);
                m.lathe("wood", [0., 0.], &[[8., 22.], [8.2, 22.8], [6., 23.6], [1., 23.9]], 20);
                m.ball("metal", at(0., 0., 24.3), 0.7);
            }
            "divided" => {
                for x in [-12., 12.] {
                    m.rod("metal", at(x, -7., 0.), at(x, 7., 28.), 0.45);
                    m.rod("metal", at(x, 7., 0.), at(x, -7., 28.), 0.45);
                }
                for y in [-7., 7.] {
                    m.rod("metal", at(-12., y, 28.), at(12., y, 28.), 0.45);
                }
                for x in [[-11.4, -0.3], [0.3, 11.4]] {
                    let q = |k: f64| rounded(x[0] + k, x[1] - k, -6.6 + k, 6.6 - k, 1.2, 3);
                    m.loft("fabric", &[lift(&q(1.5), 4.), lift(&q(0.), 27.6), lift(&q(0.3), 27.6), lift(&q(1.8), 4.6)], false);
                }
            }
            _ => {
                for i in 0..9 {
                    let x = -14.6 + i as f64 * 3.3;
                    m.block("wood", [x, x + 2.8], [7., 7.7], [3., 17.]);
                    m.block("wood", [x, x + 2.8], [-7.7, -7.], [3., 17.]);
                }
                for x in [[-15., -14.2], [14.2, 15.]] {
                    m.block("wood", x, [-7., 7.], [3., 17.]);
                }
                for x in [-14., 14.] {
                    for y in [-6.6, 6.6] {
                        m.block("wood", [x - 0.9, x + 0.9], [y - 0.9, y + 0.9], [0., 17.]);
                    }
                }
                m.block("wood", [-14.4, 14.4], [-7., 7.], [3., 3.8]);
                m.soft("wood", [-15.6, 15.6], [-8.4, 8.4], [17., 18.2], 0.4);
                m.soft("fabric", [-15., 15.], [-7.8, 7.8], [18.2, 20.4], 1.2);
            }
        });
    }
    for (key, title, w, d, kind) in [
        ("rectangle", "Bath Mat 24\" x 17\"", 24., 17., 0),
        ("runner", "Bath Runner 60\" x 22\"", 60., 22., 0),
        ("contour", "Contour Toilet Mat", 22., 20., 1),
        ("teak", "Teak Bath Mat", 28., 18., 2),
        ("round", "Round Bath Mat 30\"", 30., 30., 3),
    ] {
        let it = item(format!("mat-{key}"), title, COUNTER)
            .family("bath-mat")
            .note("Bath floor mat")
            .words("bath mat,rug,floor,towel")
            .cost(25. + w)
            .island();
        c.add(it, |m| match kind {
            0 => {
                m.soft("fabric", [-w * 0.5, w * 0.5], [-d * 0.5, d * 0.5], [0., 0.55], 1.2);
                let q = |k: f64| lift(&rounded(-w * 0.5 + k, w * 0.5 - k, -d * 0.5 + k, d * 0.5 - k, 0.6, 2), 0.);
                let up = |k: f64, z: f64| q(k).iter().map(|p| at(p[0], p[1], z)).collect::<Vec<_>>();
                m.loft("fabric", &[up(1.8, 0.5), up(1.8, 0.75), up(2.6, 0.75), up(2.6, 0.5)], true);
            }
            1 => {
                let mut q = vec![[-11., -10.], [-6.5, -10.], [-6.5, 1.]];
                q.extend((1..8).map(|i| {
                    let (s, k) = (PI - PI * i as f64 / 8.).sin_cos();
                    [6.5 * k, 1. + 5. * s]
                }));
                q.extend([[6.5, 1.], [6.5, -10.], [11., -10.], [11., 9.], [10., 10.], [-10., 10.], [-11., 9.]]);
                m.prism("fabric", &q, 0., 0.6);
            }
            2 => {
                for y in [-6., 0., 6.] {
                    m.block("wood", [-w * 0.5 + 1., w * 0.5 - 1.], [y - 0.6, y + 0.6], [0., 0.6]);
                }
                slats(m, [-w * 0.5, w * 0.5], [-d * 0.5, d * 0.5], 0.6, 11);
            }
            _ => m.lathe("fabric", [0., 0.], &[[14.8, 0.], [15., 0.2], [14.8, 0.6], [12.4, 0.6], [12.2, 0.45], [11.6, 0.45], [11.4, 0.6]], 32),
        });
    }
    for (key, title) in [("bridge-wood", "Tub Tray, Timber"), ("bridge-metal", "Tub Tray, Expanding Wire")] {
        let it = item(format!("tub-{key}"), title, COUNTER)
            .family("bath-counter")
            .note("Bridge tray for a bathtub rim")
            .words("bathtub,tray,caddy,reading,bath")
            .cost(48.)
            .raised(22.);
        c.add(it, |m| {
            if key == "bridge-wood" {
                for y in [-3.6, -1.2, 1.2, 3.6] {
                    m.soft("wood", [-16., 16.], [y - 1.05, y + 1.05], [0.6, 1.3], 0.2);
                }
                for x in [-11., 11.] {
                    m.block("wood", [x - 0.6, x + 0.6], [-4.4, 4.4], [0., 0.65]);
                }
                m.lathe("glass", [9., 0.], &[[1.2, 1.3], [0.2, 1.5], [0.2, 4.], [1.4, 5.4], [1.2, 7.4]], 14);
            } else {
                for i in 0..7 {
                    let y = -3.6 + i as f64 * 1.2;
                    m.rod("metal", at(-16., y, 0.4), at(16., y, 0.4), 0.16);
                }
                for x in [-7., 7.] {
                    m.tube("metal", &bend(&[at(x, -4.2, 2.6), at(x, -4.2, 0.2), at(x, 4.2, 0.2), at(x, 4.2, 2.6)], 0.8), 0.2, 6);
                }
            }
            m.soft("soap", [-1.8, 1.8], [-1.1, 1.1], [1.3, 2.3], 0.8);
        });
    }
    for (key, title) in [("teak", "Bath Stool, Teak"), ("round", "Bath Stool, Upholstered Round"), ("step", "Bath Step Stool")] {
        let it = item(format!("stool-{key}"), title, COUNTER)
            .family("bath-storage")
            .note("Compact bathroom seat")
            .words("stool,seat,step,bath")
            .cost(85.)
            .island();
        c.add(it, |m| match key {
            "teak" => {
                slats(m, [-8., 8.], [-6., 6.], 16.8, 6);
                slats(m, [-7., 7.], [-5., 5.], 6., 5);
                for x in [-6.6, 6.6] {
                    for y in [-4.9, 4.9] {
                        m.block("wood", [x - 0.8, x + 0.8], [y - 0.8, y + 0.8], [0., 16.8]);
                    }
                    m.block("wood", [x - 0.5, x + 0.5], [-4.9, 4.9], [15., 16.8]);
                }
            }
            "round" => {
                m.lathe("fabric", [0., 0.], &[[7.6, 14.], [8., 14.6], [8., 17.], [7., 18.], [2., 18.4]], 24);
                m.lathe("metal", [0., 0.], &[[7.4, 13.2], [7.8, 13.2], [7.8, 14.1], [7.4, 14.1]], 24);
                for i in 0..4 {
                    let a = FRAC_PI_2 * (i as f64 + 0.5);
                    m.rod("metal", at(a.cos() * 7.4, a.sin() * 7.4, 0.), at(a.cos() * 6.4, a.sin() * 6.4, 13.4), 0.45);
                }
            }
            _ => {
                m.soft("wood", [-8., 8.], [-1., 8.], [6., 7.], 0.4);
                m.soft("wood", [-8., 8.], [-8., 0.5], [13., 14.], 0.4);
                for x in [[-7.4, -6.6], [6.6, 7.4]] {
                    let q = [[-7.6, 0.], [7.4, 0.], [7.4, 6.], [0., 6.], [0., 13.], [-7.6, 13.]];
                    m.run("wood", &q, x[0], x[1]);
                }
            }
        });
    }
    for (key, title, w, h) in [("etagere", "Over-Toilet Shelving 26\"", 26., 66.), ("tower", "Open Bath Tower 14\"", 14., 60.), ("ladder", "Ladder Shelf 24\"", 24., 68.)] {
        let it = item(format!("shelving-{key}"), title, COUNTER)
            .family("bath-storage")
            .note("Open bath storage dressed with towels")
            .words("shelf,etagere,storage,over toilet,linen,bath")
            .cost(150.)
            .paint(&[("metal", "metal-black"), ("wood", "wood-oak")]);
        c.add(it, |m| {
            let k = w * 0.5;
            let levels: &[f64] = if key == "etagere" { &[36., 48., 60.] } else { &[8., 22., 36., 50.] };
            for (i, z) in levels.iter().enumerate() {
                let d = if key == "ladder" { 15. - i as f64 * 3. } else { 9. };
                m.soft("wood", [-k + 0.4, k - 0.4], [0.4, d], [*z, z + 0.9], 0.2);
                if i % 2 == 0 {
                    stack(m, [-k + 2., -k + 11.5], [1.4, d - 0.8], z + 0.9, 3);
                } else {
                    m.lathe("body", [0., d * 0.5], &[[1.6, z + 0.9], [2.2, z + 2.4], [1.9, z + 4.], [1.5, z + 4.2]], 14);
                    for j in 0..5 {
                        let a = j as f64 * 1.3;
                        m.ball("plant", at(a.cos() * 1.4, d * 0.5 + a.sin() * 1.4, z + 5. + j as f64 * 0.4), 1.4);
                    }
                }
            }
            for x in [-k, k] {
                if key == "ladder" {
                    m.tube("metal", &[at(x, 16., 0.), at(x, 1., h)], 0.6, 8);
                } else {
                    for y in [0.6, 8.8] {
                        m.block("metal", [x - 0.4, x + 0.4], [y - 0.4, y + 0.4], [0., h]);
                    }
                    m.block("metal", [x - 0.4, x + 0.4], [0.2, 9.2], [h - 0.8, h]);
                }
            }
            if key != "ladder" {
                m.block("metal", [-k, k], [0.2, 1.], [h - 0.8, h]);
            }
        });
    }
    let it = item("scale-digital", "Digital Bath Scale", COUNTER)
        .family("bath-counter")
        .note("Low glass platform scale")
        .words("scale,weight,bath")
        .cost(35.)
        .island();
    c.add(it, |m| {
        m.soft("rubber", [-4.8, 4.8], [-4.8, 4.8], [0., 0.7], 0.6);
        m.soft("glass", [-6., 6.], [-6., 6.], [0.7, 1.05], 1.);
        m.block("screen", [-1.6, 1.6], [-4.8, -3.4], [0.9, 1.1]);
        for x in [-3.2, 3.2] {
            m.soft("metal", [x - 0.9, x + 0.9], [-2., 4.6], [1., 1.12], 0.8);
        }
    });
}

// Sinks, faucets, toilets and vanities

const BASINS: &str = "Plumbing/Bath/Sinks and Vanities";
const TOILETS: &str = "Plumbing/Bath/Toilets and Bidets";

fn faucet(m: &mut Mesh, kind: &str, p: P3) {
    m.place(p, 0., |m| match kind {
        "single" => {
            m.lathe("metal", [0., 0.], &[[1.1, 0.], [1.1, 0.3], [0.8, 0.5], [0.8, 5.], [0.6, 5.3]], 16);
            m.tube("metal", &bend(&[at(0., 0., 3.8), at(0., 4.6, 4.6), at(0., 4.9, 3.6)], 0.6), 0.48, 10);
            m.rod("metal", at(0., 0., 5.2), at(0., -2., 6.8), 0.22);
        }
        "tall" => {
            m.disc("metal", at(0., 0., 0.), at(0., 0., 0.4), 1.2);
            m.tube("metal", &bend(&[at(0., 0., 0.2), at(0., 0., 11.), at(0., 5.6, 11.), at(0., 5.6, 9.)], 2.6), 0.6, 10);
            m.rod("metal", at(0.5, 0., 5.), at(2.6, 0., 5.6), 0.24);
        }
        "square" => {
            m.block("metal", [-0.85, 0.85], [-0.85, 0.85], [0., 5.4]);
            m.block("metal", [-0.7, 0.7], [0.8, 5.4], [4.2, 5.]);
            m.block("metal", [-0.4, 0.4], [-0.6, 2.8], [5.7, 6.]);
            m.block("metal", [-0.3, 0.3], [-0.4, 0.2], [5.3, 5.8]);
        }
        "waterfall" => {
            m.block("metal", [-1.4, 1.4], [-1., 1.], [0., 4.8]);
            m.run("metal", &[[0.8, 3.8], [5., 3.5], [5., 3.8], [0.8, 4.2]], -1.4, 1.4);
            m.rod("metal", at(0., 0., 4.7), at(0., 0., 5.8), 0.6);
            m.rod("metal", at(0., 0., 5.5), at(2.2, 0., 5.8), 0.2);
        }
        _ => {
            // Three-piece sets share the spacing but not the spout.
            let bridge = kind == "bridge";
            for x in [-4., 4.] {
                m.lathe("metal", [x, 0.], &[[1.2, 0.], [1.2, 0.3], [0.6, 0.7], [0.6, 2.4], [0.8, 2.8]], 14);
                if kind == "cross" || bridge {
                    m.rod("metal", at(x - 1.3, 0., 3.), at(x + 1.3, 0., 3.), 0.25);
                    m.rod("metal", at(x, -1.3, 3.), at(x, 1.3, 3.), 0.25);
                } else {
                    m.rod("metal", at(x, 0., 2.7), at(x + x.signum() * 2.2, 0., 2.9), 0.26);
                }
            }
            if bridge {
                m.rod("metal", at(-4., 0., 1.8), at(4., 0., 1.8), 0.42);
            } else {
                m.disc("metal", at(0., 0., 0.), at(0., 0., 0.4), 1.2);
            }
            let h = if bridge { 9. } else { 5.5 };
            let base = if bridge { 1.8 } else { 0.2 };
            m.tube("metal", &bend(&[at(0., 0., base), at(0., 0., h), at(0., 5., h), at(0., 5., h - 1.6)], 2.2), 0.5, 10);
        }
    });
}
fn wall_faucet(m: &mut Mesh, y: f64, z: f64) {
    for x in [-4., 0., 4.] {
        m.disc("metal", at(x, y, z), at(x, y + 0.35, z), 1.1);
    }
    m.tube("metal", &bend(&[at(0., y + 0.2, z), at(0., y + 7., z), at(0., y + 7.2, z - 1.)], 0.8), 0.48, 10);
    for x in [-4., 4.] {
        m.rod("metal", at(x, y + 0.3, z), at(x, y + 1.9, z), 0.5);
        m.rod("metal", at(x, y + 1.6, z), at(x, y + 1.9, z + 2.4), 0.22);
    }
}
fn basin(m: &mut Mesh, c: P2, half: P2, e: f64, z: P2) {
    let q = rays(half[0], half[1], 4);
    let r = |k: f64, h: f64| lift(&oval(&q, c, half[0] - k, half[1] - k, e), h);
    let h = z[1] - z[0];
    m.loft(
        "sink",
        &[
            r(half[1] * 0.35, z[0]),
            r(half[1] * 0.1, z[0] + h * 0.4),
            r(0., z[1] - 0.15),
            r(0.15, z[1]),
            r(0.5, z[1]),
            r(0.7, z[1] - 0.4),
            r(half[1] * 0.25, z[0] + h * 0.45),
            r(half[1] * 0.6, z[0] + 0.6),
        ],
        false,
    );
    m.disc("metal", at(c[0], c[1], z[0] + 0.55), at(c[0], c[1], z[0] + 0.75), 0.9);
    m.mark(&oval(&rays(half[0], half[1], 3), c, half[0] - 0.8, half[1] - 0.8, e), true, false);
}
/// Cabinet box with drawer fronts, pulls and a counter.
fn floating_vanity(m: &mut Mesh, w: f64, bowls: usize, kind: usize) {
    let a = w * 0.5;
    // The box stays open at the top, under the bowls.
    let b = a - 0.3;
    m.block("cabinet", [-b, b], [0., 20.2], [0., 12.8]);
    for y in [[0., 0.8], [19.4, 20.2]] {
        m.block("cabinet", [-b, b], y, [12.8, 18.]);
    }
    for x in [[-b, -b + 0.8], [b - 0.8, b]] {
        m.block("cabinet", x, [0.8, 19.4], [12.8, 18.]);
    }
    let columns = (w / 18.).round().max(1.) as usize;
    let l = (w - 0.6) / columns as f64;
    for i in 0..columns {
        let x = -a + 0.3 + l * i as f64;
        for z in [[0.2, 8.8], [9.1, 17.8]] {
            let (p, q) = ([x + 0.12, x + l - 0.12], z);
            if kind == 1 {
                m.block("cabinet", p, [20.2, 20.7], q);
                let f = |k: f64| rect(p[0] + k, p[1] - k, q[0] + k, q[1] - k);
                m.border("cabinet", &f(0.), &f(1.8), 20.7, 21.);
            } else {
                m.block("cabinet", p, [20.2, 21.], q);
            }
            let c = (p[0] + p[1]) * 0.5;
            let h = q[1] - 1.7;
            m.rod("metal", at(c - 3., 21.9, h), at(c + 3., 21.9, h), 0.22);
            for s in [-2.4, 2.4] {
                m.rod("metal", at(c + s, 20.9, h), at(c + s, 21.9, h), 0.2);
            }
        }
    }
    // The counter is made around the bowls, so each remains open.
    let centers: Vec<f64> = (0..bowls).map(|i| -a + w * (i as f64 + 0.5) / bowls as f64).collect();
    let (y0, y1) = (5.6, 18.4);
    let hole = if bowls > 1 { 8.5 } else { (a - 4.).min(9.5) };
    m.block("top", [-a, a], [0., y0], [18., 19.2]);
    m.block("top", [-a, a], [y1, 22.], [18., 19.2]);
    let mut x = -a;
    for c in &centers {
        m.block("top", [x, c - hole], [y0, y1], [18., 19.2]);
        x = c + hole;
    }
    m.block("top", [x, a], [y0, y1], [18., 19.2]);
    m.block("top", [-a, a], [0., 0.8], [19.2, 22.5]);
    // Draw the counter as one piece in plan, without its joints.
    m.outlines.clear();
    m.outlines.push(Outline { pts: rect(-a, a, 0., 22.), top: 20., area: w * 22., glass: false });
    for c in centers {
        let o = [c, (y0 + y1) * 0.5];
        let half = [hole, (y1 - y0) * 0.5];
        let q = rays(half[0], half[1], 4);
        let r = |k: f64, e: f64, z: f64| lift(&oval(&q, o, half[0] - k, half[1] - k, e), z);
        m.loft(
            "sink",
            &[r(0.1, 90., 13.), r(0.1, 90., 19.1), r(0.5, 8., 19.1), r(1., 6., 15.), r(2.4, 4., 13.6)],
            false,
        );
        m.mark(&oval(&q, o, half[0] - 0.5, half[1] - 0.5, 8.), true, false);
        m.disc("metal", at(o[0], o[1], 13.5), at(o[0], o[1], 13.8), 0.9);
        faucet(m, ["single", "wide", "square"][kind % 3], at(c, 3., 19.2));
    }
}
fn toilet(m: &mut Mesh, kind: &str) {
    let hung = kind == "wall-hung" || kind == "bidet-hung";
    let y = if hung { 11. } else { 18. };
    let q = rays(7.2, 9.5, 4);
    let egg = |k: f64, z: f64, w: f64, y: f64| -> Vec<P3> {
        oval(&q, [0., y], 7.2 * w - k, 9.5 * w.max(0.8) - k, 2.3)
            .iter()
            .map(|p| at(p[0] * (1. - (p[1] - y) * 0.006), p[1], z))
            .collect()
    };
    let foot = if hung { 6. } else { 0. };
    m.loft(
        "body",
        &[
            egg(0., foot, if hung { 0.6 } else { 0.72 }, y - 2.),
            egg(0., foot + 3., 0.72, y - 1.5),
            egg(0., 11., 0.92, y - 0.3),
            egg(0., 15., 1., y),
            egg(0.3, 15.5, 1., y),
            egg(1.6, 15.5, 1., y),
            egg(2.2, 13.5, 1., y),
            egg(3.8, 9., 0.9, y),
        ],
        false,
    );
    if !hung {
        m.soft("body", [-4.8, 4.8], [1., 14.], [0., 14.8], 1.5);
    } else {
        m.soft("body", [-6.6, 6.6], [0., 8.], [8.5, 15.4], 1.5);
    }
    if kind.starts_with("bidet") {
        faucet(m, "single", at(0., y - 8.4, 15.5));
        m.mark(&oval(&rays(5., 7., 1), [0., y], 5., 7., 2.3), true, false);
        return;
    }
    m.loft("seat", &[egg(0.1, 15.5, 1., y), egg(-0.2, 15.8, 1., y), egg(0., 16.5, 1., y), egg(0.8, 16.8, 1., y)], false);
    for x in [-2.6, 2.6] {
        m.rod("metal", at(x - 0.8, y - 9.2, 16.2), at(x + 0.8, y - 9.2, 16.2), 0.45);
    }
    match kind {
        "two-piece" => {
            m.soft("body", [-8.8, 8.8], [0.4, 8.2], [14.7, 28.], 1.4);
            m.soft("body", [-9.3, 9.3], [0., 8.7], [28., 29.4], 1.4);
            m.disc("metal", at(-6.4, 8.1, 25.4), at(-6.4, 8.9, 25.4), 0.7);
            m.rod("metal", at(-6.4, 8.9, 25.4), at(-3.6, 9.1, 25.), 0.25);
        }
        "one-piece" => {
            let r = |x: f64, y: f64, z: f64| lift(&rounded(-x, x, 0.4, y, 1.8, 3), z);
            m.loft("body", &[r(5., 11., 12.), r(7., 10., 17.), r(7.6, 8.4, 23.), r(7.4, 8., 26.), r(6.8, 7.6, 26.6)], false);
            m.disc("metal", at(0., 4., 26.5), at(0., 4., 26.9), 1.);
        }
        "high-tank" => {
            m.soft("body", [-8., 8.], [0.4, 7.], [66., 77.], 1.);
            m.soft("body", [-8.5, 8.5], [0., 7.5], [77., 78.2], 1.);
            m.rod("metal", at(0., 3., 15.), at(0., 3., 66.4), 0.75);
            m.rod("metal", at(7.2, 6.2, 44.), at(7.2, 6.2, 66.), 0.1);
            m.lathe("soap", [7.2, 6.2], &[[0.3, 40.], [0.8, 41.], [0.5, 43.], [0.2, 44.]], 10);
            for x in [-6., 6.] {
                m.block("metal", [x - 0.4, x + 0.4], [0., 6.], [65., 66.]);
            }
        }
        "smart" => {
            m.soft("body", [-7.4, 7.4], [0.4, 10.], [13., 20.5], 2.);
            m.block("screen", [2.4, 6.], [3., 6.], [20.4, 20.7]);
            m.disc("light", at(-4., 9.8, 17.), at(-4., 10.1, 17.), 0.5);
            m.disc("metal", at(7.2, 5., 17.), at(8., 5., 17.), 1.);
        }
        _ => {
            m.soft("body", [-10., 10.], [-0.6, 0.02], [0., 20.], 0.2);
            m.soft("metal", [-4.8, 4.8], [-0.6, 0.1], [38., 44.5], 0.3);
            for x in [-2., 2.] {
                m.disc("metal", at(x, 0.05, 41.2), at(x, 0.4, 41.2), 1.5);
            }
        }
    }
}

fn vanity_area(c: &mut Catalog) {
    let mut n = 0;
    let mut fit = |key: String, name: String, cat, family, note: &str, cost: f64| {
        n += 1;
        item(key, name, cat)
            .family(family)
            .note(note)
            .words("bath,sink,lavatory,faucet,vanity,bathroom,toilet")
            .cost(cost)
            .paint(&[("metal", FINISH_CYCLE[n % 6])])
    };
    for (key, title) in [
        ("single", "Single Lever"),
        ("tall", "Tall Vessel Arc"),
        ("square", "Square Single Lever"),
        ("waterfall", "Open Waterfall"),
        ("wide", "Widespread Levers"),
        ("cross", "Widespread Cross Handles"),
        ("bridge", "Traditional Bridge"),
    ] {
        let it = fit(format!("faucet-{key}"), format!("Bath Faucet, {title}"), BASINS, "bath-faucet", "Counter-mounted lavatory faucet", 160.)
            .raised(34.)
            .supply(20.);
        c.add(it, |m| faucet(m, key, [0.; 3]));
    }
    let it = fit("faucet-wall".into(), "Bath Faucet, Wall Mounted".into(), BASINS, "bath-faucet", "Three-hole wall lavatory faucet", 230.)
        .wall(40.)
        .supply(41.);
    c.add(it, |m| wall_faucet(m, 0., 1.2));
    for (key, title, half, e, h, finish) in [
        ("round", "Round 16\"", [8., 8.], 2., 5., "porcelain-white"),
        ("oval", "Oval 22\" x 14\"", [11., 7.], 2.2, 5.2, "porcelain-white"),
        ("square", "Square 15\"", [7.5, 7.5], 9., 4.8, "ceramic-black"),
        ("rectangle", "Rectangular 23\" x 14\"", [11.5, 7.], 12., 4.6, "concrete-polished"),
        ("stone", "Low Stone Bowl 18\"", [9., 9.], 2., 3.8, "stone-travertine"),
        ("copper", "Deep Copper Bowl 14\"", [7., 7.], 2., 6., "metal-copper"),
    ] {
        let it = fit(format!("vessel-{key}"), format!("Vessel Sink, {title}"), BASINS, "bath-basin", "Counter-mounted open basin", 190.)
            .paint(&[("sink", finish)])
            .raised(34.)
            .water(20., 8., 1.25);
        c.add(it, |m| basin(m, [0., 0.], half, e, [0., h]));
    }
    for (key, title) in [("pedestal-fluted", "Pedestal Sink, Fluted Column"), ("pedestal-round", "Pedestal Sink, Freestanding Cylinder"), ("console", "Console Sink, Metal Legs 30\""), ("wall-ledge", "Wall Sink with Ledge 24\""), ("trough", "Trough Sink, Wall Mounted 48\"")] {
        let wall = matches!(key, "wall-ledge" | "trough");
        let mut it = fit(key.into(), title.into(), BASINS, "bath-basin", "Complete lavatory with fitted faucet", 420.)
            .water(20., 4., 1.25);
        if wall {
            it = it.wall(26.);
        }
        c.add(it, |m| match key {
            "pedestal-fluted" => {
                let q: Vec<P2> = (0..32)
                    .map(|i| {
                        let a = TAU * i as f64 / 32.;
                        let r = if i % 2 == 0 { 4.4 } else { 3.9 };
                        [r * a.cos(), 9. + r * a.sin()]
                    })
                    .collect();
                m.soft("sink", [-6., 6.], [3., 15.], [0., 2.4], 1.);
                m.prism("sink", &q, 2.4, 27.);
                box_tub_sink(m, 24., 19., 27., 34.);
                faucet(m, "cross", at(0., 3., 34.));
            }
            "pedestal-round" => {
                m.lathe(
                    "sink",
                    [0., 9.],
                    &[[7.4, 0.], [7.8, 0.4], [8.6, 33.6], [8.4, 34.], [7.6, 34.], [7., 31.], [4., 28.5], [1.2, 28.]],
                    30,
                );
                m.disc("metal", at(0., 9., 27.9), at(0., 9., 28.2), 1.1);
                m.mark_ring([0., 9.], 7.4);
                m.tube("metal", &bend(&[at(0., -1.4, 0.), at(0., -1.4, 43.), at(0., 6., 43.), at(0., 6., 41.)], 2.5), 0.6, 10);
                m.rod("metal", at(0.4, -1.4, 37.), at(2.6, -1.4, 37.8), 0.25);
            }
            "console" => {
                box_tub_sink(m, 30., 20., 28., 34.);
                for x in [-13.6, 13.6] {
                    for y in [1.4, 18.6] {
                        m.rod("metal", at(x, y, 0.), at(x, y, 28.2), 0.55);
                        m.disc("metal", at(x, y, 0.), at(x, y, 0.5), 0.95);
                    }
                    m.rod("metal", at(x, 1.4, 10.), at(x, 18.6, 10.), 0.35);
                }
                m.rod("metal", at(-13.6, 18.6, 23.), at(13.6, 18.6, 23.), 0.4);
                for y in [4., 8., 12., 16.] {
                    m.rod("metal", at(-13.6, y, 10.), at(13.6, y, 10.), 0.25);
                }
                stack(m, [-8., 8.], [4., 16.], 10.3, 2);
                faucet(m, "bridge", at(0., 3., 34.));
            }
            "wall-ledge" => {
                box_tub_sink(m, 24., 18., 0., 6.);
                m.rod("metal", at(0., 9.5, -5.), at(0., 9.5, 0.2), 0.6);
                m.disc("metal", at(0., 9.5, -7.), at(0., 9.5, -4.4), 1.3);
                m.rod("metal", at(0., 0., -5.6), at(0., 9.5, -5.6), 0.55);
                faucet(m, "square", at(0., 3., 6.));
            }
            _ => {
                box_tub_sink(m, 48., 18., 0., 7.);
                for x in [-12., 12.] {
                    m.place(at(x, 0., 0.), 0., |m| wall_faucet(m, 0., 14.));
                }
                m.soft("metal", [-22., 22.], [18., 19.4], [2.5, 3.3], 0.3);
            }
        });
    }
    let cabinets = ["wood-walnut", "cabinet-white", "wood-white-oak", "cabinet-navy", "cabinet-sage"];
    for (i, (w, bowls)) in [(24., 1), (30., 1), (36., 1), (42., 1), (48., 1), (60., 2), (72., 2)].into_iter().enumerate() {
        let it = fit(format!("vanity-floating-{w}"), format!("Floating Vanity {w}\"{}", if bowls > 1 { " Double" } else { "" }), BASINS, "bath-vanity", "Wall-hung drawers, counter, basin and faucet", 500. + w * 16.)
            .paint(&[("cabinet", cabinets[i % 5])])
            .wall(15.)
            .water(20., 4., 1.25);
        c.add(it, |m| floating_vanity(m, w, bowls, i));
    }
    for (w, h) in [(14., 60.), (18., 72.)] {
        let it = fit(format!("tall-cabinet-{w}"), format!("Tall Wall Linen Cabinet {w}\""), MIRRORS, "bath-cabinet", "Wall-hung cabinet with two doors and open niche", 380. + w * 10.)
            .paint(&[("cabinet", "wood-white-oak")])
            .wall(12.);
        c.add(it, |m| {
            let a = w * 0.5;
            m.block("cabinet", [-a, a], [0., 0.6], [0., h]);
            for x in [[-a, -a + 0.8], [a - 0.8, a]] {
                m.block("cabinet", x, [0.6, 12.], [0., h]);
            }
            for z in [0., h * 0.4, h * 0.6, h - 0.8] {
                m.block("cabinet", [-a + 0.8, a - 0.8], [0.6, 12.], [z, z + 0.8]);
            }
            for z in [[0.1, h * 0.4 + 0.4], [h * 0.6 + 0.4, h - 0.1]] {
                m.block("cabinet", [-a + 0.1, a - 0.1], [12., 12.8], z);
                let c = (z[0] + z[1]) * 0.5;
                m.block("metal", [a - 2.2, a - 1.8], [12.8, 13.8], [c - 4., c + 4.]);
            }
            stack(m, [-a + 1.6, a - 1.6], [1.4, 11.], h * 0.4 + 0.8, 4);
        });
    }
    for (key, title, cost) in [
        ("two-piece", "Toilet, Two-Piece Elongated", 260.),
        ("one-piece", "Toilet, One-Piece Skirted", 480.),
        ("high-tank", "Toilet, Traditional High Tank", 980.),
        ("smart", "Toilet, Tankless Washlet", 1700.),
        ("wall-hung", "Toilet, Wall-Hung with Flush Plate", 620.),
        ("bidet-floor", "Bidet, Floor Mounted", 420.),
        ("bidet-hung", "Bidet, Wall-Hung", 460.),
    ] {
        let mut it = fit(format!("wc-{key}"), title.into(), TOILETS, "bath-toilet", "Vitreous china fixture", cost);
        it.water = Some(if key.starts_with("bidet") {
            (true, true, true, 8., 6., 1.25)
        } else {
            (false, true, true, 8., 12., 3.)
        });
        c.add(it, |m| toilet(m, key));
    }
}
/// Rectangular lavatory with a shallow bowl and a rear ledge.
fn box_tub_sink(m: &mut Mesh, w: f64, d: f64, z0: f64, z1: f64) {
    let (a, b) = (w * 0.5, d * 0.5);
    let q = rays(a, b, 4);
    let outer = |k: f64, z: f64| lift(&oval(&q, [0., b], a - k, b - k, 12.), z);
    let well = |k: f64, z: f64| lift(&oval(&q, [0., b + 1.8], a - 2.2 - k, b - 3.4 - k, 5.), z);
    m.loft(
        "sink",
        &[
            outer(2.5, z0),
            outer(0.2, z0 + 1.6),
            outer(0., z1 - 0.4),
            outer(0.4, z1),
            well(0., z1),
            well(0.5, z1 - 0.6),
            well(1.8, z0 + 1.7),
            well(3.4, z0 + 1.2),
        ],
        false,
    );
    m.disc("metal", at(0., b + 1.8, z0 + 1.1), at(0., b + 1.8, z0 + 1.4), 0.9);
    m.mark(&oval(&rays(a - 2.2, b - 3.4, 1), [0., b + 1.8], a - 2.2, b - 3.4, 5.), true, false);
}

// Fireplaces

const LINEAR: &str = "Fireplaces/Linear and Modern";
const BUILT_IN: &str = "Fireplaces/Traditional and Masonry";
const ELECTRIC: &str = "Fireplaces/Electric";
const MANTELS: &str = "Fireplaces/Mantels and Surrounds";
const STOVES: &str = "Fireplaces/Stoves";
const HEARTHS: &str = "Fireplaces/Hearths and Accessories";
const OUTDOOR: &str = "Fireplaces/Outdoor";

fn logs(m: &mut Mesh, c: P3, w: f64, d: f64, seed: usize) {
    let r = (d * 0.17).clamp(0.7, 2.6);
    for (i, (y, z, turn, l)) in [
        (-d * 0.24, r, 0.05, 0.94),
        (d * 0.24, r, -0.07, 0.86),
        (0., r * 2.7, 0.16, 0.8),
        (d * 0.05, r * 3.9, -0.32, 0.52),
    ]
    .into_iter()
    .enumerate()
    {
        m.place(at(c[0], c[1] + y, c[2]), turn, |m| {
            let k = w * 0.5 * l;
            let path: Vec<P3> = (0..=5)
                .map(|j| {
                    let v = vary(seed * 97 + i * 13 + j);
                    at(lerp(-k, k, j as f64 / 5.), (v - 0.5) * r * 0.35, z + (v - 0.5) * r * 0.2)
                })
                .collect();
            m.pipe("logs", &path, |j| r * (0.82 + 0.3 * vary(seed * 31 + i * 7 + j)), 8, false);
            if i < 3 {
                let x = lerp(-k, k, 0.25 + 0.5 * vary(seed + i));
                m.pipe("logs", &[at(x, 0., z), at(x + r, r * 0.6, z + r * 1.5)], |j| r * (0.45 - 0.1 * j as f64), 6, false);
            }
        });
    }
}
fn flames(m: &mut Mesh, c: P3, w: f64, d: f64, h: f64) {
    let n = (w / (h * 0.8)).round().clamp(1., 9.) as usize;
    for i in 0..n {
        let x = c[0] + w * ((i as f64 + 0.5) / n as f64 - 0.5);
        let v = vary(n * 17 + i);
        let size = (w / n as f64 * 1.15).min(h * 1.1);
        let y = c[1] + (v - 0.5) * d * 0.25;
        m.cards("flame", at(x, y, c[2]), size, h * (0.78 + 0.22 * v), 0.5 + v);
        m.cards("flameCore", at(x, y, c[2]), size * 0.6, h * (0.45 + 0.15 * v), 0.9 + v);
    }
}
fn embers(m: &mut Mesh, c: P3, w: f64, d: f64) {
    let q = |k: f64| oval(&rays(w * 0.5, d * 0.5, 2), [c[0], c[1]], w * 0.5 * k, d * 0.5 * k, 3.);
    m.loft("embers", &[lift(&q(1.), c[2]), lift(&q(0.88), c[2] + 0.5), lift(&q(0.5), c[2] + 0.9)], false);
}
fn grate(m: &mut Mesh, c: P3, w: f64, d: f64, h: f64) {
    let n = (w / 3.2).round().max(3.) as usize;
    for i in 0..n {
        let x = c[0] + lerp(-w * 0.5, w * 0.5, i as f64 / (n - 1) as f64);
        let q = [
            at(x, c[1] - d * 0.5, c[2] + h),
            at(x, c[1] + d * 0.42, c[2] + h),
            at(x, c[1] + d * 0.5, c[2] + h + 2.4),
        ];
        m.tube("grate", &q, 0.32, 6);
    }
    for y in [-d * 0.34, d * 0.3] {
        let y = c[1] + y;
        let (a, b) = (c[0] - w * 0.5, c[0] + w * 0.5);
        m.rod("grate", at(a, y, c[2] + h - 0.5), at(b, y, c[2] + h - 0.5), 0.34);
        for x in [a + 1., b - 1.] {
            m.rod("grate", at(x, y, c[2]), at(x, y, c[2] + h - 0.3), 0.34);
        }
    }
}
fn log_fire(m: &mut Mesh, c: P3, w: f64, d: f64, h: f64, seed: usize) {
    let lift = (h * 0.12).min(3.2);
    grate(m, c, w, d, lift);
    embers(m, at(c[0], c[1], c[2] + 0.02), w * 0.9, d * 0.8);
    logs(m, at(c[0], c[1], c[2] + lift + 0.2), w * 0.94, d * 0.9, seed);
    flames(m, at(c[0], c[1], c[2] + lift + 1.), w * 0.7, d, h * 0.72);
}
/// Glass beads or stones scattered over a burner tray.
fn beads(m: &mut Mesh, x: P2, y: P2, z: f64, size: f64, seed: usize) {
    m.block("media", x, y, [z, z + size * 0.4]);
    let area = (x[1] - x[0]) * (y[1] - y[0]);
    let n = ((area / (size * size * 3.5)) as usize).clamp(8, 90);
    for i in 0..n {
        let v = |k: usize| vary(seed * 1009 + i * 5 + k);
        let r = size * (0.45 + 0.3 * v(0));
        let r = r.min((y[1] - y[0]) * 0.45);
        // A shuffled row along the tray keeps the coverage even.
        let t = (i as f64 + 0.2 + 0.6 * v(1)) / n as f64;
        let c = at(
            lerp(x[0] + r, x[1] - r, t),
            lerp(y[0] + r, y[1] - r, v(2)),
            z + size * 0.4,
        );
        let a = v(3) * TAU;
        let ring = |k: f64, h: f64| -> Vec<P3> {
            (0..5)
                .map(|j| {
                    let (s, e) = (a + TAU * j as f64 / 5.).sin_cos();
                    at(c[0] + r * k * e, c[1] + r * k * s, c[2] + h * r)
                })
                .collect()
        };
        m.loft("media", &[ring(0.9, -0.3), ring(0.55, 0.75)], false);
    }
}
fn driftwood(m: &mut Mesh, c: P3, w: f64, d: f64, seed: usize) {
    let n = (w / 9.).round().max(3.) as usize;
    for i in 0..n {
        let v = |k: usize| vary(seed * 71 + i * 3 + k);
        let x = c[0] + w * ((i as f64 + 0.5) / n as f64 - 0.5);
        m.place(at(x, c[1] + (v(0) - 0.5) * d * 0.3, c[2]), (v(1) - 0.5) * 0.9, |m| {
            let l = 5.2 + 2. * v(2);
            let q = [at(-l, 0., 0.6), at(-l * 0.3, 0.5, 1.), at(l * 0.4, -0.3, 1.7), at(l, 0.2, 1.4 + v(1))];
            m.pipe("logs", &q, |j| [0.7, 0.95, 0.85, 0.45][j], 7, false);
        });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Bed {
    Glass,
    Logs,
    Stones,
}
/// Linear firebox. `open` lists the glazed sides: front, back, left, right.
fn linear_box(m: &mut Mesh, w: f64, h: f64, d: f64, open: [bool; 4], bed: Bed, seed: usize) {
    let (a, b) = (w * 0.5, d * 0.5);
    let e = 1.6;
    m.block("unit", [-a, a], [-b, b], [0., 2.4]);
    m.block("unit", [-a, a], [-b, b], [h - 2., h]);
    for (s, on) in [(1., open[0]), (-1., open[1])] {
        let y = |t: f64| {
            let (p, q) = (s * (b - t), s * b);
            [p.min(q), p.max(q)]
        };
        if on {
            let z = [2.4, h - 2.];
            let x = [if open[2] { -a + 0.4 } else { -a + e }, if open[3] { a - 0.4 } else { a - e }];
            let g = [y(0.7)[0], y(0.7)[1] - 0.35];
            m.block("firescreen", x, if s > 0. { g } else { [y(0.7)[0] + 0.35, y(0.7)[1]] }, z);
        } else {
            m.block("unit", [-a, a], y(1.), [2.4, h - 2.]);
            m.block("firebox", [-a + 1., a - 1.], [-b + 1., -b + 1.4], [2.4, h - 2.]);
        }
    }
    for (s, on) in [(-1., open[2]), (1., open[3])] {
        let x = |t: f64, u: f64| {
            let (p, q) = (s * (a - t), s * (a - u));
            [p.min(q), p.max(q)]
        };
        let y = [-b + if open[1] { 0. } else { 1. }, b];
        if on {
            m.block("firescreen", x(0.4, 0.), [y[0], b], [2.4, h - 2.]);
        } else {
            m.block("unit", x(e, 0.), y, [2.4, h - 2.]);
        }
    }
    let (tx, ty) = (a - 3., (b - 1.8).min(5.));
    m.block("trim", [-tx - 0.4, tx + 0.4], [-ty - 0.4, ty + 0.4], [2.4, 2.7]);
    let size = if bed == Bed::Stones { 2.2 } else { 1. };
    beads(m, [-tx, tx], [-ty, ty], 2.7, size, seed);
    if bed == Bed::Logs {
        driftwood(m, at(0., 0., 3.2), w - 8., ty * 2., seed);
    }
    flames(m, at(0., 0., 3.1), w - 9., ty * 2., (h - 6.) * 0.75);
}

/// Mass around an opening, with a splayed firebrick lining. The face is at
/// y = 0 and the body goes back to -d. Arch 1 is round, 2 is pointed.
struct Opening {
    w: f64,
    h: f64,
    d: f64,
    ow: f64,
    oh: f64,
    sill: f64,
    arch: usize,
}
impl Opening {
    /// Edge of the opening from the left foot, over the top, to the right.
    fn edge(&self, grow: f64) -> Vec<P2> {
        let a = self.ow * 0.5 + grow;
        let (s, t) = (self.sill, self.sill + self.oh + grow);
        match self.arch {
            0 => vec![[-a, s], [-a, t], [a, t], [a, s]],
            1 => {
                let rise = self.ow * 0.22;
                let mut q = vec![[-a, s]];
                q.extend((0..=14).map(|i| {
                    let x = lerp(-1., 1., i as f64 / 14.);
                    [a * x, t - rise * (1. - (1. - x * x * 0.999).sqrt())]
                }));
                q.push([a, s]);
                q
            }
            _ => {
                let rise = self.ow * 0.2;
                let mut q = vec![[-a, s]];
                q.extend((0..=12).map(|i| {
                    let x = lerp(-1., 1., i as f64 / 12.);
                    [a * x, t - rise * x.abs().powf(1.5)]
                }));
                q.push([a, s]);
                q
            }
        }
    }
    fn draw(&self, m: &mut Mesh, slot: &'static str, deep: f64) {
        let a = self.w * 0.5;
        let mut q = vec![[-a, self.sill]];
        q.extend(self.edge(0.));
        q.extend([[a, self.sill], [a, self.h], [-a, self.h]]);
        m.face(slot, &q, -deep, 0.);
        if self.sill > 0. {
            m.block(slot, [-a, a], [-deep, 0.], [0., self.sill]);
        }
        if self.d > deep + 0.05 {
            m.block(slot, [-a, a], [-self.d, -deep], [0., self.h]);
        }
        let (o, top) = (self.ow * 0.5, self.sill + self.oh);
        let splay = (deep * 0.35).min(self.ow * 0.16);
        for s in [-1., 1.] {
            let q = [[s * (o + 0.05), -0.6], [s * (o + 0.05), -deep + 0.02], [s * (o - splay), -deep + 0.02]];
            m.prism("firebox", &q, self.sill, top);
        }
        m.block("firebox", [-o + splay * 0.9, o - splay * 0.9], [-deep, -deep + 0.5], [self.sill, top]);
        m.block("firebox", [-o, o], [-deep, -0.05], [self.sill, self.sill + 0.4]);
        m.mark(&[[-o, 0.], [-o + splay, -deep], [o - splay, -deep], [o, 0.]], true, true);
    }
    fn fire(&self, m: &mut Mesh, deep: f64, seed: usize) {
        let c = at(0., -deep * 0.5, self.sill + 0.4);
        log_fire(m, c, self.ow * 0.62, deep * 0.62, self.oh * 0.85, seed);
    }
}
/// Black trim and doors for a factory-built firebox.
fn unit_front(m: &mut Mesh, o: &Opening, style: usize) {
    let border = |k: f64| {
        let mut q = o.edge(k);
        let n = q.len();
        q[0][1] = o.sill - k;
        q[n - 1][1] = o.sill - k;
        q
    };
    m.border("unit", &border(1.8), &border(-0.6), 0., 0.9);
    m.face("firescreen", &border(-0.5), 0.1, 0.35);
    if style == 1 {
        // Upper and lower grilles.
        for z in [o.sill - 5.4, o.sill + o.oh + 2.2] {
            m.block("unit", [-o.ow * 0.5 - 1.8, o.ow * 0.5 + 1.8], [0., 0.25], [z, z + 3.4]);
            for i in 0..4 {
                let z = z + 0.3 + i as f64 * 0.8;
                m.run("unit", &[[0.2, z], [1., z + 0.1], [1., z + 0.25], [0.2, z + 0.5]], -o.ow * 0.5 - 1.4, o.ow * 0.5 + 1.4);
            }
        }
    }
    if style == 2 {
        m.block("unit", [-0.5, 0.5], [0.3, 0.9], [o.sill, o.sill + o.oh - 0.4]);
        for x in [-1.8, 1.8] {
            m.rod("accent", at(x, 1.4, o.sill + o.oh * 0.45), at(x, 1.4, o.sill + o.oh * 0.6), 0.25);
            for z in [0.46, 0.59] {
                let z = o.sill + o.oh * z;
                m.rod("accent", at(x, 0.3, z), at(x, 1.4, z), 0.2);
            }
        }
    }
}

fn fireplaces(c: &mut Catalog) {
    const WORDS: &str = "fireplace,gas,linear,modern,ribbon,fire,direct vent";
    let gas = |key: String, title: String, cat, family, note: &str, cost: f64, glow: P3| {
        item(key, format!("Fireplace, {title}"), cat)
            .family(family)
            .note(note)
            .words(WORDS)
            .cost(cost)
            .gas()
            .fire(450., glow)
    };
    let kinds = [
        (Bed::Glass, "Glass Bed", 16., &[36., 42., 48., 60., 72., 84., 96., 120.][..]),
        (Bed::Logs, "Driftwood", 20., &[40., 50., 60., 72., 84.][..]),
        (Bed::Stones, "River Stone", 24., &[38., 46., 54., 66.][..]),
    ];
    for (bed, title, h, sizes) in kinds {
        for (i, w) in sizes.iter().copied().enumerate() {
            let it = gas(
                format!("linear-{}-{w}", title.to_lowercase().replace(' ', "-")),
                format!("Linear {title} {w}\""),
                LINEAR,
                "linear-fireplace",
                "Single-sided direct-vent linear gas unit",
                1900. + w * 38.,
                at(0., 4., 9.),
            )
            .paint(&[("media", ["glass-tinted", "glass-frosted", "stone-river-rock"][bed as usize]), ("firebox", "metal-black")])
            .wall(20.);
            c.add(it, |m| {
                linear_box(m, w, h, 14., [true, false, false, false], bed, i + 1);
                let q = |k: f64| rect(-w * 0.5 - k, w * 0.5 + k, -k, h + k);
                m.border("trim", &q(1.2), &q(-1.2), 6.9, 7.5);
            });
        }
    }
    for (title, key, open, sizes, d) in [
        ("See-Through", "see-through", [true, true, false, false], &[40., 50., 60., 72., 96.][..], 18.),
        ("Left Corner", "corner-left", [true, false, true, false], &[40., 50., 60., 72.][..], 18.),
        ("Right Corner", "corner-right", [true, false, false, true], &[40., 50., 60., 72.][..], 18.),
        ("Three-Sided Bay", "bay", [true, false, true, true], &[44., 54., 64., 76., 88.][..], 20.),
        ("Peninsula", "peninsula", [true, true, false, true], &[48., 60., 72.][..], 22.),
        ("Four-Sided Island", "island", [true, true, true, true], &[42., 54., 66.][..], 24.),
    ] {
        for (i, w) in sizes.iter().copied().enumerate() {
            let mut it = gas(
                format!("linear-{key}-{w}"),
                format!("{title} {w}\""),
                LINEAR,
                "linear-fireplace",
                "Multi-sided direct-vent linear gas unit",
                3600. + w * 45.,
                at(0., 0., 10.),
            )
            .paint(&[("media", ["glass-tinted", "glass-frosted", "stone-river-rock"][i % 3])])
            .raised(18.);
            if open[1] || open[3] && open[2] {
                it = it.island();
            } else {
                it = it.paint(&[("firebox", "metal-black")]);
            }
            c.add(it, |m| linear_box(m, w, 22., d, open, [Bed::Glass, Bed::Logs, Bed::Stones][i % 3], i + 40));
        }
    }

    // Finished linear walls: chimney breast, bench and television niche.
    for (i, (w, unit, tv, side)) in [
        (72., 48., false, 0.),
        (84., 60., false, 0.),
        (96., 72., false, 0.),
        (84., 60., true, 0.),
        (96., 72., true, 0.),
        (120., 60., true, 24.),
        (144., 72., true, 32.),
        (120., 48., false, 32.),
    ]
    .into_iter()
    .enumerate()
    {
        let title = match (tv, side > 0.) {
            (true, true) => "Media Wall with Shelves",
            (true, false) => "Media Wall with Screen Niche",
            (false, true) => "Feature Wall with Shelves",
            _ => "Feature Wall with Bench",
        };
        let it = gas(
            format!("wall-{}-{w}", title.to_lowercase().replace(' ', "-")),
            format!("{title} {w}\""),
            LINEAR,
            "fireplace-wall",
            "Built-out wall, linear gas unit and floating hearth",
            5200. + w * 42.,
            at(0., 4., 24.),
        )
        .paint(&[
            ("chase", ["paint-white", "stone-travertine", "concrete-polished", "tile-marble"][i % 4]),
            ("hearth", ["wood-walnut", "stone-granite-black", "counter-quartz-white"][i % 3]),
            ("firebox", "metal-black"),
        ]);
        c.add(it, |m| {
            let k = w * 0.5 - side;
            let (u, z0, z1) = (unit * 0.5, 16., 32.);
            let top = 96.;
            m.block("chase", [-k, k], [-18., 0.], [0., z0]);
            for x in [[-k, -u], [u, k]] {
                m.block("chase", x, [-18., 0.], [z0, z1]);
            }
            if tv {
                let (t, v0, v1) = (u - 1., 42., 42. + (unit - 2.) * 0.58);
                m.block("chase", [-k, k], [-18., 0.], [z1, v0]);
                for x in [[-k, -t], [t, k]] {
                    m.block("chase", x, [-18., 0.], [v0, v1]);
                }
                m.block("chase", [-t, t], [-18., -5.], [v0, v1]);
                m.block("chase", [-k, k], [-18., 0.], [v1, top]);
                m.block("trim", [-t + 2., t - 2.], [-5., -3.2], [v0 + 2., v1 - 2.]);
                m.block("screen", [-t + 2.4, t - 2.4], [-3.2, -3.], [v0 + 2.4, v1 - 2.4]);
            } else {
                m.block("chase", [-k, k], [-18., 0.], [z1, top]);
            }
            m.place(at(0., -7., z0), 0., |m| {
                linear_box(m, unit - 0.2, 15.9, 13.6, [true, false, false, false], Bed::Glass, i + 80);
            });
            m.soft("hearth", [-k, k], [-0.5, 13.], [z0 - 4., z0 - 0.4], 0.4);
            if side > 0. {
                for s in [-1., 1.] {
                    let x = [s * k, s * w * 0.5];
                    let x = [x[0].min(x[1]), x[0].max(x[1])];
                    m.block("mantel", x, [-18., -4.], [0., 26.]);
                    m.block("mantel", x, [-18., -17.4], [26., top]);
                    let c = (x[0] + x[1]) * 0.5;
                    m.block("trim", [c - 0.2, c + 0.2], [-4., -3.9], [1., 25.]);
                    for z in [40., 56., 72., 88.] {
                        m.block("hearth", x, [-17.4, -5.], [z, z + 1.6]);
                    }
                    let edge = if s < 0. { [x[0], x[0] + 0.8] } else { [x[1] - 0.8, x[1]] };
                    m.block("mantel", edge, [-17.4, -4.5], [26., top]);
                }
            }
        });
    }

    // Electric units
    let electric = |key: String, title: String, note: &str, cost: f64, glow: P3| {
        item(key, format!("Electric Fireplace, {title}"), ELECTRIC)
            .family("electric-fireplace")
            .note(note)
            .words("fireplace,electric,led,heater,flame,modern")
            .cost(cost)
            .fire(350., glow)
    };
    for (i, w) in [30., 36., 42., 50., 60., 72.].into_iter().enumerate() {
        let it = electric(format!("electric-wall-{w}"), format!("Wall-Hung {w}\""), "Shallow surface-mounted electric unit", 260. + w * 7., at(0., 3., 8.))
            .paint(&[("media", "acrylic-clear")])
            .wall(26.);
        c.add(it, |m| {
            let a = w * 0.5;
            m.block("unit", [-a, a], [0., 0.8], [0., 18.]);
            for z in [[0., 3.4], [14.6, 18.]] {
                m.block("unit", [-a, a], [0.8, 5.], z);
            }
            for x in [[-a, -a + 3.], [a - 3., a]] {
                m.block("unit", x, [0.8, 5.], [3.4, 14.6]);
            }
            beads(m, [-a + 3.4, a - 3.4], [1.2, 4.3], 3.4, 0.9, i + 120);
            flames(m, at(0., 2.4, 3.8), w - 8., 2., 9.);
            m.block("firescreen", [-a + 0.2, a - 0.2], [5., 5.3], [0.2, 17.8]);
        });
    }
    for (i, w) in [40., 50., 60., 74., 88., 100.].into_iter().enumerate() {
        let it = electric(format!("electric-recessed-{w}"), format!("Recessed {w}\""), "Built-in electric unit with flush glass", 420. + w * 11., at(0., 3., 9.))
            .paint(&[("media", "glass-frosted")])
            .wall(24.);
        c.add(it, |m| {
            let (a, h) = (w * 0.5, 16.);
            let q = |k: f64| rect(-a + k, a - k, k, h - k);
            m.border("unit", &q(0.), &q(1.5), 0., 7.);
            m.block("unit", [-a + 1.5, a - 1.5], [0., 0.5], [1.5, h - 1.5]);
            m.border("light", &q(1.5), &q(1.8), 5.4, 5.8);
            beads(m, [-a + 2., a - 2.], [1., 5.], 1.5, 1.1, i + 130);
            driftwood(m, at(0., 2.8, 2.), w - 12., 2.6, i + 11);
            flames(m, at(0., 2.4, 2.4), w - 8., 2., 10.);
            m.block("firescreen", [-a + 1., a - 1.], [6.6, 6.9], [1., h - 1.]);
        });
    }
    for (i, w) in [23., 28., 33., 39.].into_iter().enumerate() {
        let it = electric(format!("electric-insert-{w}"), format!("Log Insert {w}\""), "Plug-in firebox with molded log set", 210. + w * 9., at(0., 2., 9.));
        c.add(it, |m| {
            let o = Opening { w, h: w * 0.72, d: 9., ow: w - 3., oh: w * 0.72 - 7., sill: 4.5, arch: 0 };
            o.draw(m, "unit", 8.);
            embers(m, at(0., -4., 4.9), w - 6., 6.);
            logs(m, at(0., -4., 5.4), w - 7., 5.6, i + 5);
            flames(m, at(0., -4.6, 6.), w - 9., 3., w * 0.33);
            for k in 0..4 {
                m.block("trim", [-w * 0.5 + 2., w * 0.5 - 2.], [0., 0.35], [0.8 + k as f64 * 0.8, 1.2 + k as f64 * 0.8]);
            }
            m.block("firescreen", [-w * 0.5 + 1.6, w * 0.5 - 1.6], [-0.4, -0.1], [4.6, w * 0.72 - 2.6]);
        });
    }
    for (w, title) in [(20., "Compact"), (25., "Wide")] {
        let it = electric(format!("electric-stove-{w}"), format!("{title} Freestanding Stove {w}\""), "Portable stove-style electric heater", 240., at(0., 6., 10.))
            .island();
        c.add(it, |m| {
            m.place(at(0., 0., 4.), 0., |m| {
                let o = Opening { w, h: 19., d: 11., ow: w - 5., oh: 11., sill: 3., arch: 1 };
                o.draw(m, "stove", 9.);
                unit_front(m, &o, 2);
                logs(m, at(0., -4.5, 3.4), w - 8., 6., w as usize);
                flames(m, at(0., -5., 4.), w - 10., 3., 8.);
                m.soft("stove", [-w * 0.5 - 1., w * 0.5 + 1.], [-11.6, 1.6], [19., 20.4], 1.);
            });
            for x in [-w * 0.5 + 1.5, w * 0.5 - 1.5] {
                for y in [-9.6, -1.2] {
                    m.pipe("stove", &[at(x * 1.06, y, 0.), at(x, y, 4.2)], |i| 0.7 + i as f64 * 0.5, 8, false);
                }
            }
        });
    }

    // Factory-built units, to combine with a mantel or a finished wall
    for (i, (style, w)) in [
        ("Clean Face", 32.),
        ("Clean Face", 36.),
        ("Clean Face", 42.),
        ("Clean Face", 48.),
        ("Louvered", 36.),
        ("Louvered", 42.),
        ("Arched Door", 36.),
        ("Arched Door", 42.),
        ("Double Door", 38.),
    ]
    .into_iter()
    .enumerate()
    {
        let it = gas(
            format!("unit-{}-{w}", style.to_lowercase().replace(' ', "-")),
            format!("{style} Gas Unit {w}\""),
            BUILT_IN,
            "firebox-unit",
            "Factory-built direct-vent firebox with log set",
            1500. + w * 30.,
            at(0., 3., 14.),
        );
        c.add(it, |m| {
            let louver = style == "Louvered";
            let sill = if louver { 7.5 } else { 3.5 };
            let oh = w * 0.6;
            let o = Opening {
                w,
                h: sill + oh + if louver { 7.5 } else { 4. },
                d: 18.,
                ow: w - 7.,
                oh,
                sill,
                arch: usize::from(style == "Arched Door"),
            };
            o.draw(m, "unit", 15.);
            o.fire(m, 15., i);
            unit_front(m, &o, if louver { 1 } else { if i > 5 { 2 } else { 0 } });
        });
    }
    for (i, (style, w)) in [("Gas", 30.), ("Gas", 34.), ("Gas", 40.), ("Wood", 30.), ("Wood", 36.), ("Pellet", 32.)].into_iter().enumerate() {
        let mut it = gas(
            format!("insert-{}-{w}", style.to_lowercase()),
            format!("{style} Insert with Panel {w}\""),
            BUILT_IN,
            "firebox-unit",
            "Retrofit insert with flashing panel for an existing opening",
            1700. + w * 25.,
            at(0., 3., 12.),
        );
        it.gas = style == "Gas";
        c.add(it, |m| {
            let h = w * 0.72;
            let q = |k: f64| rect(-w * 0.5 - 5. + k, w * 0.5 + 5. - k, 0., h + 4. - k);
            m.border("trim", &q(0.), &[[-w * 0.5 + 2., 1.], [w * 0.5 - 2., 1.], [w * 0.5 - 2., h - 1.], [-w * 0.5 + 2., h - 1.]], -0.4, 0.2);
            let o = Opening { w: w - 3., h, d: 16., ow: w - 9., oh: h - 9., sill: 5., arch: usize::from(style == "Wood") };
            m.place(at(0., 2., 0.), 0., |m| {
                o.draw(m, "unit", 13.);
                if style == "Pellet" {
                    m.soft("grate", [-4., 4.], [-9., -3.], [5.4, 7.6], 0.6);
                    embers(m, at(0., -6., 7.6), 6.5, 4.6);
                    flames(m, at(0., -6., 7.8), 7., 3., h * 0.4);
                } else {
                    o.fire(m, 13., i + 60);
                }
                unit_front(m, &o, if style == "Gas" { 0 } else { 2 });
            });
            if style == "Pellet" {
                for z in 0..5 {
                    m.block("trim", [-w * 0.3, w * 0.3], [1.9, 2.4], [h - 2.8 + z as f64 * 0.5, h - 2.6 + z as f64 * 0.5]);
                }
            }
        });
    }

    // Site-built masonry
    let mason = |key: String, title: String, note: &str, cost: f64, glow: P3| {
        item(key, format!("Fireplace, {title}"), BUILT_IN)
            .family("masonry-fireplace")
            .note(note)
            .words("fireplace,masonry,brick,stone,wood burning,hearth,chimney")
            .cost(cost)
            .fire(650., glow)
    };
    for (i, (key, title, ow, arch, rumford)) in [
        ("brick", "Brick Straight Lintel 36\"", 36., 0, false),
        ("brick", "Brick Straight Lintel 42\"", 42., 0, false),
        ("brick", "Brick Straight Lintel 48\"", 48., 0, false),
        ("arched", "Brick Arch 36\"", 36., 1, false),
        ("arched", "Brick Arch 42\"", 42., 1, false),
        ("rumford", "Rumford 36\"", 36., 0, true),
        ("rumford", "Rumford 42\"", 42., 0, true),
        ("rumford", "Rumford 48\"", 48., 0, true),
        ("tudor", "Stone Tudor Arch 42\"", 42., 2, false),
        ("tudor", "Stone Tudor Arch 48\"", 48., 2, false),
    ]
    .into_iter()
    .enumerate()
    {
        let it = mason(format!("masonry-{key}-{ow}"), title.into(), "Full-height masonry breast with firebrick lining", 6500. + ow * 60., at(0., 5., 14.))
            .paint(&[(
                "masonry",
                ["brick-red", "brick-white", "brick-tumbled", "brick-brown", "brick-painted-white", "stone-limestone", "stone-ledgestone", "stone-fieldstone", "stone-sandstone", "stone-limestone"][i],
            )])
            .prop(r#""chimney":"auto""#)
            .prop(r#""chimneyWidth":30"#)
            .prop(r#""chimneyDepth":20"#)
            .prop(r#""mantel":true"#)
            .paint(&[("mantel", ["wood-walnut", "wood-oak", "wood-pine"][i % 3])])
            .chimney("masonry");
        c.add(it, |m| {
            let oh = if rumford { ow } else { (ow * 0.72).round() };
            let o = Opening { w: ow + 26., h: 96., d: 22., ow, oh, sill: 1.5, arch };
            let deep = if rumford { 13. } else { 18. };
            o.draw(m, "masonry", deep);
            o.fire(m, deep, i + 200);
            m.soft("hearth", [-o.w * 0.5, o.w * 0.5], [-0.2, 18.], [0., 1.5], 0.3);
            let e = o.edge(0.);
            let out = o.edge(if arch > 0 { 8. } else { 0. });
            if arch > 0 {
                // Voussoirs follow the arch and stand proud of the wall.
                for k in 1..e.len() - 2 {
                    let q = [e[k], e[k + 1], out[k + 1], out[k]];
                    let c = [0, 1].map(|a| q.iter().map(|p| p[a]).sum::<f64>() / 4.);
                    m.face("masonry", &q.map(|p| [lerp(c[0], p[0], 0.94), lerp(c[1], p[1], 0.97)]), -0.1, 0.8);
                }
            } else {
                m.block("unit", [-ow * 0.5 - 4., ow * 0.5 + 4.], [-3., 0.2], [1.5 + oh, 1.8 + oh]);
                let n = (ow / 2.7).round() as usize;
                for k in 0..n {
                    let x = lerp(-ow * 0.5, ow * 0.5, k as f64 / n as f64);
                    m.block("masonry", [x + 0.15, x + ow / n as f64 - 0.15], [-0.1, 0.5], [1.8 + oh, 9.8 + oh]);
                }
            }
            let z = 1.5 + oh + 14.;
            m.soft("mantel", [-ow * 0.5 - 9., ow * 0.5 + 9.], [-0.2, 8.], [z, z + 5.], 0.5);
            for x in [-ow * 0.38, ow * 0.38] {
                m.run("masonry", &[[0., z], [6., z], [6., z - 2.], [3., z - 4.], [2., z - 7.], [0., z - 8.]], x - 2., x + 2.);
            }
        });
    }
    for (i, (key, title)) in [
        ("raised-wood", "Raised Hearth with Wood Niche"),
        ("tapered-hood", "Tapered Plaster Breast"),
        ("double-sided", "Double-Sided Masonry"),
        ("inglenook", "Inglenook with Benches"),
        ("corner", "Angled Corner Masonry"),
        ("kiva", "Corner Kiva"),
        ("kiva-bench", "Corner Kiva with Banco"),
        ("offset", "Offset Modern Masonry"),
    ]
    .into_iter()
    .enumerate()
    {
        let it = mason(format!("masonry-{key}"), title.into(), "Site-built fireplace with shaped breast", 7800. + i as f64 * 350., at(0., 4., 20.))
            .paint(&[("masonry", ["brick-buff", "stucco-white", "stone-ledgestone", "brick-tumbled", "stone-river-rock", "stucco-tan", "stucco-white", "concrete"][i])]);
        let it = if key == "double-sided" { it.island() } else { it };
        c.add(it, |m| match key {
            "raised-wood" => {
                let o = Opening { w: 64., h: 96., d: 24., ow: 36., oh: 27., sill: 16., arch: 0 };
                o.draw(m, "masonry", 18.);
                o.fire(m, 18., 300);
                for x in [[32., 34.], [54., 56.]] {
                    m.block("masonry", x, [-24., 0.], [0., 60.]);
                }
                m.block("masonry", [34., 54.], [-24., -22.], [0., 60.]);
                m.block("masonry", [32., 56.], [-24., 0.], [60., 62.]);
                m.soft("hearth", [-32., 56.], [-0.5, 18.], [13., 16.], 0.4);
                m.block("masonry", [-30., 54.], [0., 16.], [0., 13.]);
                for r in 0..6 {
                    for k in 0..5 - r % 2 {
                        let x = 36.2 + k as f64 * 3.9 + (r % 2) as f64 * 1.95;
                        m.place(at(x, 0., 17.9 + r as f64 * 3.4), 0., |m| firewood(m, 18., 1.85, r * 5 + k));
                    }
                }
            }
            "tapered-hood" => {
                let o = Opening { w: 58., h: 46., d: 24., ow: 36., oh: 28., sill: 12., arch: 1 };
                o.draw(m, "masonry", 18.);
                o.fire(m, 18., 301);
                m.soft("mantel", [-31., 31.], [-24., 4.], [46., 50.], 0.6);
                let r = |a: f64, y: f64, z: f64| lift(&rect(-a, a, -24., y), z);
                m.loft("masonry", &[r(28., 0., 50.), r(22., -4., 64.), r(17., -8., 80.), r(15., -9., 96.)], false);
                m.soft("hearth", [-32., 32.], [-0.4, 16.], [0., 12.], 0.6);
            }
            "double-sided" => {
                for (turn, seed) in [(0., 302), (PI, 303)] {
                    m.place(at(0., 0., 0.), turn, |m| {
                        let o = Opening { w: 70., h: 96., d: 15., ow: 42., oh: 30., sill: 12., arch: 0 };
                        m.place(at(0., 15., 0.), 0., |m| {
                            o.draw(m, "masonry", 13.);
                            o.fire(m, 13., seed);
                            m.soft("hearth", [-35., 35.], [-0.4, 15.], [9., 12.], 0.4);
                            m.block("masonry", [-32., 32.], [0., 12.], [0., 9.]);
                            m.soft("mantel", [-35., 35.], [-0.4, 8.], [58., 63.], 0.5);
                        });
                    });
                }
            }
            "inglenook" => {
                let o = Opening { w: 60., h: 96., d: 20., ow: 38., oh: 28., sill: 6., arch: 2 };
                o.draw(m, "masonry", 16.);
                o.fire(m, 16., 304);
                m.block("hearth", [-30., 30.], [0., 22.], [0., 6.]);
                for s in [-1., 1.] {
                    let x = |a: f64, b: f64| [(s * a).min(s * b), (s * a).max(s * b)];
                    m.block("masonry", x(30., 54.), [-20., -12.], [0., 96.]);
                    m.block("mantel", x(50., 54.), [-12., 34.], [0., 60.]);
                    m.block("mantel", x(33., 50.), [-12., 32.], [0., 16.]);
                    m.soft("mantel", x(32., 50.), [-12., 33.], [16., 17.6], 0.4);
                    m.soft("fabric", x(33., 49.), [-11., 32.], [17.6, 20.6], 1.4);
                }
                m.block("mantel", [-54., 54.], [28., 34.], [82., 90.]);
                for x in [[-54., -50.], [50., 54.]] {
                    m.block("mantel", x, [28., 34.], [60., 82.]);
                }
            }
            "corner" | "kiva" | "kiva-bench" => {
                // The corner of the room is at the origin, 45 degrees behind.
                let face = 32.;
                let kiva = key != "corner";
                let o = Opening { w: 48., h: if kiva { 40. } else { 96. }, d: 16., ow: if kiva { 24. } else { 34. }, oh: if kiva { 25. } else { 27. }, sill: 12., arch: usize::from(kiva) };
                m.place(at(face, face, 0.), -FRAC_PI_4, |m| {
                    o.draw(m, "masonry", 14.);
                    o.fire(m, 14., 305 + i);
                });
                let e = [face - 24. * FRAC_PI_4.cos(), face + 24. * FRAC_PI_4.cos()];
                let body = |k: f64| {
                    let q = [0.2, 0.2];
                    [[0., 0.], [e[1], 0.], [e[1], e[0]], [e[0], e[1]], [0., e[1]]]
                        .map(|p: P2| [lerp(q[0], p[0], k), lerp(q[1], p[1], k)])
                };
                // Fill between the angled front and the two walls.
                let back = 16. * FRAC_PI_4.cos() * 2.;
                let fill = [[0., 0.], [e[1], 0.], [e[1], e[0]], [e[1] - back * 0.5, e[0] - back * 0.5], [e[0] - back * 0.5, e[1] - back * 0.5], [e[0], e[1]], [0., e[1]]];
                m.prism("masonry", &fill, 0., o.h);
                if kiva {
                    m.loft("masonry", &[lift(&body(1.), 40.), lift(&body(0.86), 50.), lift(&body(0.6), 70.), lift(&body(0.48), 96.)], false);
                }
                let h = [[e[1], 0.], [e[1] + 14., 0.], [e[1] + 14., e[0] + 8.], [e[0] + 8., e[1] + 14.], [0., e[1] + 14.], [0., e[1]], [e[0], e[1]], [e[1], e[0]]];
                m.prism("hearth", &h, 0., 12.);
                if key == "kiva-bench" {
                    m.soft("masonry", [e[1] + 13.8, e[1] + 62.], [0., 18.], [0., 16.], 1.5);
                    m.soft("fabric", [e[1] + 16., e[1] + 60.], [1., 17.], [16., 18.6], 1.4);
                }
            }
            _ => {
                let o = Opening { w: 52., h: 60., d: 22., ow: 40., oh: 24., sill: 18., arch: 0 };
                o.draw(m, "masonry", 17.);
                o.fire(m, 17., 309);
                m.block("masonry", [-26., 8.], [-22., 0.], [60., 96.]);
                m.soft("hearth", [-26., 78.], [-22., 6.], [14., 18.], 0.3);
                m.block("masonry", [66., 74.], [-20., 2.], [0., 14.]);
                m.soft("mantel", [8., 78.], [-22., -6.], [58., 61.], 0.4);
            }
        });
    }

    // Vent-free ethanol fires
    for (i, (key, title)) in [
        ("tabletop", "Tabletop Glass Cylinder"),
        ("glass-box", "Freestanding Glass Screen"),
        ("wall-niche", "Wall Niche 36\""),
        ("bowl", "Stone Bowl"),
        ("bench", "Concrete Bench 48\""),
        ("frame", "Framed Floor Unit"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut it = item(format!("ethanol-{key}"), format!("Ethanol Fire, {title}"), LINEAR)
            .family("ethanol-fireplace")
            .note("Vent-free bioethanol burner")
            .words("fireplace,ethanol,ventless,modern,portable,burner")
            .cost(220. + i as f64 * 130.)
            .fire(250., at(0., 3., 8.));
        if key == "wall-niche" {
            it = it.wall(24.).paint(&[("firebox", "metal-black")]);
        } else {
            it = it.island();
        }
        c.add(it, |m| {
            let burner = |m: &mut Mesh, w: f64, z: f64| {
                m.block("trim", [-w * 0.5, w * 0.5], [-2., 2.], [z, z + 1.6]);
                m.block("firebox", [-w * 0.5 + 0.8, w * 0.5 - 0.8], [-0.7, 0.7], [z + 1.4, z + 1.7]);
                flames(m, at(0., 0., z + 1.6), w - 1.6, 1.5, 7.);
            };
            match key {
                "tabletop" => {
                    m.soft("concrete", [-4.5, 4.5], [-4.5, 4.5], [0., 3.], 0.8);
                    m.lathe("trim", [0., 0.], &[[2., 3.], [2., 3.8], [1.4, 3.8], [1.4, 3.2]], 18);
                    m.lathe("glass", [0., 0.], &[[3.8, 3.], [3.8, 12.], [3.6, 12.], [3.6, 3.2]], 24);
                    flames(m, at(0., 0., 3.6), 3., 2., 6.);
                }
                "glass-box" => {
                    m.soft("concrete", [-18., 18.], [-7., 7.], [0., 3.], 0.5);
                    burner(m, 24., 3.);
                    for y in [-6., 6.] {
                        m.block("glass", [-17., 17.], [y - 0.16, y + 0.16], [3., 20.]);
                    }
                }
                "wall-niche" => {
                    let q = |k: f64| rect(-18. + k, 18. - k, k, 22. - k);
                    m.border("trim", &q(0.), &q(1.), -5., 5.);
                    m.block("firebox", [-17., 17.], [-5., -4.6], [1., 21.]);
                    burner(m, 24., 1.);
                    m.block("glass", [-15., 15.], [3.8, 4.1], [1., 9.]);
                }
                "bowl" => {
                    m.lathe("concrete", [0., 0.], &[[5., 0.], [9., 3.], [11., 8.], [10.4, 8.4], [9.2, 7.], [4., 4.6]], 28);
                    beads(m, [-5., 5.], [-5., 5.], 4.6, 1.4, 400);
                    flames(m, at(0., 0., 5.6), 6., 5., 8.);
                }
                "bench" => {
                    m.soft("concrete", [-24., 24.], [-8., 8.], [2., 14.], 0.6);
                    m.block("trim", [-21., 21.], [-6., 6.], [0., 2.]);
                    burner(m, 32., 13.);
                    m.block("glass", [-18., 18.], [5., 5.3], [14., 22.]);
                }
                _ => {
                    for x in [-15., 15.] {
                        for y in [-6., 6.] {
                            m.block("trim", [x - 0.6, x + 0.6], [y - 0.6, y + 0.6], [0., 26.]);
                        }
                        m.block("trim", [x - 0.6, x + 0.6], [-5.4, 5.4], [24.8, 26.]);
                    }
                    for y in [-6., 6.] {
                        m.block("trim", [-14.4, 14.4], [y - 0.6, y + 0.6], [24.8, 26.]);
                    }
                    m.block("trim", [-14.4, 14.4], [-5.4, 5.4], [5., 6.2]);
                    burner(m, 20., 6.2);
                }
            }
        });
    }
}

/// One split or round log lying along y.
fn firewood(m: &mut Mesh, l: f64, r: f64, seed: usize) {
    let v = vary(seed + 700);
    let l0 = l * (0.94 + 0.05 * v);
    let q = [at(0., -l0, 0.), at(0., -0.6, 0.)];
    m.pipe("bark", &q, |_| r * (0.86 + 0.13 * v), 8, false);
    m.pipe("firewood", &[at(0., -l0 - 0.05, 0.), at(0., -0.55, 0.)], |_| r * 0.74, 8, false);
}

// Mantels

const STYLES: [&str; 11] = [
    "Shaker",
    "Craftsman",
    "Colonial",
    "Victorian Arch",
    "French Curve",
    "Farmhouse Shiplap",
    "Cast Stone",
    "Modern Frame",
    "Federal Column",
    "Tudor Arch",
    "Rustic Timber",
];
const MANTEL_FINISH: [&str; 11] = [
    "trim-white",
    "wood-oak",
    "paint-alabaster",
    "stone-marble-white",
    "stone-limestone",
    "trim-white",
    "stone-travertine",
    "stone-granite-black",
    "trim-cream",
    "stone-sandstone",
    "wood-driftwood",
];

/// Mantel against a wall at y = 0, around an opening on the floor.
fn mantel(m: &mut Mesh, style: usize, ow: f64, oh: f64) {
    let s = "mantel";
    // Inner edge of the legs, leaving a facing around the opening.
    let e = ow * 0.5 + 6.;
    let t = oh + 7.;
    let leg = |m: &mut Mesh, lw: f64, y: f64, z: P2, draw: &dyn Fn(&mut Mesh, f64)| {
        for k in [-1., 1.] {
            let x = k * (e + lw * 0.5);
            m.block(s, [x - lw * 0.5, x + lw * 0.5], [0., y], z);
            draw(m, x);
        }
    };
    let shelf = |m: &mut Mesh, half: f64, z: f64, steps: &[(f64, f64)]| {
        // Each step is a thickness and a projection, from the bottom up.
        let mut z = z;
        for (h, y) in steps {
            m.soft(s, [-half - y * 0.45, half + y * 0.45], [0., *y], [z, z + h], 0.25);
            z += h - 0.02;
        }
    };
    match style {
        0 => {
            leg(m, 7., 2., [0., t], &|m, x| {
                m.block(s, [x - 3.8, x + 3.8], [0., 2.6], [0., 6.]);
                let q = |k: f64| rect(x - 2.6 + k, x + 2.6 - k, 8. + k, t - 1.5 - k);
                m.border(s, &q(0.), &q(0.5), 1.9, 2.3);
            });
            m.block(s, [-e - 7., e + 7.], [0., 2.], [t, t + 10.]);
            let q = |k: f64| rect(-e + k, e - k, t + 2. + k, t + 8. - k);
            m.border(s, &q(0.), &q(0.5), 1.9, 2.3);
            shelf(m, e + 7., t + 9.98, &[(1., 4.), (1.6, 7.5)]);
        }
        1 => {
            for k in [-1., 1.] {
                let q = [[k * e, 0.], [k * (e + 9.), 0.], [k * (e + 7.5), t], [k * e, t]];
                m.face(s, &q, 0., 2.4);
                m.run(s, &[[2.3, t + 9.], [7., t + 9.], [7., t + 7.], [4., t + 4.], [2.3, t]], k * (e + 3.6) - 1.6, k * (e + 3.6) + 1.6);
            }
            m.block(s, [-e - 7.5, e + 7.5], [0., 2.4], [t, t + 9.]);
            shelf(m, e + 8., t + 8.98, &[(2.6, 9.)]);
            for i in -3..=3 {
                let x = i as f64 * e / 3.8;
                m.block("accent", [x - 1.4, x + 1.4], [2.3, 2.7], [t + 3., t + 5.8]);
            }
        }
        2 => {
            leg(m, 7.5, 2., [0., t], &|m, x| {
                m.block(s, [x - 4.2, x + 4.2], [0., 3.], [0., 7.]);
                for i in -2..=2 {
                    m.rod(s, at(x + i as f64 * 1.25, 2., 8.), at(x + i as f64 * 1.25, 2., t - 2.), 0.45);
                }
                m.block(s, [x - 4.2, x + 4.2], [0., 2.8], [t - 1., t + 0.4]);
            });
            m.block(s, [-e - 7.5, e + 7.5], [0., 2.], [t, t + 9.]);
            let n = ((e * 2. + 14.) / 2.2) as usize;
            for i in 0..n {
                let x = lerp(-e - 7., e + 6., i as f64 / (n - 1) as f64);
                m.block(s, [x, x + 1.1], [1.9, 3.2], [t + 7.4, t + 9.]);
            }
            crown(m, e + 7.5, t + 9., 2., 6.);
            shelf(m, e + 7.5, t + 13., &[(1.4, 8.)]);
        }
        3 | 9 => {
            // Slab with an arched opening instead of separate legs.
            let o = Opening { w: 2. * e + 14., h: t + 6., d: 0., ow: 2. * e - 8., oh: t - 2., sill: 0., arch: if style == 3 { 1 } else { 2 } };
            let a = o.w * 0.5;
            let mut q = vec![[-a, 0.]];
            q.extend(o.edge(0.));
            q.extend([[a, 0.], [a, o.h], [-a, o.h]]);
            m.face(s, &q, 0., 2.4);
            let (p, r) = (o.edge(0.), o.edge(1.6));
            let trim: Vec<P2> = p.iter().copied().chain(r.iter().rev().copied()).collect();
            m.face(s, &trim, 2.3, 3.3);
            if style == 3 {
                m.face(s, &[[-2., t - 4.6], [2., t - 4.6], [3., t + 5.], [-3., t + 5.]], 2.3, 4.6);
                for k in [-1., 1.] {
                    let x = k * (a - 3.5);
                    m.lathe(s, [x, 3.6], &[[2.2, 0.], [2.2, 4.], [1.5, 5.], [1.7, t * 0.5], [1.4, t], [2.2, t + 1.5], [2.4, t + 6.]], 16);
                }
                let half = a + 0.6;
                m.loft(s, &[lift(&shelf_curve(half, 7.), t + 6.), lift(&shelf_curve(half + 1., 8.), t + 6.6), lift(&shelf_curve(half + 1., 8.), t + 7.8)], false);
            } else {
                for k in [-1., 1.] {
                    let q = |i: f64| rect(k * (a - 3.) - 2. + i, k * (a - 3.) + 2. - i, 6. + i, t - 5. - i);
                    m.border(s, &q(0.), &q(0.6), 2.3, 2.9);
                }
                shelf(m, a, t + 5.98, &[(1.2, 4.), (1., 5.5), (2., 8.)]);
            }
        }
        4 => {
            let a = e + 8.;
            let mut q = vec![[-a, 0.], [-e, 0.], [-e + 1., 4.], [-e, t * 0.6]];
            q.extend((0..=16).map(|i| {
                let x = lerp(-1., 1., i as f64 / 16.);
                [x * (e - 1.), t - 5. + 3.6 * (x * PI * 1.5).cos().abs() * (1. - x * x * 0.6)]
            }));
            q.extend([[e, t * 0.6], [e - 1., 4.], [e, 0.], [a, 0.], [a - 1.2, 9.], [a, t], [a, t + 6.], [-a, t + 6.], [-a, t], [-a + 1.2, 9.]]);
            m.face(s, &q, 0., 3.);
            for k in [-1., 1.] {
                let x = k * (a - 3.4);
                let path = [at(x, 5., 0.), at(x, 4., 5.), at(x, 3.4, t * 0.5), at(x, 5.4, t * 0.85), at(x, 3., t + 5.)];
                m.pipe(s, &bend(&path, 6.), |i| 1.4 + 0.9 * (i as f64 / 17.), 10, false);
            }
            let petals = 9;
            for i in 0..petals {
                let v = PI * i as f64 / (petals - 1) as f64;
                m.pipe(s, &[at(0., 3., t - 0.4), at(3.4 * v.cos(), 4., t + 3. * v.sin())], |j| 0.8 - 0.35 * j as f64, 7, false);
            }
            let curve = |k: f64, z: f64| {
                let mut q = vec![[-a - k, 0.]];
                q.push([a + k, 0.]);
                q.extend((0..=16).map(|i| {
                    let x = lerp(1., -1., i as f64 / 16.);
                    [x * (a + k), 6.5 + k + 1.6 * (x * TAU).cos()]
                }));
                lift(&q, z)
            };
            m.loft(s, &[curve(0., t + 6.), curve(1., t + 6.7), curve(1., t + 8.)], false);
        }
        5 => {
            let a = e + 10.;
            for i in 0..((t + 24.) / 7.) as usize {
                let (z0, z1) = (i as f64 * 7. + 0.1, i as f64 * 7. + 6.95);
                if z0 < t {
                    for x in [[-a, -e], [e, a]] {
                        m.block(s, x, [0., 1.], [z0, z1.min(t)]);
                    }
                }
                if z1 > t {
                    m.block(s, [-a, a], [0., 1.], [z0.max(t), z1]);
                }
            }
            for x in [-a, a] {
                m.block(s, [x - 1.6, x + 1.6], [0., 1.8], [0., t + 20.]);
            }
            m.soft("wood", [-a, a], [0.8, 9.], [t + 6., t + 12.], 0.5);
        }
        6 => {
            leg(m, 9., 4., [5., t], &|m, x| {
                m.soft(s, [x - 5.4, x + 5.4], [0., 5.4], [0., 5.2], 0.6);
                m.soft(s, [x - 3., x + 3.], [3.8, 4.6], [8., t - 3.], 0.5);
            });
            m.block(s, [-e - 9., e + 9.], [0., 4.], [t, t + 8.]);
            m.soft(s, [-9., 9.], [3.8, 5.], [t + 1.4, t + 6.6], 0.5);
            shelf(m, e + 9., t + 8., &[(1.6, 5.4), (1.6, 7.), (2.6, 9.)]);
        }
        7 => {
            let a = e + 3.;
            let q = |k: f64, z: f64| vec![[-a + k, 0.], [-a + k, z], [a - k, z], [a - k, 0.]];
            let (p, r) = (q(0., t + 3.), q(3., t));
            let frame: Vec<P2> = p.iter().copied().chain(r.iter().rev().copied()).collect();
            m.face(s, &frame, 0., 6.);
        }
        8 => {
            leg(m, 8., 1.6, [0., t + 8.], &|m, x| {
                m.block(s, [x - 3.4, x + 3.4], [1.5, 8.2], [0., 4.]);
                let q = [[2.6, 4.], [2.9, 4.8], [2.2, 5.8], [2.3, t * 0.4], [1.8, t - 3.], [2.4, t - 2.2], [2.9, t - 1.]];
                m.lathe(s, [x, 4.8], &q, 18);
                m.block(s, [x - 3.4, x + 3.4], [1.5, 8.2], [t - 1., t + 8.]);
            });
            m.block(s, [-e, e], [0., 4.], [t, t + 8.]);
            m.loft(s, &[(8., 4.), (7., 5.)].map(|(r, y)| {
                oval(&rays(r, 2.6 * r / 8., 4), [0., t + 4.], r, 2.6 * r / 8., 2.).iter().map(|p| at(p[0], y, p[1])).collect()
            }), false);
            crown(m, e + 8., t + 8., 6., 3.4);
            shelf(m, e + 8.4, t + 11.4, &[(1.4, 11.)]);
        }
        _ => {
            for k in [-1., 1.] {
                let x = k * (e + 4.);
                m.soft(s, [x - 4., x + 4.], [0., 7.], [0., t], 0.7);
                let b = [at(k * (e + 1.), 3.5, t - 11.), at(k * (e - 9.), 3.5, t + 1.)];
                m.tube(s, &b, 1.8, 6);
                for z in [t - 3., t - 6.] {
                    m.disc("accent", at(x, 6.9, z), at(x, 7.3, z), 0.7);
                }
            }
            m.soft(s, [-e - 13., e + 13.], [0., 9.], [t, t + 8.], 0.8);
        }
    }
}
/// Shelf outline with rounded front corners and a bowed center.
fn shelf_curve(a: f64, d: f64) -> Vec<P2> {
    let mut q = vec![[-a, 0.], [a, 0.]];
    q.extend((0..=16).map(|i| {
        let x = lerp(1., -1., i as f64 / 16.);
        [x * a, d * (0.62 + 0.38 * (1. - x * x * x * x)) + 1.2 * (1. - x * x)]
    }));
    q
}
fn crown(m: &mut Mesh, half: f64, z: f64, y: f64, reach: f64) {
    let h = 4.;
    let ring = |k: f64, dz: f64| lift(&rect(-half - k, half + k, 0., y + k), z + dz);
    let mut rings = vec![ring(0., 0.), ring(0.5, 0.), ring(0.5, 0.5)];
    rings.extend((1..=5).map(|i| {
        let t = FRAC_PI_2 * i as f64 / 5.;
        ring(0.5 + (reach * 0.8) * (1. - t.cos()), 0.5 + (h - 1.) * t.sin())
    }));
    rings.push(ring(reach * 0.85 + 0.5, h));
    m.loft("mantel", &rings, false);
}
/// Stone facing between the mantel legs and the firebox.
fn facing(m: &mut Mesh, ow: f64, oh: f64) {
    let e = ow * 0.5 + 6.4;
    let q = [[-e, 0.], [-ow * 0.5, 0.], [-ow * 0.5, oh], [ow * 0.5, oh], [ow * 0.5, 0.], [e, 0.], [e, oh + 7.4], [-e, oh + 7.4]];
    m.face("surround", &q, 0., 1.);
}

fn mantels(c: &mut Catalog) {
    for (i, style) in STYLES.into_iter().enumerate() {
        let key = style.to_lowercase().replace(' ', "-");
        for (ow, oh) in [(32., 28.), (36., 30.), (42., 32.)] {
            let it = item(format!("mantel-{key}-{ow}"), format!("Mantel Surround, {style} for {ow}\" Opening"), MANTELS)
                .family("mantel-surround")
                .note("Surround and shelf for a separate firebox")
                .words("mantel,surround,fireplace,shelf,trim,hearth")
                .paint(&[("mantel", MANTEL_FINISH[i])])
                .cost(620. + ow * 14.);
            c.add(it, |m| mantel(m, i, ow, oh));
        }
        for (ow, oh) in [(36., 26.), (42., 30.)] {
            let it = item(format!("mantel-gas-{key}-{ow}"), format!("Fireplace, {style} Mantel with Gas Firebox {ow}\""), MANTELS)
                .family("mantel-fireplace")
                .note("Complete mantel, stone facing, hearth and gas log firebox")
                .words("fireplace,mantel,gas,surround,hearth,complete,traditional")
                .paint(&[
                    ("mantel", MANTEL_FINISH[i]),
                    ("surround", ["stone-marble-white", "stone-slate", "stone-granite-black", "tile-travertine"][i % 4]),
                    ("hearth", ["stone-marble-white", "stone-slate", "stone-granite-black", "tile-travertine"][i % 4]),
                ])
                .cost(3400. + ow * 32.)
                .gas()
                .prop(r#""mantel":true"#)
                .fire(500., at(0., 5., 14.));
            c.add(it, |m| {
                m.soft("hearth", [-ow * 0.5 - 16., ow * 0.5 + 16.], [-0.5, 18.], [0., 1.], 0.3);
                m.place(at(0., 0., 1.), 0., |m| {
                    mantel(m, i, ow, oh);
                    facing(m, ow, oh);
                    let o = Opening { w: ow + 4., h: oh + 4., d: 18., ow, oh: oh - 1., sill: 1., arch: 0 };
                    o.draw(m, "unit", 15.);
                    o.fire(m, 15., 500 + i);
                    m.block("firescreen", [-ow * 0.5 + 0.2, ow * 0.5 - 0.2], [-1., -0.7], [1.4, oh - 0.2]);
                });
            });
        }
    }

    // Beams and shelves
    let beam = |key: String, title: String, z: f64, cost: f64| {
        item(key, title, MANTELS)
            .family("mantel-shelf")
            .note("Wall-mounted mantel shelf")
            .words("mantel,shelf,beam,fireplace,timber")
            .cost(cost)
            .wall(z)
    };
    for (i, w) in [48., 60., 72., 84.].into_iter().enumerate() {
        let it = beam(format!("beam-box-{w}"), format!("Mantel Beam, Square Box {w}\""), 52., 120. + w * 3.)
            .paint(&[("mantel", ["wood-oak", "wood-walnut", "wood-white-oak", "trim-black"][i])]);
        c.add(it, |m| m.soft("mantel", [-w * 0.5, w * 0.5], [0., 8.], [0., 6.], 0.3));
        let it = beam(format!("beam-hewn-{w}"), format!("Mantel Beam, Hand Hewn {w}\""), 52., 160. + w * 4.)
            .paint(&[("mantel", ["wood-pine", "wood-driftwood", "wood-cedar", "wood-walnut"][i])]);
        c.add(it, |m| {
            let n = 12;
            let rings: Vec<Vec<P3>> = (0..=n)
                .map(|k| {
                    let v = |j: usize| (vary(i * 400 + k * 9 + j) - 0.5) * 0.9;
                    let x = lerp(-w * 0.5, w * 0.5, k as f64 / n as f64);
                    vec![
                        at(x, 0., 0.5),
                        at(x, 7. + v(0), 0.4 + v(1) * 0.4),
                        at(x, 8.2 + v(2), 1.6 + v(3)),
                        at(x, 8.2 + v(4), 5.4 + v(5)),
                        at(x, 7. + v(6), 6.8 + v(7) * 0.4),
                        at(x, 0., 7.),
                    ]
                })
                .collect();
            m.loft("mantel", &rings, false);
        });
    }
    for (i, w) in [48., 60., 72.].into_iter().enumerate() {
        let it = beam(format!("shelf-corbel-{w}"), format!("Mantel Shelf, Corbelled {w}\""), 46., 190. + w * 4.)
            .paint(&[("mantel", ["trim-white", "wood-oak", "wood-cherry"][i])]);
        c.add(it, |m| {
            m.soft("mantel", [-w * 0.5, w * 0.5], [0., 9.], [10., 12.4], 0.3);
            m.block("mantel", [-w * 0.5 + 3., w * 0.5 - 3.], [0., 1.], [5.5, 10.]);
            for x in [-w * 0.36, w * 0.36] {
                let mut q = vec![[0., 0.], [1.4, 0.4]];
                q.extend((0..=6).map(|k| {
                    let (s, t) = (FRAC_PI_2 * k as f64 / 6.).sin_cos();
                    [7.6 - 5.6 * t, 2. + 6. * s]
                }));
                q.extend([[7.6, 10.], [0., 10.]]);
                m.run("mantel", &q, x - 1.8, x + 1.8);
            }
        });
        let it = beam(format!("shelf-crown-{w}"), format!("Mantel Shelf, Crown Molded {w}\""), 50., 170. + w * 4.);
        c.add(it, |m| {
            crown(m, w * 0.5 - 6., 0., 1., 6.);
            m.soft("mantel", [-w * 0.5, w * 0.5], [0., 7.6], [3.9, 5.2], 0.25);
        });
    }
    for w in [60., 80.] {
        let it = beam(format!("shelf-stone-{w}"), format!("Mantel Shelf, Floating Stone Slab {w}\""), 52., 300. + w * 7.)
            .paint(&[("mantel", "stone-granite-black")]);
        c.add(it, |m| {
            m.soft("mantel", [-w * 0.5, w * 0.5], [0., 10.], [0., 2.5], 0.2);
            m.block("trim", [-w * 0.45, w * 0.45], [0., 5.], [-0.4, 0.02]);
        });
    }
}

// Stoves

/// The runtime stovepipe leaves 6 inches from the back, plus up to 4 on
/// deep pieces, so the flue collar goes in the same place.
fn collar(m: &mut Mesh, d: f64, z: f64) -> f64 {
    let y = (d - 24.).clamp(0., 4.) + 6.;
    m.lathe("pipe", [0., y], &[[3.6, z - 1.], [3.6, z + 0.6], [3.1, z + 1.], [3.1, z + 3.]], 20);
    y
}

fn stoves(c: &mut Catalog) {
    let stove = |key: String, title: String, note: &str, cost: f64, z: f64| {
        item(key, title, STOVES)
            .family("stove-assembly")
            .note(note)
            .words("stove,wood stove,fireplace,heater,freestanding,cast iron")
            .cost(cost)
            .fire(420., at(0., 12., z))
    };
    let door = |m: &mut Mesh, w: f64, z: P2, y: f64, arch: bool| {
        let o = Opening { w: 0., h: 0., d: 0., ow: w - 3.6, oh: z[1] - z[0] - 3.6, sill: z[0] + 1.8, arch: usize::from(arch) };
        let border = |k: f64| {
            let mut q = o.edge(k);
            let n = q.len();
            q[0][1] = o.sill - k;
            q[n - 1][1] = o.sill - k;
            q
        };
        let ring = |q: Vec<P2>, y: f64| q.iter().map(|p| at(p[0], y, p[1])).collect::<Vec<_>>();
        m.loft("stove", &[ring(border(1.8), y), ring(border(1.7), y + 1.), ring(border(0.), y + 1.), ring(border(0.), y)], true);
        m.face("firescreen", &border(0.4), y + 0.2, y + 0.5);
        m.rod("accent", at(w * 0.5 - 0.6, y + 0.9, (z[0] + z[1]) * 0.5), at(w * 0.5 - 0.6, y + 2.6, (z[0] + z[1]) * 0.5), 0.3);
        m.rod("accent", at(w * 0.5 - 0.6, y + 2.4, (z[0] + z[1]) * 0.5 - 2.6), at(w * 0.5 - 0.6, y + 2.4, (z[0] + z[1]) * 0.5 + 1.), 0.42);
        for h in [z[0] + 2.4, z[1] - 3.4] {
            m.rod("stove", at(-w * 0.5, y + 0.6, h - 1.), at(-w * 0.5, y + 0.6, h + 1.), 0.5);
        }
    };
    // Firebox body with its fire. The back is at y = 0.
    let body = |m: &mut Mesh, slot: &'static str, w: f64, d: f64, z: P2, arch: bool, seed: usize| {
        m.place(at(0., d, z[0]), 0., |m| {
            let h = z[1] - z[0];
            let o = Opening { w, h, d, ow: w * 0.7, oh: h * 0.62, sill: h * 0.22, arch: usize::from(arch) };
            o.draw(m, slot, d - 1.5);
            let deep = d - 1.5;
            embers(m, at(0., -deep * 0.5, o.sill + 0.4), o.ow * 0.8, deep * 0.6);
            logs(m, at(0., -deep * 0.5, o.sill + 0.9), o.ow * 0.8, deep * 0.55, seed);
            flames(m, at(0., -deep * 0.5, o.sill + 1.6), o.ow * 0.6, deep * 0.5, o.oh * 0.75);
        });
        let h = z[1] - z[0];
        door(m, w * 0.7 + 3.4, [z[0] + h * 0.22 - 1.6, z[0] + h * 0.84 + 1.6], d, arch);
    };
    for (i, (key, title, w, d, h)) in [
        ("leg-small", "Wood Stove, Cast Leg Small", 21., 17., 27.),
        ("leg-medium", "Wood Stove, Cast Leg Medium", 25., 20., 30.),
        ("leg-large", "Wood Stove, Cast Leg Large", 30., 24., 33.),
        ("pedestal-medium", "Wood Stove, Steel Pedestal Medium", 23., 19., 32.),
        ("pedestal-large", "Wood Stove, Steel Pedestal Large", 28., 23., 34.),
        ("log-store-medium", "Wood Stove with Log Store Medium", 22., 18., 40.),
        ("log-store-large", "Wood Stove with Log Store Large", 27., 21., 43.),
        ("soapstone-medium", "Wood Stove, Soapstone Medium", 25., 20., 34.),
        ("soapstone-large", "Wood Stove, Soapstone Large", 30., 23., 38.),
        ("parlor", "Wood Stove, Enameled Parlor", 25., 20., 36.),
        ("cottage", "Wood Stove, Compact Cottage", 17., 14., 23.),
    ]
    .into_iter()
    .enumerate()
    {
        let finish = ["metal-iron", "metal-black", "metal-gunmetal"][i % 3];
        let it = stove(format!("stove-{key}"), title.into(), "Freestanding wood stove with flue collar", 1200. + w * 55., h * 0.6)
            .paint(&[("stove", if key == "parlor" { "paint-forest" } else { finish })])
            .prop(r#""pipe":"ceiling""#)
            .chimney("pipe");
        c.add(it, |m| {
            let k = w * 0.5;
            let legs = key.starts_with("leg") || matches!(key, "parlor" | "cottage") || key.starts_with("soapstone");
            let base = if legs { 7. } else if key.starts_with("log") { 15. } else { 9. };
            body(m, "stove", w, d, [base, h], key == "parlor" || key.starts_with("leg"), i + 20);
            m.soft("stove", [-k - 1., k + 1.], [-0.6, d + 1.6], [h, h + 1.2], 1.);
            if legs {
                for x in [-k + 2., k - 2.] {
                    for y in [2.4, d - 2.4] {
                        let s = [x.signum(), if y > d * 0.5 { 1. } else { -1. }];
                        let q = [at(x + s[0] * 1.2, y + s[1] * 1.2, 0.), at(x + s[0] * 0.4, y + s[1] * 0.4, 2.4), at(x, y, 7.6)];
                        m.pipe("stove", &q, |j| [0.9, 0.7, 1.5][j], 8, false);
                    }
                }
            } else if key.starts_with("pedestal") {
                let q = |a: f64, b: f64, z: f64| lift(&rounded(-a, a, d * 0.5 - b, d * 0.5 + b, 1., 3), z);
                m.loft("stove", &[q(k * 0.8, d * 0.44, 0.), q(k * 0.8, d * 0.44, 1.), q(k * 0.5, d * 0.3, 2.4), q(k * 0.5, d * 0.3, 8.), q(k * 0.8, d * 0.42, 9.1)], false);
            } else {
                m.block("stove", [-k, k], [0., 0.8], [0., base]);
                for x in [[-k, -k + 0.8], [k - 0.8, k]] {
                    m.block("stove", x, [0.8, d], [0., base]);
                }
                m.block("stove", [-k + 0.8, k - 0.8], [0.8, d], [0., 1.]);
                for (n, x) in spread(-k + 3., k - 3., 4.4).into_iter().enumerate() {
                    for r in 0..2 {
                        m.place(at(x, d, 3.2 + r as f64 * 4.), 0., |m| firewood(m, d - 2., 2., n + r * 9));
                    }
                }
            }
            if key.starts_with("soapstone") {
                for x in [[-k - 1.2, -k - 0.05], [k + 0.05, k + 1.2]] {
                    for (y0, y1) in [(1., d * 0.5 - 0.1), (d * 0.5 + 0.1, d - 1.)] {
                        for (z0, z1) in [(9., h * 0.55), (h * 0.55 + 0.2, h - 1.)] {
                            m.soft("stone", x, [y0, y1], [z0, z1], 0.3);
                        }
                    }
                }
                m.soft("stone", [-k - 1.6, k + 1.6], [-0.8, d + 2.2], [h + 1.2, h + 3.], 0.5);
            }
            if key == "parlor" {
                for z in [9., h - 3.] {
                    m.run("accent", &[[d + 0.1, z], [d + 0.7, z + 0.2], [d + 0.7, z + 0.8], [d + 0.1, z + 1.]], -k, k);
                }
                for s in [-1., 1.] {
                    m.ball("accent", at(s * (k - 1.), d - 0.5, h + 2.), 0.9);
                }
            }
            let top = if key.starts_with("soapstone") { h + 3. } else { h + 1.2 };
            m.place(at(0., -0.8, 0.), 0., |m| {
                collar(m, d + 2.4, top);
            });
        });
    }
    for (i, (key, title, r, h)) in [
        ("cylinder-low", "Wood Stove, Steel Cylinder 38\" High", 9.5, 38.),
        ("cylinder-tall", "Wood Stove, Steel Cylinder 48\" High", 9.5, 48.),
        ("cylinder-stone", "Wood Stove, Stone Clad Cylinder", 11., 50.),
        ("potbelly-small", "Potbelly Stove 30\" High", 8.5, 30.),
        ("potbelly-large", "Potbelly Stove 40\" High", 11., 40.),
        ("barrel", "Barrel Stove, Horizontal", 11.5, 32.),
    ]
    .into_iter()
    .enumerate()
    {
        let it = stove(format!("stove-{key}"), title.into(), "Round-bodied wood stove with flue collar", 1300. + h * 28., h * 0.5)
            .paint(&[("stove", if i < 3 { "metal-black" } else { "metal-iron" })])
            .prop(r#""pipe":"ceiling""#)
            .chimney("pipe");
        c.add(it, |m| {
            if key == "barrel" {
                let l = 32.;
                m.pipe("stove", &[at(0., 0., 16.), at(0., 1., 16.), at(0., l - 1., 16.), at(0., l, 16.)], |j| [r - 1., r, r, r - 1.][j], 28, false);
                for y in [6., l - 6.] {
                    m.pipe("stove", &[at(0., y - 0.5, 16.), at(0., y + 0.5, 16.)], |_| r + 0.4, 28, false);
                    for s in [-1., 1.] {
                        m.pipe("stove", &[at(s * 10., y, 0.), at(s * 6., y, 7.4)], |_| 0.9, 8, false);
                    }
                }
                m.place(at(0., l + 0.1, 0.), 0., |m| {
                    m.block("embers", [-4.6, 4.6], [0., 0.3], [12., 19.4]);
                    flames(m, at(0., 0.5, 12.2), 7., 0.4, 7.);
                    door(m, 13., [10., 21.4], 0.4, true);
                });
                m.place(at(0., 0., 0.), 0., |m| {
                    collar(m, l + 3.2, 16. + r);
                });
                return;
            }
            // Keep the collar centered by moving the body forward.
            let cy = r + 0.5;
            if key.starts_with("potbelly") {
                let q = [
                    [r * 0.62, h * 0.18],
                    [r * 0.7, h * 0.22],
                    [r * 0.95, h * 0.34],
                    [r, h * 0.45],
                    [r * 0.92, h * 0.57],
                    [r * 0.62, h * 0.7],
                    [r * 0.6, h * 0.88],
                    [r * 0.8, h * 0.9],
                    [r * 0.8, h * 0.94],
                    [r * 0.4, h],
                ];
                m.lathe("stove", [0., cy], &q, 26);
                for z in [h * 0.34, h * 0.56] {
                    let k = if z < h * 0.5 { r * 0.97 } else { r * 0.95 };
                    m.lathe("stove", [0., cy], &[[k, z - 0.5], [k + 0.5, z - 0.3], [k + 0.5, z + 0.3], [k, z + 0.5]], 26);
                }
                for i in 0..4 {
                    let a = FRAC_PI_4 + FRAC_PI_2 * i as f64;
                    let p = |k: f64, z: f64| at(k * a.cos(), cy + k * a.sin(), z);
                    m.pipe("stove", &bend(&[p(r, 0.), p(r * 0.8, h * 0.08), p(r * 0.55, h * 0.2)], 3.), |j| 0.75 + j as f64 * 0.08, 8, false);
                }
                m.place(at(0., cy + r * 0.92, 0.), 0., |m| {
                    let z = [h * 0.32, h * 0.58];
                    m.block("embers", [-r * 0.36, r * 0.36], [-1., 0.3], [z[0] + 1.6, z[1] - 1.6]);
                    flames(m, at(0., 0.5, z[0] + 1.8), r * 0.6, 0.4, h * 0.16);
                    door(m, r * 1.1, z, 0.4, false);
                });
            } else {
                let (z0, z1) = (h * 0.42, h * 0.78);
                let n = 28;
                let slot = if key == "cylinder-stone" { "stone" } else { "stove" };
                m.lathe("stove", [0., cy], &[[r - 1., 0.], [r - 1., 1.], [r, 1.2], [r, z0]], n);
                // The wall wraps around the back and leaves the front glazed.
                let (a0, a1) = (FRAC_PI_2 + 0.95, FRAC_PI_2 + TAU - 0.95);
                m.prism(slot, &strip([0., cy], r - 1.2, r, a0, a1, 22), z0, z1);
                m.lathe("stove", [0., cy], &[[r, z1], [r, h - 0.8], [r + 0.4, h - 0.8], [r + 0.4, h]], n);
                m.prism("firescreen", &strip([0., cy], r - 0.6, r - 0.3, FRAC_PI_2 - 0.95, FRAC_PI_2 + 0.95, 10), z0, z1);
                m.prism("firebox", &strip([0., cy], r - 2., r - 1.2, a0, a1, 22), z0, z1);
                embers(m, at(0., cy, z0), r * 1.3, r * 1.2);
                logs(m, at(0., cy, z0 + 0.7), r * 1.1, r, i + 60);
                flames(m, at(0., cy, z0 + 1.4), r, r, (z1 - z0) * 0.8);
                let x = r * 0.9;
                m.rod("accent", at(x, cy + r * 0.62, z0 + 2.), at(x, cy + r * 0.62, z1 - 2.), 0.4);
                m.block("trim", [-r * 0.5, r * 0.5], [cy + r - 0.9, cy + r + 0.1], [h * 0.12, h * 0.3]);
            }
            // The pipe rises six inches from the back of the finished piece.
            m.lathe("pipe", [0., 6.], &[[3.6, h - 0.6], [3.6, h + 0.6], [3.1, h + 1.], [3.1, h + 3.]], 20);
        });
    }
    for (i, (key, title)) in [
        ("pellet-modern", "Pellet Stove, Slim Modern"),
        ("pellet-classic", "Pellet Stove, Cast Classic"),
        ("pellet-wide", "Pellet Stove, Wide Hopper"),
        ("gas-compact", "Gas Stove, Compact Leg"),
        ("gas-wide", "Gas Stove, Wide View"),
        ("cookstove", "Wood Cookstove with Warming Shelf"),
        ("masonry-heater", "Masonry Heater with Bench"),
        ("tent", "Portable Tent Stove"),
    ]
    .into_iter()
    .enumerate()
    {
        let gas = key.starts_with("gas");
        let mut it = stove(format!("stove-{key}"), title.into(), "Freestanding hearth appliance", 1900. + i as f64 * 240., 18.);
        if gas {
            it = it.gas();
        }
        if key == "masonry-heater" {
            it = it.paint(&[("masonry", "stucco-white"), ("wood", "wood-oak")]);
        }
        c.add(it, |m| match key {
            "pellet-modern" | "pellet-classic" | "pellet-wide" => {
                let (w, h) = [(18., 38.), (24., 33.), (30., 36.)][i];
                let legs = if key == "pellet-classic" { 5. } else { 2. };
                body(m, "stove", w, 20., [legs, h - 6.], key == "pellet-classic", 80 + i);
                m.soft("stove", [-w * 0.5, w * 0.5], [0., 20.], [h - 6.1, h], 1.);
                m.soft("stove", [-w * 0.42, w * 0.42], [1., 11.], [h, h + 1.], 0.6);
                m.block("screen", [-2.6, 2.6], [14., 17.], [h - 0.1, h + 0.12]);
                for k in 0..5 {
                    let z = h - 4.8 + k as f64 * 0.8;
                    m.block("trim", [-w * 0.32, w * 0.32], [19.9, 20.2], [z, z + 0.4]);
                }
                for x in [-w * 0.5 + 2., w * 0.5 - 2.] {
                    for y in [2.5, 17.5] {
                        m.rod("trim", at(x, y, 0.), at(x, y, legs + 0.1), if legs > 3. { 1.3 } else { 0.9 });
                    }
                }
                m.disc("pipe", at(0., -3., 9.), at(0., 0.2, 9.), 1.6);
            }
            "gas-compact" | "gas-wide" => {
                let w = if key == "gas-wide" { 32. } else { 22. };
                body(m, "stove", w, 15., [5., 26.], key == "gas-compact", 90 + i);
                m.soft("stove", [-w * 0.5 - 1., w * 0.5 + 1.], [-0.6, 16.4], [26., 27.4], 1.);
                m.disc("pipe", at(0., -4., 20.), at(0., 0.1, 20.), 3.2);
                for x in [-w * 0.5 + 2., w * 0.5 - 2.] {
                    for y in [2., 13.] {
                        m.pipe("stove", &[at(x * 1.08, y, 0.), at(x, y, 5.2)], |j| 0.6 + j as f64 * 0.7, 8, false);
                    }
                }
            }
            "cookstove" => {
                body(m, "stove", 18., 24., [6., 32.], false, 97);
                m.block("stove", [9., 34.], [0., 24.], [6., 32.]);
                m.place(at(21., 24., 0.), 0., |m| {
                    let q = |k: f64| rect(-9.5 + k, 9.5 - k, 11. + k, 29. - k);
                    m.border("stove", &q(0.), &q(2.), -0.1, 1.);
                    m.block("accent", [-6., 6.], [0.9, 1.4], [26.4, 27.2]);
                    m.disc("accent", at(0., 0., 21.), at(0., 0.6, 21.), 2.);
                });
                m.soft("stove", [-10., 35.], [-0.6, 26.], [32., 33.6], 0.6);
                for (x, y) in [(-1., 7.), (-1., 18.), (12., 7.), (12., 18.)] {
                    m.lathe("trim", [x, y], &[[4.2, 33.5], [4.2, 33.8], [3.6, 33.8], [3.4, 33.95]], 20);
                }
                m.block("stove", [-10., 35.], [-0.6, 0.6], [33.5, 58.]);
                m.soft("stove", [-10., 35.], [-0.6, 10.], [52., 53.2], 0.4);
                for x in [-8., 33.] {
                    m.run("accent", &[[0.5, 44.], [9., 52.], [7.4, 52.], [0.5, 46.]], x - 0.4, x + 0.4);
                }
                m.rod("accent", at(-9., 28., 30.), at(34., 28., 30.), 0.5);
                for x in [-8., 33.] {
                    m.rod("accent", at(x, 24., 30.), at(x, 28., 30.), 0.4);
                }
                for x in [-7., 32.] {
                    for y in [2.6, 21.] {
                        m.pipe("stove", &[at(x, y, 0.), at(x, y, 6.2)], |j| 0.8 + j as f64 * 0.8, 8, false);
                    }
                }
                m.disc("pipe", at(12.5, 5., 33.5), at(12.5, 5., 74.), 3.);
            }
            "masonry-heater" => {
                m.place(at(0., 26., 0.), 0., |m| {
                    let o = Opening { w: 36., h: 78., d: 26., ow: 22., oh: 20., sill: 20., arch: 1 };
                    o.draw(m, "masonry", 20.);
                    o.fire(m, 20., 98);
                    unit_front(m, &o, 2);
                    let b = |k: f64, z: f64| lift(&rounded(-18. - k, 18. + k, -26. - k, k, 1., 3), z);
                    m.loft("masonry", &[b(0., 77.9), b(1.5, 79.), b(1.5, 81.), b(0.5, 82.)], false);
                });
                m.soft("masonry", [18., 66.], [0., 24.], [0., 16.], 1.);
                m.soft("wood", [18.2, 67.], [0., 25.], [16., 17.6], 0.5);
                m.soft("fabric", [22., 64.], [2., 23.], [17.6, 20.], 1.4);
            }
            _ => {
                body(m, "stove", 12., 20., [9., 21.], false, 99);
                for x in [-5., 5.] {
                    for y in [2., 18.] {
                        m.rod("trim", at(x * 1.3, y, 0.), at(x, y, 9.2), 0.4);
                    }
                }
                m.disc("pipe", at(0., 4., 20.8), at(0., 4., 62.), 1.6);
                m.lathe("pipe", [0., 4.], &[[2.6, 62.], [2.8, 62.4], [0.3, 64.]], 16);
                for x in [[-13., -6.2], [6.2, 13.]] {
                    for k in 0..4 {
                        let y = 3. + k as f64 * 4.4;
                        m.rod("trim", at(x[0], y, 19.), at(x[1], y, 19.), 0.25);
                    }
                    for y in [3., 16.2] {
                        m.block("trim", x, [y - 0.25, y + 0.25], [18.6, 19.]);
                    }
                }
            }
        });
    }
    // Suspended fires hang from an eight-foot ceiling.
    for (i, (key, title)) in [
        ("orb", "Suspended Fireplace, Orb"),
        ("cone", "Suspended Fireplace, Conical Hood"),
        ("drum", "Suspended Fireplace, Glazed Drum"),
        ("wall-pod", "Suspended Fireplace, Wall Pod"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut it = stove(format!("stove-hanging-{key}"), title.into(), "Ceiling-suspended open fire and flue", 4800. + i as f64 * 400., 26.)
            .paint(&[("stove", "metal-black")])
            .ceiling();
        if key == "wall-pod" {
            it.mount = "wall";
            it.elevation = 18.;
        } else {
            it = it.island();
        }
        c.add(it, |m| {
            let fire = |m: &mut Mesh, z: f64, w: f64| {
                embers(m, at(0., 0., z), w, w);
                logs(m, at(0., 0., z + 0.7), w * 0.8, w * 0.7, 110 + i);
                flames(m, at(0., 0., z + 1.4), w * 0.6, w * 0.6, 11.);
            };
            match key {
                "orb" | "wall-pod" => {
                    // A sphere shell with the front cut away.
                    let r = 15.;
                    let n = 20;
                    let y = |a: f64| a;
                    let ring = |a: f64, r: f64| -> Vec<P3> {
                        (0..n)
                            .map(|k| {
                                let (s, t) = (TAU * k as f64 / n as f64).sin_cos();
                                at(r * a.sin() * t, -r * y(a.cos()), r + r * a.sin() * s)
                            })
                            .collect()
                    };
                    let c = 15.;
                    let place = |q: Vec<P3>, k: f64| -> Vec<P3> { q.into_iter().map(|p| at(p[0], p[1], p[2] - k + c)).collect() };
                    let mut rings: Vec<Vec<P3>> = (0..=9).map(|j| place(ring(0.02 + 2.2 * j as f64 / 9., r), r)).collect();
                    rings.extend((0..=9).rev().map(|j| place(ring(0.02 + 2.2 * j as f64 / 9., r - 0.8), r - 0.8)));
                    m.loft("stove", &rings, false);
                    m.lathe("stove", [0., 0.], &[[10.4, 4.2], [10.4, 5.]], 22);
                    fire(m, 5., 15.);
                    if key == "orb" {
                        m.disc("pipe", at(0., 0., 29.4), at(0., 0., 76.), 3.6);
                        m.lathe("pipe", [0., 0.], &[[5., 75.], [5., 76.]], 22);
                    } else {
                        m.soft("stove", [-7., 7.], [-18., -12.], [8., 22.], 1.);
                    }
                }
                "cone" => {
                    m.lathe("stove", [0., 0.], &[[6., 0.], [15., 3.], [17., 6.], [16.4, 6.4], [14., 4.6], [4., 3.]], 28);
                    m.lathe("stove", [0., 0.], &[[17., 24.], [17.4, 24.4], [4., 44.], [4., 86.], [3.4, 86.], [3.4, 44.], [16.6, 24.4]], 28);
                    for k in 0..3 {
                        let a = TAU * k as f64 / 3. + 0.5;
                        m.rod("stove", at(16. * a.cos(), 16. * a.sin(), 5.8), at(16.4 * a.cos(), 16.4 * a.sin(), 24.8), 0.35);
                    }
                    m.lathe("pipe", [0., 0.], &[[6., 85.], [6., 86.]], 22);
                    fire(m, 4.4, 17.);
                }
                _ => {
                    m.lathe("stove", [0., 0.], &[[11., 0.], [12., 0.6], [12., 5.]], 28);
                    m.lathe("stove", [0., 0.], &[[12., 24.], [12., 29.], [4., 32.], [4., 80.]], 28);
                    m.loft("firescreen", &[(11.7, 5.), (11.7, 24.), (11.4, 24.), (11.4, 5.)].map(|(r, z)| lift(&circle(0., 0., r, 28), z)), true);
                    m.rod("stove", at(0., -11.6, 4.), at(0., -11.6, 25.), 0.9);
                    fire(m, 5., 16.);
                }
            }
        });
    }
}

// Hearths, tools and trim

fn hearth_parts(c: &mut Catalog) {
    let part = |key: String, title: String, family, note: &str, cost: f64| {
        item(key, title, HEARTHS)
            .family(family)
            .note(note)
            .words("fireplace,hearth,accessory,stove,tools")
            .cost(cost)
    };
    let stones = ["stone-slate", "stone-granite-black", "stone-limestone", "tile-travertine", "counter-soapstone"];
    for (i, w) in [48., 60., 72., 84.].into_iter().enumerate() {
        let it = part(format!("hearth-flush-{w}"), format!("Hearth Slab, Flush {w}\" x 18\""), "hearth", "Low stone slab for a fireplace front", 180. + w * 5.)
            .paint(&[("hearth", stones[i])]);
        c.add(it, |m| m.soft("hearth", [-w * 0.5, w * 0.5], [0., 18.], [0., 1.25], 0.25));
        let it = part(format!("hearth-raised-{w}"), format!("Hearth, Raised Masonry {w}\""), "hearth", "Masonry base with bullnose stone cap", 420. + w * 9.)
            .paint(&[("hearth", stones[(i + 1) % 5]), ("masonry", ["brick-red", "stone-ledgestone", "brick-white", "stone-fieldstone"][i])]);
        c.add(it, |m| {
            m.block("masonry", [-w * 0.5 + 1., w * 0.5 - 1.], [0., 18.], [0., 13.]);
            m.soft("hearth", [-w * 0.5, w * 0.5], [0., 19.], [13., 15.], 0.7);
        });
    }
    for w in [72., 96.] {
        let it = part(format!("hearth-floating-{w}"), format!("Hearth, Floating Bench {w}\""), "hearth", "Cantilevered hearth bench", 500. + w * 10.)
            .paint(&[("hearth", "concrete-polished")])
            .wall(12.);
        c.add(it, |m| {
            m.soft("hearth", [-w * 0.5, w * 0.5], [0., 16.], [0., 4.], 0.25);
            m.block("trim", [-w * 0.5 + 6., w * 0.5 - 6.], [0., 8.], [-1.5, 0.02]);
        });
    }
    let it = part("hearth-curved-66".into(), "Hearth Slab, Curved Front 66\"".into(), "hearth", "Bowed stone hearth", 460.);
    c.add(it, |m| {
        let q = |k: f64| {
            let mut q = vec![[-33. + k, 0.], [33. - k, 0.]];
            q.extend((0..=16).map(|i| {
                let x = lerp(1., -1., i as f64 / 16.);
                [x * (33. - k), 12. - k + 9. * (1. - x * x)]
            }));
            q
        };
        m.loft("hearth", &[lift(&q(0.), 0.), lift(&q(0.), 1.3), lift(&q(0.4), 1.7)], false);
    });
    for (i, (key, title, s)) in [("clipped-40", "Clipped Corner 40\"", 40.), ("clipped-48", "Clipped Corner 48\"", 48.), ("round-44", "Round 44\"", 44.), ("half-round-48", "Half Round 48\"", 48.), ("corner-42", "Corner Diagonal 42\"", 42.), ("corner-54", "Corner Diagonal 54\"", 54.), ("glass-40", "Tempered Glass 40\"", 40.)]
        .into_iter()
        .enumerate()
    {
        let it = part(format!("pad-{key}"), format!("Stove Pad, {title}"), "hearth", "Noncombustible floor protection", 160. + s * 5.);
        let slot = if key.starts_with("glass") { "glass" } else { "hearth" };
        let it = if slot == "hearth" { it.paint(&[("hearth", stones[i % 5])]) } else { it };
        c.add(it, |m| {
            let a = s * 0.5;
            let q = match key.split('-').next().unwrap() {
                "clipped" => vec![[-a, -a], [a, -a], [a, a - 9.], [a - 9., a], [-a + 9., a], [-a, a - 9.]],
                "round" => circle(0., 0., a, 32),
                "half" => {
                    let mut q = vec![[-a, -a], [a, -a]];
                    q.extend((0..=18).map(|i| {
                        let (s, t) = (PI * i as f64 / 18.).sin_cos();
                        [a * t, a * s]
                    }));
                    q
                }
                "corner" => vec![[-a, -a], [a, -a], [a, -a * 0.1], [-a * 0.1, a], [-a, a]],
                _ => rounded(-a, a, -a, a, 5., 5),
            };
            let h = if slot == "glass" { 0.3 } else { 1. };
            m.loft(slot, &[lift(&q, 0.), lift(&q, h), lift(&inset(&q, 0.35), h + 0.25)], false);
            if slot == "hearth" {
                m.prism("hearth", &inset(&q, 3.), h + 0.2, h + 0.4);
            }
        });
    }

    for (i, (key, title)) in [
        ("stand", "Tool Set on Stand"),
        ("rack", "Tool Set, Square Rack"),
        ("wall", "Tool Set, Wall Mounted"),
        ("bucket", "Ash Bucket and Shovel"),
        ("bellows", "Hand Bellows"),
        ("kindling", "Kindling Box"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut it = part(format!("tools-{key}"), format!("Fireplace {title}"), "hearth-tools", "Hand tools for tending a fire", 60. + i as f64 * 12.);
        if key == "wall" {
            it = it.wall(18.);
        }
        c.add(it, |m| {
            let tool = |m: &mut Mesh, k: usize, x: f64, y: f64, z: f64| {
                m.rod("mesh", at(x, y, z + 3.), at(x, y, z + 21.), 0.24);
                m.lathe("accent", [x, y], &[[0.3, z + 20.6], [0.55, z + 21.4], [0.4, z + 23.], [0.6, z + 24.], [0.2, z + 24.6]], 10);
                match k % 4 {
                    0 => m.block("mesh", [x - 1.8, x + 1.8], [y - 0.15, y + 0.6], [z, z + 4.6]),
                    1 => m.lathe("bark", [x, y], &[[1.5, z], [1.3, z + 3.], [0.5, z + 4.6]], 12),
                    2 => m.tube("mesh", &bend(&[at(x, y, z + 3.4), at(x, y, z + 0.6), at(x + 1.4, y, z + 1.4)], 0.5), 0.22, 6),
                    _ => {
                        for s in [-1., 1.] {
                            m.tube("mesh", &[at(x, y, z + 9.), at(x + s, y, z + 4.), at(x + s * 0.3, y, z)], 0.18, 6);
                        }
                    }
                }
            };
            match key {
                "stand" => {
                    m.lathe("mesh", [0., 0.], &[[5., 0.], [5., 0.5], [1., 1.2], [0.4, 1.8]], 22);
                    m.rod("mesh", at(0., 0., 1.), at(0., 0., 30.), 0.4);
                    m.ball("accent", at(0., 0., 30.4), 1.1);
                    for k in 0..4 {
                        let a = FRAC_PI_4 + FRAC_PI_2 * k as f64;
                        let (x, y) = (3.6 * a.cos(), 3.6 * a.sin());
                        m.rod("mesh", at(0., 0., 24.6), at(x, y, 24.6), 0.25);
                        tool(m, k, x, y, 1.9);
                    }
                }
                "rack" => {
                    m.block("mesh", [-7., 7.], [-3., 3.], [0., 0.6]);
                    for x in [-6.6, 6.6] {
                        m.block("mesh", [x - 0.3, x + 0.3], [-0.3, 0.3], [0.5, 29.]);
                    }
                    m.block("mesh", [-6.9, 6.9], [-0.3, 0.3], [28.4, 29.]);
                    for k in 0..4 {
                        let x = -4.8 + k as f64 * 3.2;
                        tool(m, k, x, 0., 2.6);
                        m.rod("mesh", at(x, 0., 27.), at(x, 0., 28.5), 0.12);
                    }
                }
                "wall" => {
                    m.soft("wood", [-9., 9.], [0., 0.9], [25., 28.5], 0.3);
                    for k in 0..4 {
                        let x = -6.6 + k as f64 * 4.4;
                        m.rod("mesh", at(x, 0.8, 27.), at(x, 2.2, 27.), 0.2);
                        tool(m, k, x, 2., 2.2);
                    }
                }
                "bucket" => {
                    m.lathe("mesh", [0., 0.], &[[4.6, 0.], [6., 11.], [6.2, 11.2], [5.8, 11.2], [4.4, 0.4]], 24);
                    let q: Vec<P3> = (0..=10)
                        .map(|k| {
                            let (s, t) = (PI * k as f64 / 10.).sin_cos();
                            at(6. * t, 0., 10.6 + 6.4 * s)
                        })
                        .collect();
                    m.tube("mesh", &q, 0.2, 6);
                    m.tilt(at(-2.4, 0.6, 2.), 0.25, |m| tool(m, 0, 0., 0., 0.));
                }
                "bellows" => {
                    let q = |k: f64| {
                        let mut q: Vec<P2> = (0..=14).map(|i| {
                            let a = -0.62 * PI + 1.24 * PI * i as f64 / 14. + FRAC_PI_2 + PI;
                            [(4.2 - k) * a.cos(), 11. - (4.6 - k) * a.sin()]
                        }).collect();
                        q.extend([[0.9 - k * 0.3, 2.4], [-0.9 + k * 0.3, 2.4]]);
                        hull(&q)
                    };
                    m.prism("wood", &q(0.), 0., 0.5);
                    m.loft("bark", &[lift(&q(0.4), 0.5), lift(&q(1.), 1.3), lift(&q(0.4), 2.1)], false);
                    m.prism("wood", &q(0.), 2.1, 2.6);
                    m.pipe("accent", &[at(0., 3., 1.3), at(0., -2., 1.3)], |k| 0.7 - 0.4 * k as f64, 12, false);
                    for z in [0.25, 2.35] {
                        m.tube("wood", &[at(0., 14., z), at(0., 19.6, z)], 0.55, 8);
                    }
                }
                _ => {
                    for x in [[-9., -8.2], [8.2, 9.]] {
                        m.block("wood", x, [-5., 5.], [0., 9.]);
                    }
                    for y in [[-5., -4.2], [4.2, 5.]] {
                        m.block("wood", [-8.2, 8.2], y, [0., 9.]);
                    }
                    m.block("wood", [-8.2, 8.2], [-4.2, 4.2], [0., 0.6]);
                    for k in 0..14 {
                        let x = -7. + (k % 7) as f64 * 2.3;
                        let y = -2. + (k / 7) as f64 * 4.;
                        m.pipe("firewood", &[at(x, y, 0.7), at(x + vary(k) - 0.5, y, 10. + 3. * vary(k + 9))], |_| 0.75, 5, false);
                    }
                }
            }
        });
    }
    for (key, title) in [
        ("hoop", "Log Rack, Steel Hoop"),
        ("rect-48", "Log Rack, Rectangular 48\""),
        ("tall", "Log Rack, Tall Narrow 72\""),
        ("cradle", "Log Holder, Leather Cradle"),
        ("cube", "Log Storage, Stackable Cube"),
        ("cart", "Log Cart, Two Wheel"),
    ] {
        let it = part(format!("logs-{key}"), title.into(), "firewood-storage", "Firewood storage shown filled", 85.)
            .paint(&[("mesh", "metal-black")]);
        c.add(it, |m| {
            // Packs round logs into rows inside a box.
            let fill = |m: &mut Mesh, x: P2, z: f64, rows: usize, l: f64, r: f64| {
                for k in 0..rows {
                    let odd = (k % 2) as f64 * r;
                    let n = ((x[1] - x[0] - odd - 0.1) / (r * 2.)).floor() as usize;
                    for j in 0..n {
                        let p = at(x[0] + r + odd + j as f64 * r * 2., l + 0.5, z + r + k as f64 * r * 1.75);
                        m.place(p, 0., |m| firewood(m, l, r, k * 11 + j));
                    }
                }
            };
            match key {
                "hoop" => {
                    for y in [2., 14.] {
                        let q: Vec<P3> = circle(0., 19., 17., 32).iter().map(|p| at(p[0], y, p[1])).collect();
                        m.hoop("mesh", &q, 0.55, 8);
                        m.block("mesh", [-10., 10.], [y - 0.8, y + 0.8], [0., 2.4]);
                    }
                    for a in [0., 0.6, 1.2, 1.9, 2.5, PI] {
                        let (s, k) = (PI + a).sin_cos();
                        m.rod("mesh", at(17. * k, 2., 19. + 17. * s), at(17. * k, 14., 19. + 17. * s), 0.35);
                    }
                    fill(m, [-10., 10.], 6., 2, 15., 2.);
                    fill(m, [-14., 14.], 13., 3, 15., 2.);
                }
                "rect-48" | "tall" | "cube" => {
                    let (w, h) = match key {
                        "tall" => (14., 72.),
                        "cube" => (20., 20.),
                        _ => (48., 40.),
                    };
                    let k = w * 0.5;
                    for x in [-k, k] {
                        for y in [1., 13.] {
                            m.block("mesh", [x - 0.5, x + 0.5], [y - 0.5, y + 0.5], [0., h]);
                        }
                        m.block("mesh", [x - 0.5, x + 0.5], [1.5, 12.5], [h - 1., h]);
                        m.block("mesh", [x - 0.5, x + 0.5], [1.5, 12.5], [3., 4.]);
                    }
                    for y in [1., 13.] {
                        m.block("mesh", [-k + 0.5, k - 0.5], [y - 0.5, y + 0.5], [3., 4.]);
                        if key != "rect-48" {
                            m.block("mesh", [-k + 0.5, k - 0.5], [y - 0.5, y + 0.5], [h - 1., h]);
                        }
                    }
                    let r = if key == "rect-48" { 2.6 } else { 2.2 };
                    fill(m, [-k + 0.6, k - 0.6], 4., ((h - 9.) / (r * 1.75)) as usize, 15., r);
                }
                "cradle" => {
                    let s = |r: f64, y: f64| -> Vec<P3> { strip([0., 14.], r - 0.2, r + 0.1, PI + 0.1, TAU - 0.1, 14).iter().map(|p| at(p[0], y, p[1])).collect() };
                    m.loft("bark", &[s(10., 0.), s(10., 15.)], false);
                    for x in [-10., 10.] {
                        m.rod("mesh", at(x, -1., 14.), at(x, 16., 14.), 0.4);
                    }
                    for y in [-0.6, 15.6] {
                        for x in [-10., 10.] {
                            m.rod("mesh", at(x, y, 14.), at(-x * 0.7, y, 0.), 0.38);
                        }
                    }
                    fill(m, [-6.4, 6.4], 6.4, 2, 14., 2.1);
                    fill(m, [-8.6, 8.6], 13.6, 1, 14., 2.1);
                }
                _ => {
                    for x in [-10., 10.] {
                        let q = [at(x, 0., 44.), at(x, 3., 40.), at(x, 5., 4.), at(x, 17., 3.), at(x, 17.5, 8.)];
                        m.tube("mesh", &bend(&q, 2.), 0.5, 8);
                        m.disc("rubber", at(x + x.signum() * 0.8, 5., 5.), at(x + x.signum() * 2.6, 5., 5.), 5.);
                    }
                    for (y, z) in [(0., 44.), (4., 22.), (17., 3.), (10., 3.6)] {
                        m.rod("mesh", at(-10., y, z), at(10., y, z), 0.42);
                    }
                    m.rod("mesh", at(-12.4, 5., 5.), at(12.4, 5., 5.), 0.4);
                    m.place(at(0., 0., 0.), 0., |m| {
                        for k in 0..4 {
                            for j in 0..4 - k % 2 {
                                let x = -7. + j as f64 * 4.5 + (k % 2) as f64 * 2.25;
                                m.place(at(x, 21., 6.3 + k as f64 * 4.), 0., |m| firewood(m, 15., 2.2, k * 5 + j));
                            }
                        }
                    });
                }
            }
        });
    }
    // Screens are frames with a dark woven panel and visible wires.
    let screen = |m: &mut Mesh, w: f64, h: f64, arch: bool| {
        let o = Opening { w: 0., h: 0., d: 0., ow: w, oh: h, sill: 0., arch: usize::from(arch) };
        let border = |k: f64| {
            let mut q = o.edge(-k);
            let n = q.len();
            q[0][1] = k;
            q[n - 1][1] = k;
            q
        };
        let ring = |q: Vec<P2>, y: f64| q.iter().map(|p| at(p[0], y, p[1])).collect::<Vec<_>>();
        m.loft("mesh", &[ring(border(0.), -0.4), ring(border(0.), 0.4), ring(border(1.), 0.4), ring(border(1.), -0.4)], true);
        m.face("firescreen", &border(0.8), -0.06, 0.06);
        let top = |x: f64| {
            if arch {
                let t = x / (w * 0.5);
                h - w * 0.22 * (1. - (1. - t * t).max(0.).sqrt())
            } else {
                h
            }
        };
        for x in spread(-w * 0.5, w * 0.5, 2.4).into_iter().skip(1) {
            if x < w * 0.5 - 1. {
                m.block("mesh", [x - 0.07, x + 0.07], [-0.12, 0.12], [0.8, top(x) - 0.9]);
            }
        }
        let n = ((h - w * 0.22) / 2.4) as usize;
        for k in 1..n {
            let z = k as f64 * 2.4;
            m.block("mesh", [-w * 0.5 + 0.9, w * 0.5 - 0.9], [-0.1, 0.1], [z - 0.07, z + 0.07]);
        }
    };
    for (key, title) in [("flat", "Flat Panel 36\""), ("arched", "Arched Panel 40\""), ("trifold", "Three-Panel Folding 48\""), ("trifold-arched", "Three-Panel Arched 45\""), ("doors", "Freestanding with Doors 44\"")] {
        let it = part(format!("screen-{key}"), format!("Fireplace Screen, {title}"), "fire-screen", "Spark guard with woven metal mesh", 130.);
        c.add(it, |m| match key {
            "trifold" | "trifold-arched" => {
                let arch = key == "trifold-arched";
                screen(m, 28., 32., arch);
                for s in [-1., 1.] {
                    let a = 0.75;
                    let l: f64 = if arch { 11. } else { 13. };
                    let p = at(s * (14.3 + l * 0.5 * f64::cos(a)), -l * 0.5 * f64::sin(a), 0.);
                    m.place(p, -s * a, |m| screen(m, l, if arch { 25. } else { 30. }, false));
                }
            }
            _ => {
                let (w, h) = match key {
                    "flat" => (36., 30.),
                    "arched" => (40., 32.),
                    _ => (44., 33.),
                };
                if key == "doors" {
                    for s in [-1., 1.] {
                        m.place(at(s * 11., 0., 1.), 0., |m| screen(m, 21.6, h - 2., false));
                        m.rod("accent", at(s * 1.6, 0.8, 14.), at(s * 1.6, 0.8, 20.), 0.3);
                    }
                    let q = |k: f64| rect(-w * 0.5 - 1. + k, w * 0.5 + 1. - k, k, h + 1. - k);
                    m.border("mesh", &q(0.), &q(1.2), -0.6, 0.6);
                } else {
                    screen(m, w, h, key == "arched");
                    m.tube("accent", &bend(&[at(-3., 0.3, h - 1.), at(-3., 1.6, h + 0.6), at(3., 1.6, h + 0.6), at(3., 0.3, h - 1.)], 0.6), 0.25, 8);
                }
                for x in [-w * 0.36, w * 0.36] {
                    m.run("mesh", &[[-5., 0.], [5., 0.], [4.4, 0.8], [0.6, 2.2], [-0.6, 2.2], [-4.4, 0.8]], x - 0.5, x + 0.5);
                }
            }
        });
    }
    for (i, w) in [36., 42., 48.].into_iter().enumerate() {
        for arch in [false, true] {
            if arch && w > 42. {
                continue;
            }
            let shape = if arch { "Arched" } else { "Square" };
            let it = part(format!("glass-doors-{}-{w}", shape.to_lowercase()), format!("Fireplace Glass Doors, {shape} {w}\""), "fire-screen", "Framed bifold doors for a masonry opening", 420. + w * 6.)
                .paint(&[("unit", ["metal-black", "metal-bronze", "metal-brass"][i])]);
            c.add(it, |m| {
                let h = w * 0.72;
                let o = Opening { w: w + 4., h: h + 2., d: 1., ow: w - 2., oh: h - 3., sill: 2.2, arch: usize::from(arch) };
                unit_front(m, &o, 2);
                m.block("unit", [-w * 0.5, w * 0.5], [0., 1.1], [0., 1.6]);
                for x in [-w * 0.25, w * 0.25] {
                    m.block("unit", [x - 0.4, x + 0.4], [0.3, 0.8], [2.2, h * 0.75]);
                }
            });
        }
    }
    for w in [20., 24., 30., 36.] {
        let it = part(format!("grate-{w}"), format!("Fire Grate, Forged Bars {w}\""), "firebox-fittings", "Steel log grate", 50. + w * 2.);
        c.add(it, |m| {
            m.place(at(0., 0., 0.), 0., |m| grate(m, [0.; 3], w, 14., 4.));
        });
    }
    for w in [18., 24., 30.] {
        let it = item(format!("gas-logs-{w}"), format!("Gas Log Set {w}\""), HEARTHS)
            .family("firebox-fittings")
            .note("Ceramic logs, grate and lit burner")
            .words("gas logs,fireplace,burner,insert,ceramic")
            .cost(320. + w * 14.)
            .gas()
            .fire(350., at(0., 0., 10.));
        c.add(it, |m| log_fire(m, [0.; 3], w, 13., 18., w as usize));
    }
    for (key, title) in [("andirons-ball", "Andirons, Ball Finial Pair"), ("andirons-twist", "Andirons, Ring Top Pair"), ("fireback-arched", "Fireback, Arched Cast Iron"), ("fireback-square", "Fireback, Paneled Cast Iron"), ("fender-low", "Hearth Fender, Low Curb 56\""), ("fender-club", "Hearth Fender, Padded Seat 74\"")] {
        let it = part(key.into(), title.into(), "firebox-fittings", "Traditional hearth fitting", 180.);
        c.add(it, |m| match key {
            "andirons-ball" | "andirons-twist" => {
                for x in [-8., 8.] {
                    m.tube("grate", &bend(&[at(x, 0., 4.), at(x, -15., 4.), at(x, -15., 0.)], 1.), 0.5, 8);
                    for s in [-1., 1.] {
                        m.tube("grate", &bend(&[at(x, 0., 4.4), at(x + s * 3., 0.6, 3.6), at(x + s * 4., 0.8, 0.)], 1.6), 0.5, 8);
                    }
                    if key == "andirons-ball" {
                        m.lathe("brass", [x, 0.], &[[0.8, 4.], [1.2, 5.], [0.6, 6.5], [0.9, 10.], [0.5, 13.], [1., 14.]], 14);
                        m.ball("brass", at(x, 0., 15.8), 2.);
                    } else {
                        m.block("grate", [x - 0.5, x + 0.5], [-0.5, 0.5], [4., 15.]);
                        let q: Vec<P3> = circle(x, 17.4, 2.2, 18).iter().map(|p| at(p[0], 0., p[1])).collect();
                        m.hoop("grate", &q, 0.45, 8);
                    }
                }
            }
            "fireback-arched" | "fireback-square" => {
                let arch = usize::from(key == "fireback-arched");
                let o = Opening { w: 0., h: 0., d: 0., ow: 24., oh: 26., sill: 0., arch };
                let q = |k: f64| {
                    let mut q = o.edge(-k);
                    let n = q.len();
                    q[0][1] = k;
                    q[n - 1][1] = k;
                    q
                };
                m.face("grate", &q(0.), 0., 0.9);
                m.border("grate", &q(0.4), &q(1.6), 0.8, 1.5);
                m.border("grate", &q(3.), &q(3.6), 0.8, 1.2);
                for k in 0..8 {
                    let a = TAU * k as f64 / 8.;
                    m.pipe("grate", &[at(0., 0.9, 12.), at(4. * a.cos(), 0.9, 12. + 4. * a.sin())], |j| 0.9 - 0.5 * j as f64, 6, false);
                }
            }
            _ => {
                let club = key == "fender-club";
                let (w, h) = if club { (33., 18.) } else { (27., 6.) };
                let path = [at(-w, 0., 0.), at(-w, 17., 0.), at(w, 17., 0.), at(w, 0., 0.)];
                let rail = |m: &mut Mesh, slot, z: f64, r: f64| {
                    let q: Vec<P3> = path.iter().map(|p| at(p[0], p[1], z)).collect();
                    m.tube(slot, &bend(&q, 2.), r, 10);
                };
                rail(m, "brass", 0.9, 0.9);
                rail(m, "brass", h, 0.6);
                for x in spread(-w + 3., w - 3., 6.) {
                    m.rod("brass", at(x, 17., 0.8), at(x, 17., h), 0.32);
                }
                for x in [-w, w] {
                    for y in [1., 7., 13.] {
                        m.rod("brass", at(x, y, 0.8), at(x, y, h), 0.32);
                    }
                }
                if club {
                    m.soft("bark", [-w - 4., w + 4.], [13., 21.], [h, h + 3.2], 1.4);
                    for x in [[-w - 4., -w + 4.], [w - 4., w + 4.]] {
                        m.soft("bark", x, [-1., 13.2], [h, h + 3.2], 1.4);
                    }
                }
            }
        });
    }
    for (i, w) in [24., 36., 48., 60., 72.].into_iter().enumerate() {
        let it = item(format!("burner-linear-{w}"), format!("Linear Burner Tray {w}\""), HEARTHS)
            .family("firebox-fittings")
            .note("Drop-in gas burner with fire media")
            .words("burner,gas,fire pit,fireplace,linear,insert,fire glass")
            .cost(240. + w * 7.)
            .paint(&[("media", ["glass-tinted", "stone-river-rock", "glass-frosted"][i % 3])])
            .gas()
            .fire(350., at(0., 0., 5.));
        c.add(it, |m| {
            let k = w * 0.5;
            let q = |i: f64| rect(-k + i, k - i, -4. + i, 4. - i);
            m.loft("trim", &[lift(&q(0.), 0.), lift(&q(0.), 2.), lift(&q(0.5), 2.), lift(&q(0.5), 0.4)], false);
            beads(m, [-k + 0.6, k - 0.6], [-3.4, 3.4], 0.5, 1.2, i + 600);
            flames(m, at(0., 0., 1.2), w - 6., 3., 8.);
        });
    }
    for r in [9.5, 15.] {
        let it = item(format!("burner-round-{}", (r * 2.) as i32), format!("Round Burner Pan {}\"", r * 2.), HEARTHS)
            .family("firebox-fittings")
            .note("Drop-in round gas burner with lava stones")
            .words("burner,gas,fire pit,round,insert,lava")
            .cost(180. + r * 14.)
            .paint(&[("media", "stone-river-rock")])
            .gas()
            .fire(350., at(0., 0., 5.));
        c.add(it, |m| {
            m.lathe("trim", [0., 0.], &[[r, 0.], [r, 2.], [r - 0.4, 2.], [r - 0.4, 0.4]], 28);
            let k = r * 0.68;
            m.lathe("media", [0., 0.], &[[r - 0.45, 0.3], [r - 0.45, 1.]], 28);
            beads(m, [-k, k], [-k, k], 0.5, 1.7, r as usize + 610);
            flames(m, at(0., 0., 1.6), r, r, 9.);
        });
    }

    // Chimney and vent pieces
    for (key, title, cost) in [
        ("hood-tapered", "Fireplace Hood, Tapered Metal 42\"", 780.),
        ("hood-curved", "Fireplace Hood, Curved Copper 48\"", 1250.),
        ("breast-48", "Chimney Breast, Plaster 48\"", 620.),
        ("breast-60", "Chimney Breast, Shiplap 60\"", 760.),
        ("breast-brick-54", "Chimney Breast, Brick 54\"", 1400.),
        ("pipe-straight-36", "Stovepipe, Straight 36\"", 60.),
        ("pipe-elbow", "Stovepipe, 90 Degree Elbow", 45.),
        ("pipe-offset", "Stovepipe, Offset Pair", 95.),
        ("pipe-ceiling-box", "Stovepipe, Ceiling Support Box", 120.),
        ("vent-wall-cap", "Direct Vent, Exterior Wall Cap", 140.),
        ("chimney-cap", "Chimney Cap, Screened", 110.),
        ("chimney-pot-round", "Chimney Pot, Round Terracotta", 210.),
        ("chimney-pot-octagon", "Chimney Pot, Octagonal", 260.),
        ("chase-cover", "Chimney Chase Top 48\" x 30\"", 420.),
    ] {
        let family = if key.starts_with("hood") || key.starts_with("breast") { "chimney-breast" } else { "chimney-parts" };
        let mut it = part(key.into(), title.into(), family, "Chimney or vent component", cost)
            .words("chimney,vent,flue,stovepipe,hood,fireplace");
        if key.starts_with("hood") {
            it = it.wall(48.);
        }
        if key == "hood-curved" {
            it = it.paint(&[("accent", "metal-copper")]);
        }
        if key.starts_with("pipe") || key.starts_with("chim") || key == "chase-cover" {
            it = it.island();
        }
        c.add(it, |m| {
            let elbow = |m: &mut Mesh, path: &[P3], r: f64| {
                let q = bend(path, 4.);
                m.tube("pipe", &q, 3., 18);
                let n = path.len() - 1;
                for (p, d) in [(path[0], sub(path[1], path[0])), (path[n], sub(path[n - 1], path[n]))] {
                    let u = unit(d);
                    m.disc("pipe", p, std::array::from_fn(|i| p[i] + u[i] * 1.6), r);
                }
            };
            match key {
                "hood-tapered" => {
                    m.block("accent", [-21., 21.], [0., 20.], [0., 3.]);
                    let r = |a: f64, y: f64, z: f64| lift(&rect(-a, a, 0., y), z);
                    m.loft("accent", &[r(21., 20., 3.), r(7., 10., 24.), r(7., 10., 48.)], false);
                    m.block("trim", [-18., 18.], [2., 18.], [-0.3, 0.02]);
                }
                "hood-curved" => {
                    let r = |a: f64, y: f64, z: f64| lift(&rect(-a, a, 0., y), z);
                    let q: Vec<_> = (0..=8)
                        .map(|i| {
                            let t = i as f64 / 8.;
                            let k = (1. - t) * (1. - t);
                            r(8. + 16. * k, 10. + 12. * k, 4. + 26. * t)
                        })
                        .collect();
                    m.loft("accent", &q, false);
                    m.soft("accent", [-24.6, 24.6], [0., 22.6], [0., 4.1], 0.4);
                    m.block("accent", [-8., 8.], [0., 10.], [30., 48.]);
                    for x in spread(-22., 22., 5.5) {
                        m.ball("trim", at(x, 22.6, 2.), 0.45);
                    }
                }
                "breast-48" => {
                    m.block("chase", [-24., 24.], [0., 16.], [0., 96.]);
                    m.block("chase", [-24.6, 24.6], [0., 16.6], [0., 5.]);
                }
                "breast-60" => {
                    m.block("chase", [-29., 29.], [0., 15.], [0., 96.]);
                    for i in 0..13 {
                        let z = i as f64 * 7.3;
                        m.block("chase", [-29.8, 29.8], [0., 15.8], [z + 0.15, z + 7.15]);
                    }
                    for x in [-29.4, 29.4] {
                        m.block("chase", [x - 1.4, x + 1.4], [13., 16.4], [0., 96.]);
                    }
                }
                "breast-brick-54" => {
                    m.block("masonry", [-27., 27.], [0., 20.], [0., 72.]);
                    for i in 0..4 {
                        let k = i as f64 * 1.3;
                        m.block("masonry", [-27. - k, 27. + k], [0., 20. + k], [72. + i as f64 * 2.6, 74.6 + i as f64 * 2.6]);
                    }
                    m.block("masonry", [-27., 27.], [0., 20.], [82.4, 96.]);
                }
                "pipe-straight-36" => {
                    m.disc("pipe", at(0., 0., 0.), at(0., 0., 36.), 3.);
                    for z in [0., 34.4] {
                        m.disc("pipe", at(0., 0., z), at(0., 0., z + 1.6), 3.2);
                    }
                    m.disc("accent", at(2.8, 0., 20.), at(4.4, 0., 20.), 0.3);
                    m.rod("accent", at(4.3, 0., 18.6), at(4.3, 0., 21.4), 0.3);
                }
                "pipe-elbow" => elbow(m, &[at(0., 0., 0.), at(0., 0., 9.), at(0., -9., 9.)], 3.25),
                "pipe-offset" => elbow(m, &[at(0., 0., 0.), at(0., 0., 9.), at(9., 0., 18.), at(9., 0., 27.)], 3.25),
                "pipe-ceiling-box" => {
                    m.block("trim", [-7., 7.], [-7., 7.], [0., 0.8]);
                    m.block("trim", [-6., 6.], [-6., 6.], [0.8, 10.]);
                    m.disc("pipe", at(0., 0., -6.), at(0., 0., 0.1), 3.);
                    m.disc("chimney", at(0., 0., 9.9), at(0., 0., 24.), 4.);
                }
                "vent-wall-cap" => {
                    m.block("accent", [-6.5, 6.5], [0., 0.5], [0., 13.]);
                    m.disc("accent", at(0., 0.4, 6.5), at(0., 7., 6.5), 4.);
                    for i in 0..4 {
                        let y = 2.2 + i as f64 * 1.2;
                        m.disc("trim", at(0., y, 6.5), at(0., y + 0.4, 6.5), 4.6);
                    }
                    m.disc("accent", at(0., 7., 6.5), at(0., 7.5, 6.5), 5.2);
                }
                "chimney-cap" => {
                    m.block("chimney", [-7.5, 7.5], [-7.5, 7.5], [0., 1.4]);
                    for x in spread(-7., 7., 1.4) {
                        for y in [-7., 7.] {
                            m.block("mesh", [x - 0.1, x + 0.1], [y - 0.1, y + 0.1], [1.3, 9.]);
                            if x.abs() < 6.9 {
                                m.block("mesh", [y - 0.1, y + 0.1], [x - 0.1, x + 0.1], [1.3, 9.]);
                            }
                        }
                    }
                    let r = |a: f64, z: f64| lift(&rect(-a, a, -a, a), z);
                    m.loft("chimney", &[r(9.5, 8.8), r(9.5, 9.4), r(1., 12.)], false);
                }
                "chimney-pot-round" => {
                    m.lathe("flue", [0., 0.], &[[8., 0.], [8., 2.], [6.6, 3.], [5.6, 20.], [6.6, 21.], [7.2, 23.], [6.6, 24.], [4.8, 24.], [4.4, 21.], [4.4, 3.]], 26);
                }
                "chimney-pot-octagon" => {
                    let q = [[8.4, 0.], [8.4, 3.], [6.8, 4.], [6., 26.], [7.4, 27.], [7.4, 30.], [6.6, 31.], [5., 31.], [4.6, 27.], [4.6, 4.]];
                    m.lathe("flue", [0., 0.], &q, 8);
                }
                _ => {
                    let r = |a: f64, b: f64, z: f64| lift(&rect(-a, a, -b, b), z);
                    m.loft("crown", &[r(24., 15., 0.), r(25.5, 16.5, 1.), r(25.5, 16.5, 3.), r(23., 14., 4.6)], false);
                    for x in [-10., 10.] {
                        m.lathe("flue", [x, 0.], &[[4.8, 4.], [4.8, 14.], [4., 14.], [4., 5.]], 20);
                    }
                }
            }
        });
    }
}

// Outdoor fires

fn outdoor_fires(c: &mut Catalog) {
    let pit = |key: String, title: String, note: &str, cost: f64, z: f64| {
        item(key, title, OUTDOOR)
            .family("outdoor-fire")
            .note(note)
            .words("fire pit,outdoor,patio,fireplace,garden,backyard")
            .cost(cost)
            .fire(500., at(0., 0., z))
            .island()
    };
    let mason = ["stone-fieldstone", "stone-ledgestone", "brick-tumbled", "stone-sandstone"];
    for (i, (s, rows)) in [(36., 3), (44., 3), (54., 4)].into_iter().enumerate() {
        let it = pit(format!("pit-block-round-{s}"), format!("Fire Pit, Round Stone {s}\""), "Dry-laid block ring with a log fire", 420. + s * 9., 14.)
            .paint(&[("masonry", mason[i])]);
        c.add(it, |m| {
            let r = s * 0.5;
            let n = (r * TAU / 11.).round() as usize;
            for row in 0..rows {
                let z = row as f64 * 4.;
                for k in 0..n {
                    let a = TAU * (k as f64 + (row % 2) as f64 * 0.5) / n as f64;
                    let e = PI / n as f64 * 0.96;
                    let j = vary(row * 50 + k) * 0.5;
                    m.prism("masonry", &strip([0., 0.], r - 9., r - j, a - e, a + e, 3), z + 0.05, z + 3.95);
                }
            }
            let z = rows as f64 * 4.;
            m.outlines.clear();
            m.loft("trim", &[(r - 8.8, 2.), (r - 8.8, z + 0.6), (r - 9.4, z + 0.6), (r - 9.4, 2.)].map(|(r, z)| lift(&circle(0., 0., r, 28), z)), true);
            m.lathe("firebox", [0., 0.], &[[r - 9.2, 0.], [r - 9.2, 1.4]], 28);
            m.mark_ring([0., 0.], r);
            m.mark_ring([0., 0.], r - 9.);
            log_fire(m, at(0., 0., 1.4), r * 0.8, r * 0.7, 18., i + 700);
        });
    }
    for (i, (key, title, w, d)) in [("square-40", "Square Stone 42\"", 40., 40.), ("rect-60", "Rectangular Stone 62\"", 60., 36.)].into_iter().enumerate() {
        let it = pit(format!("pit-block-{key}"), format!("Fire Pit, {title}"), "Capped masonry walls with a log fire", 900. + w * 12., 14.)
            .paint(&[("masonry", mason[i + 1])]);
        c.add(it, |m| {
            let (a, b) = (w * 0.5, d * 0.5);
            for y in [[-b, -b + 8.], [b - 8., b]] {
                m.block("masonry", [-a, a], y, [0., 14.]);
            }
            for x in [[-a, -a + 8.], [a - 8., a]] {
                m.block("masonry", x, [-b + 8., b - 8.], [0., 14.]);
            }
            let q = |k: f64| rect(-a + k, a - k, -b + k, b - k);
            m.loft("hearth", &[lift(&q(-1.), 14.), lift(&q(-1.), 16.), lift(&q(9.), 16.), lift(&q(9.), 14.)], true);
            m.mark(&q(9.), true, false);
            m.block("firebox", [-a + 8., a - 8.], [-b + 8., b - 8.], [0., 2.]);
            log_fire(m, at(0., 0., 2.), w - 22., d - 22., 20., i + 720);
        });
    }
    for (i, (key, title, w, d, h)) in [
        ("chat-48", "Low Table 48\"", 48., 30., 16.),
        ("chat-60", "Low Table 60\"", 60., 32., 16.),
        ("dining-72", "Dining Height 72\"", 72., 38., 29.),
        ("bar-60", "Bar Height 60\"", 60., 32., 41.),
        ("square-42", "Square Table 42\"", 42., 42., 17.),
    ]
    .into_iter()
    .enumerate()
    {
        let it = pit(format!("table-{key}"), format!("Fire Table, {title}"), "Gas fire table with fire glass and wind guard", 900. + w * 16., h + 5.)
            .gas()
            .paint(&[
                ("concrete", ["concrete-polished", "wood-teak", "stone-granite-black", "tile-slate", "stone-travertine"][i]),
                ("media", ["glass-tinted", "stone-river-rock", "glass-frosted"][i % 3]),
            ]);
        c.add(it, |m| {
            let (a, b) = (w * 0.5, d * 0.5);
            let (u, v) = (w * 0.28, if w == d { d * 0.28 } else { 5. });
            let q = |p: f64, r: f64, k: f64| rect(-p + k, p - k, -r + k, r - k);
            m.loft("concrete", &[lift(&q(a, b, 0.), h - 2.4), lift(&q(a, b, 0.), h), lift(&q(u, v, 0.), h), lift(&q(u, v, 0.), h - 2.4)], true);
            m.loft("trim", &[lift(&q(u, v, 0.), h - 4.), lift(&q(u, v, 0.), h - 0.6), lift(&q(u, v, 0.4), h - 0.6), lift(&q(u, v, 0.4), h - 3.4)], false);
            m.mark(&q(u, v, 0.), true, false);
            beads(m, [-u + 0.5, u - 0.5], [-v + 0.5, v - 0.5], h - 3.2, 1.3, i + 740);
            flames(m, at(0., 0., h - 2.6), u * 1.7, v, 10.);
            for y in [-v - 1.6, v + 1.6] {
                m.block("glass", [-u - 1.6, u + 1.6], [y - 0.15, y + 0.15], [h, h + 6.]);
            }
            if h > 20. {
                m.block("trim", [-u, u], [-v - 3., v + 3.], [0., h - 2.4]);
                m.block("trim", [-u - 4., u + 4.], [-v - 5., v + 5.], [0., 1.]);
            } else {
                m.block("trim", [-a + 4., a - 4.], [-b + 4., b - 4.], [1., h - 2.4]);
                for x in spread(-a + 6., a - 6., 5.) {
                    m.block("trim", [x - 0.3, x + 0.3], [b - 4.1, b - 3.6], [1.5, h - 3.]);
                }
                m.block("trim", [-a + 5., a - 5.], [-b + 5., b - 5.], [0., 1.]);
            }
        });
    }
    let it = pit("table-round-44".into(), "Fire Table, Round 44\"".into(), "Gas fire table with faceted base", 1500., 21.).gas();
    c.add(it, |m| {
        let ring = |r: f64, z: f64| lift(&circle(0., 0., r, 32), z);
        m.loft("concrete", &[ring(22., 14.), ring(22., 16.4), ring(8., 16.4), ring(8., 14.)], true);
        m.lathe("concrete", [0., 0.], &[[12., 0.], [16., 14.1]], 12);
        beads(m, [-5.4, 5.4], [-5.4, 5.4], 14.2, 1.6, 760);
        m.mark_ring([0., 0.], 8.);
        flames(m, at(0., 0., 15.4), 9., 8., 10.);
    });
    for (i, (key, title)) in [
        ("bowl-30", "Steel Bowl 32\""),
        ("bowl-40", "Steel Bowl 42\""),
        ("concrete-bowl", "Concrete Bowl with Gas Burner"),
        ("smokeless-20", "Smokeless Cylinder 20\""),
        ("smokeless-27", "Smokeless Cylinder 27\""),
        ("basket", "Iron Fire Basket"),
        ("sphere", "Pierced Steel Sphere"),
        ("column", "Gas Fire Column"),
        ("sunken", "Sunken Round Pit with Bench"),
    ]
    .into_iter()
    .enumerate()
    {
        let gas = matches!(key, "concrete-bowl" | "column");
        let mut it = pit(format!("pit-{key}"), format!("Fire Pit, {title}"), "Outdoor fire feature", 260. + i as f64 * 90., 16.);
        if gas {
            it = it.gas().paint(&[("media", "stone-river-rock")]);
        }
        if key.starts_with("bowl") {
            it = it.paint(&[("stove", "metal-corten")]);
        }
        c.add(it, |m| match key {
            "bowl-30" | "bowl-40" => {
                let r = if key == "bowl-30" { 15. } else { 20. };
                let mut q: Vec<P2> = (0..=7)
                    .map(|k| {
                        let a = 1.2 * k as f64 / 7.;
                        [(r * a.sin() / 1.2f64.sin()).max(0.4), 6. + r * 0.85 * (1. - a.cos())]
                    })
                    .collect();
                let inner: Vec<P2> = q.iter().rev().map(|p| [p[0] * 0.98 - 0.1, p[1] + 0.4]).collect();
                q.push([r + 1., q[7][1]]);
                q.push([r + 1., q[7][1] + 0.4]);
                q.extend(inner);
                m.lathe("stove", [0., 0.], &q, 28);
                for k in 0..3 {
                    let a = TAU * k as f64 / 3.;
                    m.tube("stove", &[at(r * 0.75 * a.cos(), r * 0.75 * a.sin(), 0.), at(r * 0.5 * a.cos(), r * 0.5 * a.sin(), 8.)], 0.7, 8);
                }
                log_fire(m, at(0., 0., 7.4), r * 0.9, r * 0.7, 16., 770 + i);
            }
            "concrete-bowl" => {
                m.lathe("concrete", [0., 0.], &[[9., 0.], [15., 4.], [18., 11.], [18.4, 15.], [17., 15.4], [16., 13.], [14.6, 11.]], 32);
                m.lathe("media", [0., 0.], &[[14., 10.8], [14.8, 11.6]], 32);
                beads(m, [-9.4, 9.4], [-9.4, 9.4], 11., 2.2, 781);
                flames(m, at(0., 0., 12.6), 13., 10., 13.);
            }
            "smokeless-20" | "smokeless-27" => {
                let r = if key == "smokeless-20" { 9.8 } else { 13.5 };
                let h = r * 1.5;
                m.lathe("chimney", [0., 0.], &[[r * 0.9, 0.], [r * 0.9, 1.4], [r, 1.6], [r, h], [r - 1.4, h + 0.6], [r - 2., h], [r - 2., 3.]], 32);
                for k in 0..20 {
                    let a = TAU * k as f64 / 20.;
                    let p = |r: f64| at(r * a.cos(), r * a.sin(), 3.2);
                    m.disc("rubber", p(r - 0.3), p(r + 0.05), 0.5);
                }
                log_fire(m, at(0., 0., 3.), r * 1.2, r, h * 1.3, 790);
            }
            "basket" => {
                for (r, z) in [(9., 7.), (11., 13.), (13., 20.)] {
                    let q: Vec<P3> = circle(0., 0., r, 24).iter().map(|p| at(p[0], p[1], z)).collect();
                    m.hoop("mesh", &q, 0.4, 8);
                }
                for k in 0..14 {
                    let a = TAU * k as f64 / 14.;
                    let p = |r: f64, z: f64| at(r * a.cos(), r * a.sin(), z);
                    m.tube("mesh", &[p(9., 7.), p(13., 20.), p(14.4, 22.)], 0.3, 6);
                }
                for k in 0..3 {
                    let a = TAU * k as f64 / 3.;
                    m.rod("mesh", at(11. * a.cos(), 11. * a.sin(), 0.), at(8.6 * a.cos(), 8.6 * a.sin(), 7.4), 0.55);
                }
                m.lathe("mesh", [0., 0.], &[[9., 6.8], [9., 7.2]], 24);
                log_fire(m, at(0., 0., 7.2), 13., 11., 20., 795);
            }
            "sphere" => {
                // Meridian and parallel bands leave regular openings.
                let r = 15.;
                for k in 0..10 {
                    let a = TAU * k as f64 / 10.;
                    let q: Vec<P3> = (0..=12)
                        .map(|j| {
                            let (s, t) = lerp(0.5, PI - 0.28, j as f64 / 12.).sin_cos();
                            at(r * s * a.cos(), r * s * a.sin(), 18. + r * t)
                        })
                        .collect();
                    m.tube("stove", &q, 0.7, 6);
                }
                for t in [0.5, 1., 1.57, 2.14, 2.6_f64] {
                    let q: Vec<P3> = circle(0., 0., r * t.sin(), 28).iter().map(|p| at(p[0], p[1], 18. + r * t.cos())).collect();
                    m.hoop("stove", &q, 0.8, 6);
                }
                m.lathe("stove", [0., 0.], &[[8., 0.], [8., 1.], [4., 3.8]], 24);
                m.lathe("stove", [0., 0.], &[[8., 5.2], [8., 6.]], 24);
                log_fire(m, at(0., 0., 6.), 13., 11., 20., 796);
            }
            "column" => {
                m.soft("concrete", [-9., 9.], [-9., 9.], [0., 26.], 0.6);
                let q = |k: f64| rect(-10. + k, 10. - k, -10. + k, 10. - k);
                m.loft("trim", &[lift(&q(0.), 26.), lift(&q(0.), 28.), lift(&q(2.), 28.), lift(&q(2.), 26.6)], false);
                beads(m, [-7.8, 7.8], [-7.8, 7.8], 26.8, 1.8, 797);
                flames(m, at(0., 0., 28.), 11., 9., 13.);
            }
            _ => {
                let ring = |r: f64, z: f64| lift(&circle(0., 0., r, 36), z);
                m.loft("masonry", &[ring(20., 0.), ring(20., 14.), ring(14., 14.), ring(14., 0.)], true);
                m.loft("hearth", &[ring(20.8, 14.), ring(20.8, 16.), ring(13.4, 16.), ring(13.4, 14.)], true);
                m.lathe("firebox", [0., 0.], &[[14.2, 0.], [14.2, 1.6]], 36);
                log_fire(m, at(0., 0., 1.6), 18., 15., 20., 798);
                m.mark_ring([0., 0.], 13.4);
                m.mark_ring([0., 0.], 20.8);
                m.mark_arc([0., 0.], 57., PI + 0.15, TAU - 0.15, false);
                // The bench wraps around the back half.
                m.prism("masonry", &strip([0., 0.], 58., 74., PI + 0.15, TAU - 0.15, 24), 0., 16.);
                m.prism("wood", &strip([0., 0.], 57., 75., PI + 0.15, TAU - 0.15, 24), 16., 17.6);
                m.prism("masonry", &strip([0., 0.], 74., 80., PI + 0.15, TAU - 0.15, 24), 0., 32.);
            }
        });
    }
    for (i, (key, title)) in [
        ("fireplace-60", "Outdoor Fireplace, Stone 60\""),
        ("fireplace-seats", "Outdoor Fireplace with Seat Walls"),
        ("fireplace-linear", "Outdoor Fireplace, Linear Gas 84\""),
        ("fireplace-wood-boxes", "Outdoor Fireplace with Wood Boxes"),
        ("pizza-oven", "Pizza Oven, Domed on Stand"),
        ("pizza-oven-brick", "Pizza Oven, Brick Arch"),
        ("oven-fireplace", "Outdoor Fireplace with Pizza Oven"),
        ("chiminea-clay", "Chiminea, Terracotta"),
        ("chiminea-steel", "Chiminea, Steel Tower"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut it = pit(format!("outdoor-{key}"), title.into(), "Outdoor hearth with raised fire", 2600. + i as f64 * 380., 26.)
            .paint(&if key.starts_with("chiminea") {
                vec![("stove", if key.ends_with("clay") { "tile-terracotta" } else { "metal-corten" })]
            } else if key == "pizza-oven" {
                vec![("masonry", "stucco-white")]
            } else {
                vec![("masonry", mason[i % 4])]
            });
        if key == "fireplace-linear" {
            it = it.gas().paint(&[("firebox", "metal-black")]);
        }
        c.add(it, |m| {
            let stack = |m: &mut Mesh, w: f64, z: P2| {
                m.block("masonry", [-w * 0.5, w * 0.5], [-28., -6.], z);
                m.soft("crown", [-w * 0.5 - 2., w * 0.5 + 2.], [-30., -4.], [z[1], z[1] + 3.], 0.4);
                m.lathe("flue", [0., -17.], &[[5., z[1] + 3.], [5., z[1] + 9.], [4.2, z[1] + 9.], [4.2, z[1] + 4.]], 20);
            };
            let hearth = |m: &mut Mesh, w: f64, ow: f64, oh: f64, arch: usize, seed: usize| {
                let o = Opening { w, h: 60., d: 32., ow, oh, sill: 16., arch };
                o.draw(m, "masonry", 22.);
                o.fire(m, 22., seed);
                m.soft("hearth", [-w * 0.5 - 3., w * 0.5 + 3.], [-0.4, 18.], [13., 16.], 0.5);
                m.block("masonry", [-w * 0.5, w * 0.5], [0., 16.], [0., 13.]);
                m.soft("mantel", [-w * 0.5 - 3., w * 0.5 + 3.], [-32.6, 5.], [60., 64.], 0.5);
                let r = |a: f64, y: f64, z: f64| lift(&rect(-a, a, -32. + y, -y * 0.6), z);
                m.loft("masonry", &[r(w * 0.5, 0., 64.), r(w * 0.3, 5., 78.)], false);
            };
            match key {
                "fireplace-60" => {
                    hearth(m, 60., 36., 30., 1, 810);
                    stack(m, 34., [76., 104.]);
                }
                "fireplace-seats" => {
                    hearth(m, 60., 36., 28., 0, 811);
                    stack(m, 34., [76., 98.]);
                    for s in [-1., 1.] {
                        let x = |a: f64, b: f64| [(s * a).min(s * b), (s * a).max(s * b)];
                        m.block("masonry", x(30., 90.), [-20., -4.], [0., 16.]);
                        m.soft("hearth", x(30., 91.), [-21., -3.], [16., 18.], 0.5);
                        m.block("masonry", x(90., 104.), [-22., -2.], [0., 28.]);
                        m.soft("hearth", x(89., 105.), [-23., -1.], [28., 30.], 0.5);
                    }
                }
                "fireplace-linear" => {
                    m.block("masonry", [-42., 42.], [-20., 0.], [0., 20.]);
                    m.block("masonry", [-42., 42.], [-20., 0.], [40., 60.]);
                    for x in [[-42., -32.], [32., 42.]] {
                        m.block("masonry", x, [-20., 0.], [20., 40.]);
                    }
                    m.place(at(0., -9., 20.), 0., |m| linear_box(m, 63.8, 19.9, 16., [true, false, false, false], Bed::Stones, 812));
                    m.soft("hearth", [-44., 44.], [-22., 2.], [60., 63.], 0.4);
                    m.soft("hearth", [-42., 42.], [-0.4, 14.], [12., 15.], 0.4);
                }
                "fireplace-wood-boxes" => {
                    hearth(m, 54., 34., 28., 2, 813);
                    stack(m, 30., [76., 100.]);
                    for s in [-1., 1.] {
                        let x = |a: f64, b: f64| [(s * a).min(s * b), (s * a).max(s * b)];
                        m.block("masonry", x(27., 61.), [-26., -24.], [0., 30.]);
                        m.block("masonry", x(55., 61.), [-24., -2.], [0., 30.]);
                        m.block("masonry", x(27., 55.), [-24., -2.], [0., 4.]);
                        m.soft("hearth", x(27., 63.), [-27., -0.6], [30., 32.5], 0.4);
                        for r in 0..4 {
                            for k in 0..4 {
                                let p = at(s * (31.5 + k as f64 * 6. + (r % 2) as f64 * 2.6), -3., 7. + r as f64 * 5.2);
                                m.place(p, 0., |m| firewood(m, 20., 2.8, r * 7 + k));
                            }
                        }
                    }
                }
                "pizza-oven" | "pizza-oven-brick" => {
                    m.block("masonry", [-24., -18.], [-44., 0.], [0., 34.]);
                    m.block("masonry", [18., 24.], [-44., 0.], [0., 34.]);
                    m.block("masonry", [-18., 18.], [-44., -38.], [0., 34.]);
                    m.soft("hearth", [-26., 26.], [-46., 4.], [34., 37.], 0.5);
                    for r in 0..4 {
                        for k in 0..6 {
                            let p = at(-15. + k as f64 * 5.6 + (r % 2) as f64 * 1.4, -4., 2.8 + r as f64 * 4.9);
                            m.place(p, 0., |m| firewood(m, 18., 2.7, r * 7 + k));
                        }
                    }
                    let o = Opening { w: 26., h: 20., d: 18., ow: 17., oh: 12., sill: 0., arch: 1 };
                    m.place(at(0., 0., 37.), 0., |m| {
                        o.draw(m, "masonry", 14.);
                        m.block("embers", [-6., 6.], [-13., -8.], [0.4, 1.4]);
                        flames(m, at(0., -10.5, 1.2), 9., 3., 8.);
                        if key == "pizza-oven" {
                            let q: Vec<P2> = (0..=8)
                                .map(|k| {
                                    let (s, t) = (FRAC_PI_2 * k as f64 / 8.).sin_cos();
                                    [20. * t, 21. * s]
                                })
                                .collect();
                            m.lathe("masonry", [0., -24.5], &q, 28);
                        } else {
                            let q: Vec<P2> = [[-22., 0.], [22., 0.]]
                                .into_iter()
                                .chain((0..=16).map(|k| {
                                    let (s, t) = (PI * k as f64 / 16.).sin_cos();
                                    [22. * t, 8. + 18. * s]
                                }))
                                .collect();
                            m.face("masonry", &q, -44., -10.);
                        }
                        m.disc("pipe", at(0., -12., 16.), at(0., -12., 40.), 3.2);
                        m.lathe("pipe", [0., -12.], &[[5., 40.], [5.2, 40.6], [0.4, 43.]], 18);
                    });
                }
                "oven-fireplace" => {
                    hearth(m, 60., 36., 28., 0, 816);
                    stack(m, 34., [76., 100.]);
                    m.place(at(56., 0., 0.), 0., |m| {
                        m.block("masonry", [-26., 26.], [-32., 0.], [0., 36.]);
                        m.soft("hearth", [-26., 28.], [-33., 5.], [36., 39.], 0.4);
                        let o = Opening { w: 48., h: 26., d: 32., ow: 20., oh: 14., sill: 0., arch: 1 };
                        m.place(at(0., 0., 39.), 0., |m| {
                            o.draw(m, "masonry", 24.);
                            m.block("embers", [-7., 7.], [-22., -16.], [0.4, 1.6]);
                            flames(m, at(0., -19., 1.4), 11., 4., 9.);
                            m.soft("hearth", [-25.5, 25.5], [-33., 1.4], [26., 28.4], 0.4);
                        });
                    });
                }
                "chiminea-clay" => {
                    let n = 28;
                    // The belly is open at the front between two heights.
                    let rows = [(8., 9.), (11., 12.), (12.4, 17.), (11.8, 22.), (9.6, 26.)];
                    m.lathe("stove", [0., 0.], &[[7., 7.4], [8., 8.], [8., 9.2]], n);
                    let (a0, a1) = (FRAC_PI_2 + 0.7, FRAC_PI_2 + TAU - 0.7);
                    m.loft("stove", &rows.map(|(r, z)| lift(&strip([0., 0.], r - 1.2, r, a0, a1, 24), z)), false);
                    m.lathe("stove", [0., 0.], &[[9.8, 25.8], [8., 29.], [4.6, 33.], [4., 42.], [5.4, 45.], [5.6, 46.], [3.4, 46.], [3.2, 34.]], n);
                    embers(m, at(0., 0., 9.2), 14., 13.);
                    logs(m, at(0., 0., 9.9), 13., 9., 817);
                    flames(m, at(0., 1., 10.6), 10., 7., 12.);
                    for k in 0..3 {
                        let a = TAU * k as f64 / 3. + 0.5;
                        m.tube("mesh", &[at(11. * a.cos(), 11. * a.sin(), 0.), at(8. * a.cos(), 8. * a.sin(), 8.)], 0.5, 8);
                    }
                    let q: Vec<P3> = circle(0., 0., 8.3, 24).iter().map(|p| at(p[0], p[1], 8.)).collect();
                    m.hoop("mesh", &q, 0.45, 8);
                }
                _ => {
                    let o = Opening { w: 20., h: 24., d: 18., ow: 15., oh: 15., sill: 5., arch: 0 };
                    m.place(at(0., 9., 5.), 0., |m| {
                        o.draw(m, "stove", 16.);
                        o.fire(m, 16., 818);
                    });
                    let r = |a: f64, z: f64| lift(&rect(-a, a, -a * 0.9, a * 0.9), z);
                    m.loft("stove", &[r(10., 29.), r(4., 42.), r(4., 66.)], false);
                    m.block("stove", [-5.4, 5.4], [-5., 5.], [68., 68.6]);
                    for x in [-3.4, 3.4] {
                        for y in [-3., 3.] {
                            m.rod("stove", at(x, y, 65.8), at(x, y, 68.2), 0.3);
                        }
                    }
                    for x in [[-10., -8.6], [8.6, 10.]] {
                        m.block("stove", x, [-9., 9.], [0., 5.]);
                    }
                }
            }
        });
    }
}
