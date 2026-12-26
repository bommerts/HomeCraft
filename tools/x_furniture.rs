//! Original models for the furniture and interior object inventory.
//!
//! Every named entry has its own row in a table below, or its own drawing.
//! The tables hold nominal dimensions and construction choices picked from
//! the name and folder of the entry. They are not measurements of any
//! manufacturer's product, and pictures are new abstract compositions, not
//! copies of the named works. Entries that the inventory lists twice share
//! one design unless a second size or arrangement is given for them.
//!
//! Axes follow the parent module: x along the wall, y into the room, z up.
use super::super::inventory::{rows, Row};
use super::*;

type Fin = (&'static str, &'static str);
type Lay = (&'static str, f64, f64, f64, f64, f64);

const LIVING: &str = "Furniture/Living Room";
const DINING: &str = "Furniture/Dining";
const BEDROOM: &str = "Furniture/Bedroom";
const OFFICE: &str = "Furniture/Office";
const STORAGE: &str = "Furniture/Storage & Laundry";
const PATIO: &str = "Outdoor/Patio";
const DECOR: &str = "Decor/Accessories";
const KITCHEN: &str = "Decor/Kitchen Accessories";
const BATH: &str = "Decor/Bath Accessories";
const ART: &str = "Decor/Art";
const RUGS: &str = "Decor/Rugs";
const PLANTS: &str = "Decor/Plants";
const TECH: &str = "Electronics";

/// Finishes for parts that the parent module does not name.
const PARTS: &[Fin] = &[
    ("fabric", "fabric-linen"),
    ("frame", "wood-walnut"),
    ("cushion", "fabric-cream"),
    ("pillow", "fabric-white"),
    ("blanket", "fabric-gray"),
    ("rug", "fabric-cream"),
    ("mat", "paint-white"),
    ("canvas", "fabric-cream"),
    ("bottle", "fx-bottle"),
    ("label", "paint-ivory"),
    ("foil", "metal-gold"),
    ("liquid", "leather-brown"),
    ("pages", "furn-book-pages"),
    ("cover", "paint-navy"),
    ("cover2", "paint-burgundy"),
    ("cover3", "paint-sage"),
    ("board", "wood-maple"),
    ("dish", "ceramic-white"),
    ("jar", "glass-clear"),
    ("fill", "paint-cream"),
    ("pot", "tile-terracotta"),
    ("soil", "dirt"),
    ("stem", "bark-brown"),
    ("wicker", "wood-ash"),
    ("steel", "metal-stainless"),
    ("knob", "metal-brass"),
    ("black", "plastic-black"),
    ("skin", "paint-peach"),
    ("hair", "paint-chocolate"),
    ("shirt", "fabric-blue"),
    ("pants", "fabric-charcoal"),
    ("shoe", "leather-brown"),
    ("sole", "rubber-black"),
    ("fur", "paint-chocolate"),
    ("wax", "paint-ivory"),
    ("hanger", "wood-maple"),
    ("foam", "rubber-black"),
];

/// Adds a drawn model with finishes for the parts it really contains.
fn put(c: &mut Catalog, it: Item, fin: &[Fin], text: &str, draw: impl FnOnce(&mut Mesh)) {
    let mut m = Mesh::new();
    draw(&mut m);
    let mut use_fin: Vec<Fin> = Vec::new();
    for slot in &m.slots {
        let own = fin.iter().chain(PARTS).find(|f| f.0 == *slot);
        if let Some(f) = own {
            use_fin.push(*f);
        } else if !FINISHES.iter().any(|f| f.0 == *slot) {
            // Paint colors in pictures and rugs name their own material.
            use_fin.push((*slot, *slot));
        }
    }
    let it = it.paint(&use_fin).note(format!(
        "{text}. Original HomeCraft design with nominal dimensions"
    ));
    c.add(it, |out| *out = m);
}

/// The entry for a name. Repeated names take successive entries.
fn pick<T>(table: &'static [(&'static str, T)], name: &str, n: usize) -> Option<&'static T> {
    let all: Vec<&T> = table.iter().filter(|e| e.0 == name).map(|e| &e.1).collect();
    all.get(n).or(all.last()).copied()
}

pub(super) fn add(c: &mut Catalog<'_>, row: Row) {
    let n = rows()
        .filter(|r| r.kind == row.kind && r.name == row.name && r.index < row.index)
        .count();
    let done = seating(c, row, n)
        || tables(c, row, n)
        || storage(c, row, n)
        || bedroom(c, row, n)
        || pictures(c, row, n)
        || floor_covers(c, row, n)
        || counter_items(c, row, n)
        || potted(c, row, n)
        || clothing(c, row)
        || figures(c, row)
        || objects(c, row, n);
    assert!(
        done,
        "No furniture design for {} in {}",
        row.name, row.folder
    );
}

// Shared solids

/// A mirrored span in increasing order.
fn ord(x: P2) -> P2 {
    [x[0].min(x[1]), x[0].max(x[1])]
}
/// Block with eased edges on all sides.
fn pad(m: &mut Mesh, slot: &'static str, x: P2, y: P2, z: P2, r: f64) {
    let e = (r * 0.6)
        .min((z[1] - z[0]) * 0.35)
        .min((x[1] - x[0]) * 0.2)
        .min((y[1] - y[0]) * 0.2);
    let q = |i: f64, z: f64| {
        lift(
            &rounded(x[0] + i, x[1] - i, y[0] + i, y[1] - i, (r - i).max(0.02), 1),
            z,
        )
    };
    m.loft(
        slot,
        &[q(e, z[0]), q(0., z[0] + e), q(0., z[1] - e), q(e, z[1])],
        false,
    );
}
/// Filled cushion with a crowned face.
fn puff(m: &mut Mesh, slot: &'static str, x: P2, y: P2, z: P2, r: f64) {
    let (w, d, h) = (x[1] - x[0], y[1] - y[0], z[1] - z[0]);
    let q = |k: f64, z: f64| {
        lift(
            &rounded(x[0] + w * k, x[1] - w * k, y[0] + d * k, y[1] - d * k, r, 2),
            z,
        )
    };
    let rings = [
        q(0.04, z[0]),
        q(0., z[0] + h * 0.35),
        q(0., z[0] + h * 0.7),
        q(0.12, z[1]),
    ];
    m.loft(slot, &rings, false);
}
/// Pillow standing on edge, with pinched corners and a full middle.
fn pillow(m: &mut Mesh, slot: &'static str, o: P3, w: f64, h: f64, t: f64, turn: f64, lean: f64) {
    m.place(o, turn, |m| {
        m.tilt([0.; 3], -lean, |m| {
            sheet(m, slot, 5, 4, |u, v| {
                let (a, b) = (u * 2. - 1., v * 2. - 1.);
                let full = ((1. - a * a) * (1. - b * b)).max(0.).powf(0.45) * t * 0.5 + 0.12;
                let edge = 1. - 0.08 * (1. - (a * b).abs());
                let (x, z) = (a * w * 0.5 * edge, h * 0.5 + b * h * 0.5 * edge);
                (at(x, full, z), at(x, -full, z))
            });
        });
    });
}
/// Solid between two surfaces over a grid: the first is the outer face.
fn sheet(m: &mut Mesh, slot: &'static str, nu: usize, nv: usize, f: impl Fn(f64, f64) -> (P3, P3)) {
    let mut p = Vec::new();
    let mut back = Vec::new();
    for i in 0..=nu {
        for j in 0..=nv {
            let (a, b) = f(i as f64 / nu as f64, j as f64 / nv as f64);
            p.push(a);
            back.push(b);
        }
    }
    let k = p.len();
    p.extend(back);
    let id = |i: usize, j: usize| i * (nv + 1) + j;
    let mut t = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            let (a, b, c, d) = (id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1));
            t.extend([
                [a, b, c],
                [a, c, d],
                [a + k, c + k, b + k],
                [a + k, d + k, c + k],
            ]);
        }
    }
    let mut side = |a: usize, b: usize| t.extend([[b, a, a + k], [b, a + k, b + k]]);
    for i in 0..nu {
        side(id(i, 0), id(i + 1, 0));
        side(id(i + 1, nv), id(i, nv));
    }
    for j in 0..nv {
        side(id(nu, j), id(nu, j + 1));
        side(id(0, j + 1), id(0, j));
    }
    m.solid(slot, &p, &t);
}
fn bar6(m: &mut Mesh, slot: &'static str, a: P3, b: P3, r: f64) {
    m.tube(slot, &[a, b], r, 6);
}
/// Leg that narrows toward its lower end.
fn taper(m: &mut Mesh, slot: &'static str, top: P3, foot: P3, r: P2) {
    m.pipe(slot, &[top, foot], |i| r[i], 8, false);
}
/// Bent tube path with fewer segments than the parent's plumbing bends.
fn curve(path: &[P3], r: f64) -> Vec<P3> {
    let mut out = vec![path[0]];
    for w in path.windows(3) {
        let (u, v) = (sub(w[0], w[1]), sub(w[2], w[1]));
        let (a, b) = (dot(u, u).sqrt(), dot(v, v).sqrt());
        let t = r.min(a * 0.45).min(b * 0.45);
        for (s, k) in [(1., 0.), (0.27, 0.27), (0., 1.)] {
            out.push(std::array::from_fn(|i| {
                w[1][i] + u[i] / a * t * s + v[i] / b * t * k
            }));
        }
    }
    out.push(path[path.len() - 1]);
    out
}
fn loop_path(q: &[P2], z: f64) -> Vec<P3> {
    lift(q, z)
}
/// Upholstery button or nail head.
fn stud(m: &mut Mesh, slot: &'static str, p: P3, r: f64) {
    let q = [
        at(p[0] - r, p[1], p[2]),
        at(p[0], p[1], p[2] - r),
        at(p[0] + r, p[1], p[2]),
        at(p[0], p[1], p[2] + r),
        at(p[0], p[1] + r * 0.6, p[2]),
    ];
    m.solid(
        slot,
        &q,
        &[
            [0, 1, 4],
            [1, 2, 4],
            [2, 3, 4],
            [3, 0, 4],
            [0, 2, 1],
            [0, 3, 2],
        ],
    );
}
/// Tufted panel facing the room, with a dip at every button.
fn tufted(m: &mut Mesh, slot: &'static str, x: P2, y: P2, z: P2, cols: usize, rows: usize) {
    let (nu, nv) = (cols * 2, rows * 2);
    sheet(m, slot, nu, nv, |u, v| {
        let (i, j) = (
            (u * nu as f64).round() as usize,
            (v * nv as f64).round() as usize,
        );
        let deep = i % 2 == 1 && j % 2 == 1;
        let rim = i == 0 || i == nu || j == 0 || j == nv;
        let k = if deep {
            0.45
        } else if rim {
            0.6
        } else {
            1.
        };
        let (px, pz) = (lerp(x[0], x[1], u), lerp(z[0], z[1], v));
        (at(px, lerp(y[0], y[1], k), pz), at(px, y[0], pz))
    });
    for i in 0..cols {
        for j in 0..rows {
            let px = lerp(x[0], x[1], (i as f64 + 0.5) / cols as f64);
            let pz = lerp(z[0], z[1], (j as f64 + 0.5) / rows as f64);
            stud(m, slot, at(px, lerp(y[0], y[1], 0.44), pz), 0.55);
        }
    }
}
/// Panel with vertical rolls, extruded upward.
fn channels(m: &mut Mesh, slot: &'static str, x: P2, y: P2, z: P2, n: usize) {
    let mut q = vec![[x[1], y[0]], [x[0], y[0]]];
    for i in 0..n * 3 {
        let t = i as f64 / (n * 3) as f64;
        let k = [0.5, 1., 1.][i % 3];
        q.push([lerp(x[0], x[1], t + 0.001), lerp(y[0], y[1], k)]);
    }
    q.push([x[1], lerp(y[0], y[1], 0.5)]);
    m.prism(slot, &q, z[0], z[1]);
}
/// Seat outline with a round back and a straight front, inset by i.
fn bay(a: f64, c: f64, front: f64, e: f64, i: f64, z: f64) -> Vec<P3> {
    let mut q = vec![at(a - i, front - i, z)];
    q.extend((0..=10).map(|j| {
        let (t, k) = (PI * j as f64 / 10.).sin_cos();
        let f = ((k / (a - i)).abs().powf(e) + (t / (c - i)).abs().powf(e)).powf(-1. / e);
        at(f * k, c - f * t, z)
    }));
    q.push(at(-a + i, front - i, z));
    q
}
/// Continuous curved back that becomes the arms. It runs along the rear.
fn barrel(
    m: &mut Mesh,
    slot: &'static str,
    w: f64,
    d: f64,
    th: f64,
    z0: f64,
    side: f64,
    back: f64,
    e: f64,
) {
    let c = d * 0.56;
    let n = 12;
    let mut rings = Vec::new();
    let mut ring = |o: P2, i: P2, top: f64| {
        let mid = |k: f64| [lerp(o[0], i[0], k), lerp(o[1], i[1], k)];
        let (a, b) = (mid(0.25), mid(0.75));
        rings.push(vec![
            at(o[0], o[1], z0),
            at(o[0], o[1], top - th * 0.3),
            at(a[0], a[1], top),
            at(b[0], b[1], top),
            at(i[0], i[1], top - th * 0.3),
            at(i[0], i[1], z0),
        ]);
    };
    let a = w * 0.5;
    ring([a, d], [a - th, d], side);
    for i in 0..=n {
        let (s, k) = (PI * i as f64 / n as f64).sin_cos();
        let r = |u: f64, v: f64| {
            let f = ((k / u).abs().powf(e) + (s / v).abs().powf(e)).powf(-1. / e);
            [f * k, c - f * s]
        };
        ring(r(a, c), r(a - th, c - th), lerp(side, back, s.powf(1.6)));
    }
    ring([-a, d], [-a + th, d], side);
    m.loft(slot, &rings, false);
}
/// Round or polygonal turning with few sides.
fn turned(m: &mut Mesh, slot: &'static str, c: P2, q: &[P2]) {
    m.lathe(slot, c, q, 12);
}

// Supports

#[derive(Clone, Copy, PartialEq)]
enum Leg {
    Taper,
    Splay,
    Block,
    Turned,
    Sled,
    Plinth,
    Hairpin,
    Caster,
    Skirt,
    Bun,
    Cross,
}
fn legs(m: &mut Mesh, kind: Leg, x: P2, y: P2, h: f64) {
    let s = "frame";
    let corners = [
        [x[0], y[0], -1., -1.],
        [x[1], y[0], 1., -1.],
        [x[0], y[1], -1., 1.],
        [x[1], y[1], 1., 1.],
    ];
    match kind {
        Leg::Plinth => {
            return m.block(
                s,
                [x[0] + 0.6, x[1] - 0.6],
                [y[0] + 0.6, y[1] - 1.],
                [0., h],
            )
        }
        Leg::Skirt => return m.block("fabric", x, y, [0.15, h]),
        Leg::Sled => {
            for px in [x[0] + 1.2, x[1] - 1.2] {
                m.block(s, [px - 0.45, px + 0.45], [y[0] + 1., y[1] - 1.], [0., 0.9]);
                for py in [y[0] + 1.45, y[1] - 1.45] {
                    m.block(s, [px - 0.45, px + 0.45], [py - 0.45, py + 0.45], [0.8, h]);
                }
            }
            return;
        }
        Leg::Cross => {
            let (a, b) = (y[0] + 1., y[1] - 1.);
            for px in [x[0] + 3., x[1] - 3.] {
                bar6(m, s, at(px, a, 0.7), at(px, b, h), 0.8);
                bar6(m, s, at(px, b, 0.7), at(px, a, h), 0.8);
            }
            let c = (a + b) * 0.5;
            bar6(
                m,
                s,
                at(x[0] + 3., c, h * 0.5),
                at(x[1] - 3., c, h * 0.5),
                0.6,
            );
            return;
        }
        _ => (),
    }
    for [cx, cy, sx, sy] in corners {
        let p = [cx - sx * 2.2, cy - sy * 2.2];
        match kind {
            Leg::Taper => taper(m, s, at(p[0], p[1], h), at(p[0], p[1], 0.), [1.15, 0.65]),
            Leg::Splay => taper(
                m,
                s,
                at(p[0] - sx * h * 0.1, p[1] - sy * h * 0.1, h),
                at(p[0] + sx * 1.4, p[1] + sy * 1.4, 0.),
                [1.1, 0.6],
            ),
            Leg::Block => m.block(
                s,
                [p[0] - 1.1, p[0] + 1.1],
                [p[1] - 1.1, p[1] + 1.1],
                [0., h],
            ),
            Leg::Bun => m.lathe(
                s,
                p,
                &[[1., 0.], [1.9, h * 0.35], [1.8, h * 0.65], [1., h]],
                10,
            ),
            Leg::Turned => {
                let q = [
                    [0.7, 0.],
                    [0.9, h * 0.12],
                    [0.7, h * 0.2],
                    [1.2, h * 0.62],
                    [0.8, h * 0.72],
                    [1.3, h * 0.78],
                    [1.3, h],
                ];
                m.lathe(s, p, &q, 8);
            }
            Leg::Hairpin => {
                for k in [-1.6, 1.6] {
                    bar6(
                        m,
                        s,
                        at(p[0] + k, p[1], h),
                        at(p[0] + sx * 0.8, p[1] + sy * 0.8, 0.2),
                        0.24,
                    );
                }
            }
            _ => {
                m.lathe(s, p, &[[0.5, 1.6], [0.5, h]], 8);
                m.tube(
                    "black",
                    &[at(p[0] - 0.5, p[1], 1.), at(p[0] + 0.5, p[1], 1.)],
                    1.,
                    10,
                );
            }
        }
    }
}

// Sofas

#[derive(Clone, Copy, PartialEq)]
enum Arm {
    No,
    Track,
    Rolled,
    Slope,
    Flare,
    Pillow,
    Wood,
    Shelter,
    Round,
}
#[derive(Clone, Copy)]
enum Back {
    Cushions(usize),
    Tight,
    Tuft(usize, usize),
    Channels(usize),
    Camel(f64),
    Loose(usize),
    Curved,
    Frame(usize),
    Tiers(usize),
}
/// Extra seating. The side is -1 or 1 and the second value is total depth.
#[derive(Clone, Copy)]
enum Plan {
    Straight,
    Chaise(f64, f64),
    Corner(f64, f64),
    Both(f64),
}
#[derive(Clone, Copy, PartialEq)]
enum Trim {
    Plain,
    Welt,
    Nails,
    Fringe,
    Blanket,
    Slip,
    Bolster,
    Cord,
}
#[derive(Clone, Copy)]
struct Sofa {
    w: f64,
    d: f64,
    h: f64,
    seat: f64,
    arm: Arm,
    aw: f64,
    ah: f64,
    n: usize,
    back: Back,
    leg: Leg,
    lh: f64,
    plan: Plan,
    pillows: usize,
    trim: Trim,
    fab: &'static str,
    wood: &'static str,
}
const S: Sofa = Sofa {
    w: 84.,
    d: 37.,
    h: 33.,
    seat: 18.,
    arm: Arm::Track,
    aw: 5.,
    ah: 24.,
    n: 3,
    back: Back::Cushions(3),
    leg: Leg::Taper,
    lh: 5.,
    plan: Plan::Straight,
    pillows: 0,
    trim: Trim::Plain,
    fab: "fabric-linen",
    wood: "wood-walnut",
};

/// Seat cushions between two x positions, running to a front edge.
fn seats(m: &mut Mesh, x: P2, y: P2, z: P2, n: usize) {
    for i in 0..n {
        let a = lerp(x[0], x[1], i as f64 / n as f64);
        let b = lerp(x[0], x[1], (i + 1) as f64 / n as f64);
        puff(m, "fabric", [a + 0.12, b - 0.12], y, z, 1.6);
    }
}
fn sofa(m: &mut Mesh, s: &Sofa) {
    let a = s.w * 0.5;
    let ct = if s.n == 0 { 0. } else { 5.5 };
    let deck = s.seat - ct;
    let wing = |k: f64| match s.plan {
        Plan::Corner(side, _) => side == k,
        Plan::Both(_) => true,
        _ => false,
    };
    let open = |k: f64| {
        if s.arm == Arm::No || wing(k) {
            0.
        } else {
            s.aw
        }
    };
    let (l, r) = (-a + open(-1.), a - open(1.));
    let curved = matches!(s.back, Back::Curved);
    // Deck, or a seat without loose cushions.
    if s.arm == Arm::Wood || s.arm == Arm::No {
        pad(
            m,
            "fabric",
            [-a + open(-1.) * 0.6, a - open(1.) * 0.6],
            [1., s.d - 1.],
            [s.lh, deck],
            1.,
        );
    } else if curved {
        let q = |i: f64, z: f64| bay(a, s.d * 0.56, s.d, 2.6, i, z);
        m.loft(
            "fabric",
            &[q(0.8, s.lh), q(0.3, s.lh + 1.), q(0.3, deck)],
            false,
        );
    } else {
        pad(
            m,
            "fabric",
            [-a + 0.3, a - 0.3],
            [0.5, s.d - 0.8],
            [s.lh, deck],
            1.2,
        );
    }
    let bh = s.h - s.seat;
    // Front edge of the back, where seat cushions begin.
    let mut front = 9.;
    match s.back {
        Back::Cushions(n) | Back::Loose(n) => {
            pad(
                m,
                "fabric",
                [l - 0.4, r + 0.4],
                [0., 5.],
                [s.lh, s.h - 2.5],
                1.6,
            );
            let loose = matches!(s.back, Back::Loose(_));
            for i in 0..n {
                let k = (r - l) / n as f64;
                let c = l + k * (i as f64 + 0.5);
                if loose {
                    let turn = if i % 2 == 0 { 0.05 } else { -0.06 };
                    pillow(
                        m,
                        "fabric",
                        at(c, 8.4, s.seat - 0.8),
                        k * 1.03,
                        bh + 1.6,
                        8.,
                        turn,
                        0.2,
                    );
                } else {
                    m.tilt(at(c, 5., s.seat - 0.2), -0.13, |m| {
                        // The crowned face of the cushion looks forward.
                        m.tilt([0.; 3], FRAC_PI_2, |m| {
                            puff(
                                m,
                                "fabric",
                                [-k * 0.5 + 0.15, k * 0.5 - 0.15],
                                [-bh, 0.],
                                [0., 6.],
                                1.8,
                            );
                        });
                    });
                }
            }
            front = 8.;
        }
        Back::Tight => {
            let q = [
                [0., s.lh],
                [8., s.lh],
                [8.5, s.seat],
                [5.6, s.h - 1.],
                [4.4, s.h],
                [1., s.h],
                [0., s.h - 1.],
            ];
            m.run("fabric", &q, l - 0.3, r + 0.3);
        }
        Back::Tuft(cols, rows) => {
            pad(m, "fabric", [l - 0.3, r + 0.3], [0., 5.], [s.lh, s.h], 1.4);
            tufted(
                m,
                "fabric",
                [l, r],
                [4., 8.5],
                [s.seat - 1.5, s.h - 0.6],
                cols,
                rows,
            );
        }
        Back::Channels(n) => {
            pad(
                m,
                "fabric",
                [l - 0.3, r + 0.3],
                [0., 4.],
                [s.lh, s.h - 0.8],
                1.2,
            );
            channels(m, "fabric", [l, r], [3., 8.], [s.seat - 1., s.h], n);
        }
        Back::Camel(rise) => {
            let mut q = vec![[l - 0.3, s.lh], [r + 0.3, s.lh]];
            q.extend((0..=12).map(|i| {
                let t = 1. - i as f64 / 6.;
                let hump = (0.5 + 0.5 * (t * PI).cos()).powf(1.2);
                [t * (r - l) * 0.5 + (l + r) * 0.5, s.h - rise + rise * hump]
            }));
            m.face("fabric", &q, 0., 6.5);
            front = 7.;
        }
        Back::Curved => {
            barrel(m, "fabric", s.w, s.d, s.aw.max(4.), s.lh, s.ah, s.h, 2.6);
            front = s.aw.max(4.) + 1.;
        }
        Back::Frame(n) => {
            for z in [s.h - 2., s.seat - 1.] {
                m.block("frame", [l, r], [0.6, 2.], [z, z + 2.]);
            }
            for i in 0..=8 {
                let x = lerp(l + 0.8, r - 0.8, i as f64 / 8.);
                m.block(
                    "frame",
                    [x - 0.5, x + 0.5],
                    [0.8, 1.8],
                    [s.seat + 0.8, s.h - 1.8],
                );
            }
            for i in 0..n {
                let k = (r - l) / n as f64;
                let c = l + k * (i as f64 + 0.5);
                pillow(
                    m,
                    "fabric",
                    at(c, 5.6, s.seat - 0.4),
                    k * 1.02,
                    bh,
                    7.,
                    0.,
                    0.14,
                );
            }
            front = 7.5;
        }
        Back::Tiers(n) => {
            for i in 0..n {
                let z = lerp(s.lh, s.h, i as f64 / n as f64);
                let y = 8. - i as f64 * 0.9;
                pad(
                    m,
                    "fabric",
                    [l - 0.4, r + 0.4],
                    [0., y],
                    [z, z + (s.h - s.lh) / n as f64],
                    2.,
                );
            }
        }
    }
    let wide = if curved {
        [-a + s.aw.max(4.) + 0.2, a - s.aw.max(4.) - 0.2]
    } else {
        [l, r]
    };
    let (mut x0, mut x1) = (wide[0], wide[1]);
    // Sections that run into the room.
    let z = [deck - 0.1, s.seat];
    match s.plan {
        Plan::Chaise(side, len) => {
            let k = (r - l) / s.n.max(1) as f64;
            let x = if side < 0. { [l, l + k] } else { [r - k, r] };
            if side < 0. {
                x0 += k
            } else {
                x1 -= k
            }
            let o = if side < 0. {
                [-a + 0.3, x[1]]
            } else {
                [x[0], a - 0.3]
            };
            pad(m, "fabric", o, [s.d - 3., len - 0.8], [s.lh, deck], 1.2);
            seats(m, x, [front, len - 0.4], z, 1);
            seats(m, [x0, x1], [front, s.d - 0.4], z, s.n.max(2) - 1);
            legs(m, s.leg, o, [s.d, len - 0.8], s.lh);
        }
        Plan::Corner(..) | Plan::Both(_) => {
            seats(m, [x0, x1], [front, s.d - 0.4], z, s.n);
            let len = match s.plan {
                Plan::Corner(_, len) | Plan::Both(len) => len,
                _ => s.d,
            };
            for k in [-1., 1.] {
                if !wing(k) {
                    continue;
                }
                // Drawn for the right side, then mirrored by signed spans.
                let span = |p: f64, q: f64| {
                    if k > 0. {
                        [a - q, a - p]
                    } else {
                        [-a + p, -a + q]
                    }
                };
                let end = len - s.aw;
                pad(
                    m,
                    "fabric",
                    span(0.3, s.d - 1.),
                    [s.d - 2., end],
                    [s.lh, deck],
                    1.2,
                );
                pad(
                    m,
                    "fabric",
                    span(0., 5.),
                    [2., end + 0.5],
                    [s.lh, s.h - 2.5],
                    1.6,
                );
                let count = ((end - s.d) / 24.).round().max(1.) as usize;
                for i in 0..count {
                    let y = [
                        lerp(s.d, end, i as f64 / count as f64) + 0.12,
                        lerp(s.d, end, (i + 1) as f64 / count as f64) - 0.12,
                    ];
                    puff(m, "fabric", span(front, s.d - 0.4), y, z, 1.6);
                    let turn = k * FRAC_PI_2;
                    let x = k * (a - 8.2);
                    pillow(
                        m,
                        "fabric",
                        at(x, (y[0] + y[1]) * 0.5, s.seat - 0.4),
                        y[1] - y[0],
                        bh,
                        7.,
                        turn,
                        0.16,
                    );
                }
                pad(
                    m,
                    "fabric",
                    span(0., s.d - 0.6),
                    [end, len],
                    [s.lh, s.ah],
                    1.6,
                );
                legs(m, s.leg, span(0.3, s.d - 1.), [s.d, len], s.lh);
            }
        }
        Plan::Straight => {
            if s.n > 0 {
                seats(m, [x0, x1], [front, s.d - 0.4], z, s.n);
            }
        }
    }
    for k in [-1., 1.] {
        if s.arm == Arm::No || wing(k) || curved {
            continue;
        }
        let c = k * (a - s.aw * 0.5);
        let x = [c - s.aw * 0.5, c + s.aw * 0.5];
        match s.arm {
            Arm::Track => pad(m, "fabric", x, [0., s.d], [s.lh, s.ah], 0.9),
            Arm::Shelter => pad(m, "fabric", x, [0., s.d - 1.], [s.lh, s.h], 1.8),
            Arm::Pillow => pad(m, "fabric", x, [0., s.d], [s.lh, s.ah], s.aw * 0.48),
            Arm::Round => pad(m, "fabric", x, [0., s.d - 2.], [s.lh, s.ah], s.aw * 0.7),
            Arm::Rolled => {
                let t = s.aw * 0.5;
                let mut q = vec![
                    [c - k * t * 0.2 - t * 0.62, s.lh],
                    [c - k * t * 0.2 + t * 0.62, s.lh],
                ];
                q.extend((0..=8).map(|i| {
                    let v = -0.6 + (PI + 1.2) * i as f64 / 8.;
                    [c + t * v.cos(), s.ah - t + t * v.sin()]
                }));
                m.face("fabric", &q, 0., s.d - 1.5);
                m.tube(
                    "fabric",
                    &[at(c, s.d - 1.6, s.ah - t), at(c, s.d - 1., s.ah - t)],
                    t * 0.7,
                    10,
                );
            }
            Arm::Slope => {
                let q = [
                    [0., s.lh],
                    [s.d, s.lh],
                    [s.d, s.ah - 3.],
                    [s.d - 2., s.ah - 2.],
                    [10., s.ah + 2.],
                    [4., s.h - 1.],
                    [0., s.h - 1.],
                ];
                m.run("fabric", &q, x[0], x[1]);
            }
            Arm::Flare => {
                let i = a - s.aw;
                let q = [
                    [k * i, s.lh],
                    [k * (a - 2.), s.lh],
                    [k * a, s.ah - 1.],
                    [k * (a - 1.), s.ah],
                    [k * (i + 1.4), s.ah],
                    [k * i, s.ah - 2.],
                ];
                m.face("fabric", &q, 0., s.d - 1.);
            }
            _ => {
                let t = c + k * (s.aw * 0.5 - 1.);
                for y in [2., s.d - 2.2] {
                    m.block(
                        "frame",
                        [t - 0.9, t + 0.9],
                        [y - 0.9, y + 0.9],
                        [0., s.ah - 0.9],
                    );
                }
                pad(
                    m,
                    "frame",
                    [t - 1.5, t + 1.5],
                    [0., s.d],
                    [s.ah - 1., s.ah],
                    0.5,
                );
                m.block(
                    "frame",
                    [t - 0.6, t + 0.6],
                    [2., s.d - 2.],
                    [s.lh, s.lh + 2.],
                );
            }
        }
    }
    if curved && s.leg == Leg::Plinth {
        let q = |z: f64| bay(a, s.d * 0.56, s.d, 2.6, 1.2, z);
        m.loft("frame", &[q(0.), q(s.lh + 0.1)], false);
    } else if s.arm != Arm::Wood {
        let y = if matches!(s.plan, Plan::Straight) {
            [0.6, s.d - 1.]
        } else {
            [0.6, s.d - 4.]
        };
        legs(m, s.leg, [-a + 0.4, a - 0.4], y, s.lh);
        if s.w > 90. && matches!(s.leg, Leg::Taper | Leg::Splay | Leg::Block | Leg::Bun) {
            m.block(
                "frame",
                [-0.9, 0.9],
                [s.d * 0.5, s.d * 0.5 + 1.8],
                [0., s.lh],
            );
        }
    }
    for i in 0..s.pillows {
        let k = if i % 2 == 0 { -1. } else { 1. };
        let x = k * ((x1 - x0) * 0.5 - if curved { 17. } else { 8. } - (i / 2) as f64 * 11.)
            + (x0 + x1) * 0.5;
        let size = 17. - (i / 2) as f64 * 1.5;
        pillow(
            m,
            "pillow",
            at(x, 14.5 + (i / 2) as f64 * 2., s.seat - 0.3),
            size,
            size,
            5.5,
            -k * 0.35,
            0.3,
        );
    }
    let edge = s.d - 0.6;
    match s.trim {
        Trim::Welt | Trim::Cord => {
            let r = if s.trim == Trim::Cord { 0.32 } else { 0.2 };
            for z in [s.lh + 0.4, deck - 0.3] {
                bar6(m, "accent", at(-a + 0.8, edge, z), at(a - 0.8, edge, z), r);
            }
            if s.trim == Trim::Cord {
                bar6(m, "accent", at(l, 5., s.h - 0.6), at(r, 5., s.h - 0.6), r);
            }
        }
        Trim::Nails => {
            let n = (s.w / 5.) as usize;
            for i in 0..=n {
                let x = lerp(-a + 1.2, a - 1.2, i as f64 / n as f64);
                stud(m, "accent", at(x, s.d - 0.85, s.lh + 1.2), 0.4);
            }
        }
        Trim::Fringe => {
            let n = (s.w / 2.2) as usize;
            for i in 0..n {
                let x = lerp(-a + 0.8, a - 1.8, i as f64 / (n - 1) as f64);
                m.block(
                    "accent",
                    [x, x + 1.],
                    [s.d - 1.2, s.d - 0.4],
                    [0.2, s.lh + 2.],
                );
            }
        }
        Trim::Blanket => {
            let x = lerp(x0, x1, 0.72);
            throw_over(m, [x - 9., x + 9.], s, front);
        }
        Trim::Slip => {
            for k in [-1., 1.] {
                for y in [s.d - 0.7] {
                    m.block(
                        "fabric",
                        [k * (a - 2.) - 1., k * (a - 2.) + 1.],
                        [y, y + 0.7],
                        [0.3, s.lh + 5.],
                    );
                }
            }
            m.block("fabric", [-0.8, 0.8], [s.d - 0.7, s.d], [0.3, s.lh + 5.]);
        }
        Trim::Bolster => {
            for k in [-1., 1.] {
                let x = if k < 0. { x0 + 3.4 } else { x1 - 3.4 };
                m.tube(
                    "pillow",
                    &[at(x, 9.5, s.seat + 3.2), at(x, s.d - 5., s.seat + 3.2)],
                    3.3,
                    10,
                );
            }
        }
        Trim::Plain => (),
    }
}
/// Blanket laid over the back and seat of a sofa.
fn throw_over(m: &mut Mesh, x: P2, s: &Sofa, front: f64) {
    let q = [
        [-0.4, s.h - 12.],
        [-0.4, s.h + 0.3],
        [6.5, s.h + 0.3],
        [front + 6.6, s.seat + 0.6],
        [s.d + 0.3, s.seat + 0.5],
        [s.d + 0.4, s.seat - 7.],
    ];
    sheet(m, "blanket", 4, 10, |u, v| {
        let k = v * 5.;
        let i = (k as usize).min(4);
        let t = k - i as f64;
        let wave = (u * PI * 3.).sin() * 0.25;
        let (y, z) = (lerp(q[i][0], q[i + 1][0], t), lerp(q[i][1], q[i + 1][1], t));
        let px = lerp(x[0], x[1], u) + (v - 0.5) * 3.;
        (
            at(px, y + 0.35 + wave, z + 0.35 + wave),
            at(px, y - 0.1, z - 0.1),
        )
    });
}

// Chairs and stools

#[derive(Clone, Copy, PartialEq)]
enum Seat {
    Pad,
    Round,
    Saddle,
    Wood,
    Slats(usize),
    Cane,
    Tractor,
    Bench,
}
#[derive(Clone, Copy, PartialEq)]
enum Rest {
    No,
    Pad,
    Slats(usize),
    Rungs(usize),
    Shell,
    Barrel,
    Wing,
    Cane,
    Cross,
    Hoop,
    Tuft(usize, usize),
    Channels(usize),
    Medallion,
    Split,
    Arch(usize),
    Low,
    Puffy,
    Bucket,
}
#[derive(Clone, Copy, PartialEq)]
enum Base {
    Legs(Leg),
    Cantilever,
    Pedestal,
    Trumpet,
    Star,
    Swivel,
    Rocker,
    Tripod,
    Drum,
    Panels,
    Screw,
    Column,
}
#[derive(Clone, Copy, PartialEq)]
enum Hand {
    No,
    Open,
    Loop,
    Padded,
    Panel,
    Rolled,
}
#[derive(Clone, Copy)]
struct Chair {
    w: f64,
    d: f64,
    sh: f64,
    h: f64,
    t: f64,
    seat: Seat,
    rest: Rest,
    base: Base,
    hand: Hand,
    foot: f64,
    lean: f64,
    fab: &'static str,
    wood: &'static str,
}
const C: Chair = Chair {
    w: 19.,
    d: 21.,
    sh: 18.,
    h: 33.,
    t: 2.5,
    seat: Seat::Pad,
    rest: Rest::Pad,
    base: Base::Legs(Leg::Taper),
    hand: Hand::No,
    foot: 0.,
    lean: 0.14,
    fab: "fabric-linen",
    wood: "wood-walnut",
};
/// Counter stool without a back.
const K: Chair = Chair {
    w: 16.,
    d: 14.,
    sh: 26.,
    h: 26.,
    t: 2.,
    rest: Rest::No,
    foot: 9.,
    ..C
};
/// Upholstered lounge chair.
const L: Chair = Chair {
    w: 30.,
    d: 32.,
    sh: 17.,
    h: 32.,
    t: 6.,
    hand: Hand::Padded,
    lean: 0.22,
    ..C
};
/// Desk chair on casters.
const O: Chair = Chair {
    w: 24.,
    d: 24.,
    sh: 19.,
    h: 40.,
    t: 3.5,
    base: Base::Star,
    hand: Hand::Loop,
    lean: 0.12,
    fab: "leather-black",
    wood: "metal-chrome",
    ..C
};

fn star_base(m: &mut Mesh, c: P2, r: f64, h: f64, arms: usize) {
    for i in 0..arms {
        let (s, k) = (TAU * i as f64 / arms as f64 + FRAC_PI_2).sin_cos();
        let p = [c[0] + r * k, c[1] + r * s];
        taper(
            m,
            "frame",
            at(c[0], c[1], 4.2),
            at(p[0], p[1], 2.8),
            [1.3, 0.7],
        );
        m.tube(
            "black",
            &[
                at(p[0] - 0.8 * s, p[1] + 0.8 * k, 1.1),
                at(p[0] + 0.8 * s, p[1] - 0.8 * k, 1.1),
            ],
            1.1,
            10,
        );
        bar6(m, "black", at(p[0], p[1], 1.2), at(p[0], p[1], 2.8), 0.35);
    }
    m.lathe(
        "frame",
        c,
        &[
            [1.6, 3.],
            [1.6, 5.],
            [1.1, 5.4],
            [1.1, h * 0.7],
            [0.7, h * 0.7],
            [0.7, h],
        ],
        10,
    );
}
fn chair(m: &mut Mesh, c: &Chair) {
    let a = c.w * 0.5;
    let under = c.sh - c.t;
    let hand = if matches!(c.hand, Hand::Padded | Hand::Panel | Hand::Rolled) {
        (c.w * 0.13).max(2.)
    } else {
        0.
    };
    let i = a - hand;
    let barrel_back = matches!(c.rest, Rest::Barrel | Rest::Bucket);
    // Center, roundness and thickness of a curved back.
    let round = if c.rest == Rest::Bucket {
        (c.d * 0.8 * 0.56, 2., 2.)
    } else {
        (c.d * 0.94 * 0.56, 2.3, (c.w * 0.12).clamp(1.6, 5.))
    };
    // Seat
    match c.seat {
        Seat::Pad | Seat::Bench => {
            let x = [-i + 0.2, i - 0.2];
            let y = [1., c.d];
            if barrel_back {
                // Deck and cushion follow the round back.
                let (cy, e, th) = round;
                let q = |i: f64, z: f64| bay(a, cy, c.d, e, i, z);
                let g = th * 0.7;
                if c.t > 4.5 {
                    m.loft(
                        "fabric",
                        &[q(1., under - 3.), q(0.4, under - 2.), q(0.4, under + 0.6)],
                        false,
                    );
                } else {
                    m.loft("frame", &[q(1.4, under - 1.), q(1.4, under + 0.1)], false);
                }
                m.loft(
                    "fabric",
                    &[
                        q(g + 0.3, under + 0.05),
                        q(g, under + c.t * 0.35),
                        q(g, under + c.t * 0.7),
                        q(g + 2., c.sh),
                    ],
                    false,
                );
            } else if c.t > 4.5 {
                pad(
                    m,
                    "fabric",
                    [-a + 0.4, a - 0.4],
                    [0.8, c.d - 1.],
                    [under - 3., under + 0.6],
                    1.2,
                );
                puff(m, "fabric", x, y, [under + 0.4, c.sh], 2.);
            } else {
                puff(m, "fabric", x, y, [under, c.sh], 1.8);
                m.block(
                    "frame",
                    [-i + 1., i - 1.],
                    [2., c.d - 1.2],
                    [under - 1., under + 0.1],
                );
            }
        }
        Seat::Round => {
            let r = i.min(c.d * 0.5);
            let y = c.d * 0.5;
            m.lathe(
                "fabric",
                [0., y],
                &[
                    [r * 0.9, under],
                    [r, under + c.t * 0.35],
                    [r, under + c.t * 0.7],
                    [r * 0.8, c.sh],
                ],
                18,
            );
            m.lathe(
                "frame",
                [0., y],
                &[
                    [r * 0.86, under - 0.8],
                    [r * 0.92, under - 0.7],
                    [r * 0.92, under + 0.1],
                ],
                18,
            );
        }
        Seat::Wood => pad(m, "frame", [-i, i], [0.5, c.d], [under, c.sh], 1.4),
        Seat::Saddle | Seat::Tractor => {
            let deep = if c.seat == Seat::Tractor { 1.5 } else { 0.9 };
            sheet(
                m,
                if c.seat == Seat::Tractor {
                    "frame"
                } else {
                    "fabric"
                },
                6,
                4,
                |u, v| {
                    let (s, t) = (u * 2. - 1., v * 2. - 1.);
                    let cut = 1. - 0.18 * t.abs().powi(3);
                    let z = c.sh - deep * (1. - s * s) - 0.35 * t.max(0.).powi(2);
                    let p = [s * i * cut, c.d * 0.5 + t * c.d * 0.5 * (1. - 0.12 * s * s)];
                    (at(p[0], p[1], z), at(p[0] * 0.96, p[1], under - deep))
                },
            );
        }
        Seat::Slats(n) => {
            for k in 0..n {
                let y = lerp(0.6, c.d, k as f64 / n as f64);
                m.block(
                    "frame",
                    [-i, i],
                    [y, y + (c.d - 0.6) / n as f64 - 0.45],
                    [c.sh - 0.8, c.sh],
                );
            }
            for x in [-i + 1.2, i - 1.2] {
                m.block(
                    "frame",
                    [x - 0.6, x + 0.6],
                    [0.8, c.d - 0.6],
                    [under - 1., c.sh - 0.7],
                );
            }
        }
        Seat::Cane => woven(m, [-i, i], [1., c.d], under, c.sh),
    }
    // Back
    let bh = c.h - c.sh;
    if c.rest == Rest::Barrel {
        let side = c.sh + bh * 0.45;
        barrel(
            m,
            "fabric",
            c.w,
            c.d * 0.94,
            (c.w * 0.12).clamp(1.6, 5.),
            under - 2.,
            side,
            c.h,
            2.3,
        );
    } else if c.rest == Rest::Bucket {
        barrel(
            m,
            "fabric",
            c.w,
            c.d * 0.8,
            2.,
            under - 0.5,
            c.sh + 1.5,
            c.h,
            2.,
        );
    } else if c.rest != Rest::No {
        m.tilt(at(0., 1.6, c.sh - 0.4), -c.lean, |m| {
            rest(m, c, i, bh + 0.4)
        });
    }
    // Arms
    let ah = (c.sh + 8.).min(c.h);
    for k in [-1., 1.] {
        if barrel_back {
            break;
        }
        let x = k * (a - 0.7);
        match c.hand {
            Hand::No => (),
            Hand::Open => {
                let y = if c.base == Base::Rocker { 3. } else { 2. };
                pad(
                    m,
                    "frame",
                    [x - 1.1, x + 1.1],
                    [0., c.d - 2.],
                    [ah - 0.9, ah],
                    0.6,
                );
                bar6(
                    m,
                    "frame",
                    at(x, c.d - 4., ah - 0.6),
                    at(x, c.d - 3., under - 0.8),
                    0.65,
                );
                bar6(m, "frame", at(x, y, ah - 0.6), at(x, y, under - 0.8), 0.65);
            }
            Hand::Loop => {
                let q = [
                    at(x, 5., under + 0.4),
                    at(x, 3.5, ah),
                    at(x, c.d - 6., ah),
                    at(x, c.d - 7., under + 0.4),
                ];
                m.tube("frame", &curve(&q, 2.5), 0.55, 6);
                m.block(
                    "black",
                    [x - 0.9, x + 0.9],
                    [5.5, c.d - 7.5],
                    [ah + 0.2, ah + 1.1],
                );
                m.block(
                    "frame",
                    [x.min(k * (i - 2.)), x.max(k * (i - 2.))],
                    [5., c.d - 7.],
                    [under - 0.3, under + 0.6],
                );
            }
            Hand::Padded => pad(
                m,
                "fabric",
                [(k * i).min(k * a), (k * i).max(k * a)],
                [0.4, c.d - 0.6],
                [under - 3., ah],
                hand * 0.45,
            ),
            Hand::Panel => m.block(
                "frame",
                [(k * (a - 1.4)).min(k * a), (k * (a - 1.4)).max(k * a)],
                [0., c.d],
                [0., ah],
            ),
            Hand::Rolled => {
                let x = k * (a - hand * 0.5);
                pad(
                    m,
                    "fabric",
                    [x - hand * 0.4, x + hand * 0.4],
                    [0.4, c.d - 1.6],
                    [under - 3., ah - hand * 0.5],
                    0.7,
                );
                m.tube(
                    "fabric",
                    &[
                        at(x, 0.4, ah - hand * 0.5),
                        at(x, c.d - 1., ah - hand * 0.5),
                    ],
                    hand * 0.5,
                    10,
                );
            }
        }
    }
    // Base
    let top = if c.t > 4.5 { under - 2.9 } else { under - 0.6 };
    let mid = [0., c.d * 0.5];
    // Rear legs move in to stay under a round back.
    let (e, back) = if barrel_back {
        (a * 0.2, c.d * 0.22)
    } else {
        (0.4, 0.4)
    };
    let (x, y) = ([-a + e, a - e], [back, c.d - 0.4]);
    let metal = c.wood.starts_with("metal");
    match c.base {
        Base::Legs(Leg::Sled) if metal => {
            for s in [-1., 1.] {
                let x = s * (a - 0.6 - e);
                let q = [
                    at(x, c.d - 3., top),
                    at(x, c.d - 1.2, 0.5),
                    at(x, back + 0.8, 0.5),
                    at(x, back + 2.6, top),
                ];
                m.tube("frame", &curve(&q, 1.6), 0.45, 6);
            }
            for y in [back + 2.6, c.d - 3.] {
                bar6(
                    m,
                    "frame",
                    at(-a + 0.6 + e, y, top - 0.2),
                    at(a - 0.6 - e, y, top - 0.2),
                    0.4,
                );
            }
        }
        Base::Legs(Leg::Plinth) if barrel_back => {
            let q = |z: f64| bay(a, round.0, c.d, round.1, 1.4, z);
            m.loft("frame", &[q(0.), q(top + 0.1)], false);
        }
        Base::Legs(kind) => legs(m, kind, x, y, top),
        Base::Cantilever => {
            let x = a - 0.8;
            let q = [
                at(-x, 2., top),
                at(-x, c.d - 1., top),
                at(-x, c.d - 1., 0.5),
                at(-x, 1., 0.5),
                at(x, 1., 0.5),
                at(x, c.d - 1., 0.5),
                at(x, c.d - 1., top),
                at(x, 2., top),
            ];
            m.tube("frame", &curve(&q, 2.4), 0.5, 6);
        }
        Base::Pedestal => m.lathe(
            "frame",
            mid,
            &[
                [a * 0.95, 0.],
                [a * 0.95, 0.4],
                [1.8, 1.2],
                [1.2, 2.],
                [1.2, top - 1.],
                [3.6, top],
            ],
            16,
        ),
        Base::Trumpet => m.lathe(
            "frame",
            mid,
            &[
                [a * 0.85, 0.],
                [a * 0.8, 0.5],
                [a * 0.3, 2.4],
                [1.2, top * 0.4],
                [1.3, top * 0.7],
                [a * 0.5, top],
            ],
            18,
        ),
        Base::Star => star_base(m, mid, (a * 1.05).min(13.), top + 0.4, 5),
        Base::Swivel => {
            m.lathe(
                "frame",
                mid,
                &[
                    [a * 0.7, 0.],
                    [a * 0.72, 0.4],
                    [a * 0.72, 1.2],
                    [a * 0.5, 1.4],
                    [a * 0.5, top],
                ],
                20,
            );
        }
        Base::Rocker => {
            for s in [-1., 1.] {
                let x = s * (a - 1.8);
                let path: Vec<P3> = (0..=8)
                    .map(|j| {
                        let t = j as f64 / 4. - 1.;
                        at(x, c.d * 0.5 + t * (c.d * 0.5 + 3.), 0.7 + 3.4 * t * t)
                    })
                    .collect();
                m.tube("frame", &path, 0.7, 6);
                for y in [4., c.d - 4.] {
                    bar6(m, "frame", at(x, y, top), at(x, y, 1.6), 0.7);
                }
            }
        }
        Base::Tripod => {
            for j in 0..3 {
                let (s, k) = (TAU * j as f64 / 3. + FRAC_PI_2).sin_cos();
                let r = a.min(c.d * 0.5);
                taper(
                    m,
                    "frame",
                    at(k * r * 0.45, mid[1] + s * r * 0.45, top),
                    at(k * r, mid[1] + s * r, 0.),
                    [0.9, 0.7],
                );
            }
        }
        Base::Drum => {
            let r = a.min(c.d * 0.5) * 0.94;
            m.lathe(
                "frame",
                mid,
                &[
                    [r, 0.],
                    [r, top * 0.1],
                    [r * 0.8, top * 0.5],
                    [r, top * 0.9],
                    [r, top],
                ],
                18,
            );
        }
        Base::Panels => {
            for s in [-1., 1.] {
                let x = s * (a - 1.4);
                m.block(
                    "frame",
                    [x - 0.8, x + 0.8],
                    [0.8, c.d - 0.8],
                    [0., top + 0.4],
                );
            }
            m.block(
                "frame",
                [-a + 2., a - 2.],
                [mid[1] - 0.6, mid[1] + 0.6],
                [top - 4., top + 0.3],
            );
        }
        Base::Screw => {
            let mut q = vec![[1., 3.]];
            for j in 0..10 {
                let z = lerp(4., top - 1., j as f64 / 9.);
                q.push([if j % 2 == 0 { 0.85 } else { 1.15 }, z]);
            }
            q.push([2.6, top]);
            m.lathe("frame", mid, &q, 8);
            for j in 0..4 {
                let (s, k) = (FRAC_PI_2 * (j as f64 + 0.5)).sin_cos();
                let r = a * 1.05;
                let path = [
                    at(k * 0.9, mid[1] + s * 0.9, top * 0.55),
                    at(k * r * 0.7, mid[1] + s * r * 0.7, top * 0.35),
                    at(k * r, mid[1] + s * r, 0.4),
                ];
                m.tube("frame", &curve(&path, 4.), 0.5, 6);
            }
        }
        Base::Column => {
            m.block("frame", [-a * 0.75, a * 0.75], [1.5, c.d - 1.5], [0., 0.7]);
            m.block(
                "frame",
                [-1.4, 1.4],
                [mid[1] - 1.4, mid[1] + 1.4],
                [0.6, top + 0.2],
            );
        }
    }
    if c.foot > 0. {
        let z = c.foot;
        match c.base {
            Base::Legs(_) => {
                // Sled legs stand nearer the edge than posts do.
                let i = if metal && c.base == Base::Legs(Leg::Sled) {
                    0.6
                } else {
                    2.2
                };
                let (l, r, f, g) = (x[0] + i, x[1] - i, y[0] + 2.2, y[1] - 2.2);
                for y in [f, g] {
                    bar6(m, "frame", at(l - 0.6, y, z), at(r + 0.6, y, z), 0.45);
                }
                for x in [l, r] {
                    bar6(m, "frame", at(x, f, z + 1.8), at(x, g, z + 1.8), 0.45);
                }
            }
            Base::Cantilever => bar6(
                m,
                "frame",
                at(-a + 1., c.d - 1., z),
                at(a - 1., c.d - 1., z),
                0.45,
            ),
            Base::Panels => m.block(
                "frame",
                [-a + 2., a - 2.],
                [c.d - 3., c.d - 2.],
                [z, z + 1.],
            ),
            Base::Column => m.block(
                "frame",
                [-a * 0.7, a * 0.7],
                [c.d - 3., c.d - 2.],
                [z, z + 0.8],
            ),
            _ => {
                let r = a.min(c.d * 0.5) * 0.8;
                m.hoop("frame", &loop_path(&circle(0., mid[1], r, 16), z), 0.42, 6);
                for s in [-1., 1.] {
                    bar6(m, "frame", at(0., mid[1], z), at(s * r, mid[1], z), 0.35);
                }
            }
        }
    }
}
/// Open weave of cane or webbing in a solid border.
fn woven(m: &mut Mesh, x: P2, y: P2, z0: f64, z1: f64) {
    let q = |i: f64, z: f64| lift(&rect(x[0] + i, x[1] - i, y[0] + i, y[1] - i), z);
    m.loft(
        "frame",
        &[q(0., z0), q(0., z1), q(1.4, z1), q(1.4, z0)],
        true,
    );
    let z = (z0 + z1) * 0.5;
    for i in 1..7 {
        let t = i as f64 / 7.;
        let (px, py) = (lerp(x[0], x[1], t), lerp(y[0], y[1], t));
        m.block(
            "wicker",
            [px - 0.55, px + 0.55],
            [y[0] + 1., y[1] - 1.],
            [z - 0.08, z + 0.12],
        );
        m.block(
            "wicker",
            [x[0] + 1., x[1] - 1.],
            [py - 0.55, py + 0.55],
            [z - 0.02, z + 0.2],
        );
    }
}
/// Chair back in its own plane. The local floor is the seat.
fn rest(m: &mut Mesh, c: &Chair, a: f64, h: f64) {
    let f = "frame";
    let th = if c.t > 4.5 { 5. } else { 2. };
    let posts = |m: &mut Mesh, top: f64| {
        for s in [-1., 1.] {
            taper(
                m,
                f,
                at(s * (a - 0.8), 0.6, -1.5),
                at(s * (a - 0.8), 0.6, top),
                [0.85, 0.6],
            );
            if c.seat == Seat::Round {
                // Short arm from the post to the round seat.
                bar6(
                    m,
                    f,
                    at(s * (a - 0.8), 0.6, -1.2),
                    at(s * a * 0.55, a * 0.45, -1.2),
                    0.6,
                );
            }
        }
    };
    // Turns a flat pad so that its crowned face looks into the room.
    let front = |m: &mut Mesh, x: P2, z: P2, t: f64, r: f64| {
        m.tilt([0.; 3], FRAC_PI_2, |m| {
            puff(m, "fabric", x, [-z[1], -z[0]], [0., t], r)
        });
    };
    match c.rest {
        Rest::Pad => {
            front(
                m,
                [-a + 0.3, a - 0.3],
                [if c.t > 4.5 { 0. } else { h * 0.22 }, h],
                th,
                2.2,
            );
            if c.t <= 4.5 {
                posts(m, h * 0.6);
            } else {
                pad(
                    m,
                    "fabric",
                    [-a + 0.4, a - 0.4],
                    [-1.2, 1.],
                    [-3., h - 1.5],
                    1.,
                );
            }
        }
        Rest::Puffy => {
            pad(
                m,
                "fabric",
                [-a + 0.2, a - 0.2],
                [-1.4, 2.],
                [-4., h - 2.],
                1.4,
            );
            for z in [0., h * 0.5] {
                front(m, [-a + 0.4, a - 0.4], [z, z + h * 0.52], th + 1.5, 3.);
            }
        }
        Rest::Slats(n) => {
            posts(m, h);
            m.block(f, [-a, a], [0., 1.3], [h - 2.4, h]);
            m.block(
                f,
                [-a + 0.8, a - 0.8],
                [0.2, 1.1],
                [h * 0.18, h * 0.18 + 1.2],
            );
            for i in 0..n {
                let x = lerp(-a + 1.6, a - 1.6, (i as f64 + 0.5) / n as f64);
                m.block(f, [x - 0.5, x + 0.5], [0.4, 0.9], [h * 0.18 + 1., h - 2.2]);
            }
        }
        Rest::Rungs(n) => {
            posts(m, h);
            for i in 0..n {
                let z = lerp(
                    h * 0.25,
                    h - 2.6,
                    if n > 1 { i as f64 / (n - 1) as f64 } else { 1. },
                );
                bowed(m, f, a - 0.2, z, 2.4, 0.8, 1.1);
            }
        }
        Rest::Shell => {
            sheet(m, "fabric", 6, 4, |u, v| {
                let s = u * 2. - 1.;
                let wide = a * (0.86 + 0.14 * (v * PI).sin()) * (1. - 0.15 * v.powi(4));
                let y = 3.4 * s * s * (1. - v * 0.35);
                let z = h * v * (1. - 0.12 * s.powi(4));
                (at(s * wide, y + 0.9, z), at(s * wide, y, z))
            });
        }
        Rest::Wing => {
            pad(m, "fabric", [-a + 0.3, a - 0.3], [-1.2, 2.], [-3., h], 1.6);
            front(m, [-a + 1.6, a - 1.6], [0., h - 1.2], th, 2.4);
            for s in [-1., 1.] {
                let q = [
                    [0., -1.],
                    [6., -1.],
                    [6., h * 0.35],
                    [9.5, h * 0.55],
                    [9., h * 0.88],
                    [6., h],
                    [0., h],
                ];
                let x = [s * (a - 0.3), s * (a + 1.7)];
                m.run("fabric", &q, x[0].min(x[1]), x[0].max(x[1]));
            }
        }
        Rest::Cane => m.tilt([0.; 3], FRAC_PI_2, |m| {
            woven(m, [-a, a], [-h, -h * 0.25], 0., 1.1)
        }),
        Rest::Cross => {
            posts(m, h);
            bowed(m, f, a - 0.2, h - 2., 2., 0.9, 0.9);
            for (p, q) in [(-1., 1.), (1., -1.)] {
                bar6(
                    m,
                    f,
                    at(p * (a - 1.), 0.6 + p * 0.1, 1.),
                    at(q * (a - 1.), 0.6 + p * 0.1, h - 1.6),
                    0.45,
                );
            }
        }
        Rest::Hoop | Rest::Arch(_) => {
            let path: Vec<P3> = (0..=10)
                .map(|i| {
                    let (s, k) = (PI * i as f64 / 10.).sin_cos();
                    at(
                        (a - 0.7) * k.signum() * k.abs().powf(0.7),
                        0.6,
                        (h - 0.6) * s.powf(0.7),
                    )
                })
                .collect();
            m.tube(f, &path, 0.65, 6);
            let n = if let Rest::Arch(n) = c.rest { n } else { 0 };
            for i in 0..n {
                let t = (i as f64 + 1.) / (n + 1) as f64 * 2. - 1.;
                let top = (h - 0.8) * (1. - t.abs().powf(2.8)).powf(0.36);
                bar6(
                    m,
                    f,
                    at(t * (a - 2.), 0.6, -0.3),
                    at(t * (a - 0.7), 0.6, top),
                    0.32,
                );
            }
            if n == 0 {
                front(m, [-a * 0.72, a * 0.72], [h * 0.35, h * 0.88], 1.6, 2.);
            }
        }
        Rest::Tuft(cols, rows) => {
            pad(m, "fabric", [-a + 0.2, a - 0.2], [-1., 1.4], [-2., h], 1.2);
            tufted(
                m,
                "fabric",
                [-a + 0.5, a - 0.5],
                [1., 1. + th],
                [0., h - 0.5],
                cols,
                rows,
            );
        }
        Rest::Channels(n) => {
            pad(
                m,
                "fabric",
                [-a + 0.2, a - 0.2],
                [-1., 1.2],
                [-2., h - 0.6],
                1.2,
            );
            channels(m, "fabric", [-a + 0.3, a - 0.3], [0.8, 1. + th], [0., h], n);
        }
        Rest::Medallion => {
            posts(m, h * 0.4);
            let ring = |k: f64, y: f64| -> Vec<P3> {
                circle(0., 0., 1., 16)
                    .iter()
                    .map(|p| at(p[0] * a * k, y, h * 0.62 + p[1] * h * 0.38 * k))
                    .collect()
            };
            m.loft(
                f,
                &[ring(1., 0.), ring(1., 1.6), ring(0.84, 1.6), ring(0.84, 0.)],
                true,
            );
            m.loft(
                "fabric",
                &[ring(0.86, 0.2), ring(0.86, 1.8), ring(0.5, 2.5)],
                false,
            );
        }
        Rest::Split => {
            for s in [-1., 1.] {
                let x = [s * 0.4, s * (a - 0.4)];
                front(m, ord(x), [h * 0.12, h], th * 0.9, 1.8);
            }
            bar6(
                m,
                f,
                at(-a * 0.7, 0., h * 0.55),
                at(a * 0.7, 0., h * 0.55),
                0.6,
            );
            bar6(m, f, at(0., 0., -2.), at(0., 0., h * 0.6), 0.8);
        }
        _ => {
            posts(m, h * 0.7);
            bowed(
                m,
                if c.wood == c.fab { f } else { "fabric" },
                a,
                h * 0.5,
                h * 0.5,
                1.4,
                2.,
            );
        }
    }
}
/// Curved horizontal rail.
fn bowed(m: &mut Mesh, slot: &'static str, a: f64, z: f64, h: f64, t: f64, bow: f64) {
    let edge = |s: f64| {
        (0..=6).map(move |i| {
            let u = i as f64 / 3. - 1.;
            [u * a, bow * u * u + s * t]
        })
    };
    let q: Vec<P2> = edge(0.).chain(edge(1.).rev()).collect();
    m.prism(slot, &q, z, z + h);
}

// Named seating

const SOFAS: &[(&str, Sofa)] = &[
    (
        "Anya Setee",
        Sofa {
            w: 54.,
            d: 29.,
            h: 34.,
            seat: 18.5,
            arm: Arm::Slope,
            aw: 3.5,
            ah: 24.,
            n: 1,
            back: Back::Tight,
            leg: Leg::Splay,
            lh: 7.,
            fab: "velvet-rose",
            ..S
        },
    ),
    (
        "Arden Burgano Parchment Sofa",
        Sofa {
            w: 88.,
            d: 40.,
            h: 36.,
            arm: Arm::Rolled,
            aw: 8.,
            ah: 25.,
            n: 3,
            leg: Leg::Bun,
            lh: 4.,
            trim: Trim::Nails,
            pillows: 2,
            fab: "leather-white",
            ..S
        },
    ),
    (
        "Aristocles Innerspring Queen Sleeper Sofa",
        Sofa {
            w: 87.,
            d: 39.,
            h: 37.,
            seat: 20.,
            arm: Arm::Round,
            aw: 9.,
            ah: 27.,
            n: 2,
            back: Back::Cushions(2),
            leg: Leg::Block,
            lh: 2.5,
            fab: "fabric-charcoal",
            ..S
        },
    ),
    (
        "Axel Sofa By West Elm",
        Sofa {
            w: 89.,
            d: 38.,
            h: 32.,
            seat: 17.5,
            aw: 4.,
            ah: 21.,
            n: 2,
            back: Back::Cushions(2),
            leg: Leg::Sled,
            lh: 6.5,
            fab: "leather-cognac",
            wood: "metal-bronze",
            ..S
        },
    ),
    (
        "Blaxlands Sectional",
        Sofa {
            w: 112.,
            d: 38.,
            h: 34.,
            aw: 6.,
            ah: 25.,
            n: 3,
            plan: Plan::Corner(1., 88.),
            leg: Leg::Block,
            lh: 3.,
            pillows: 3,
            fab: "fabric-gray",
            ..S
        },
    ),
    (
        "Bournemouth Sofa",
        Sofa {
            w: 79.,
            d: 35.,
            h: 35.,
            arm: Arm::Flare,
            aw: 6.,
            ah: 25.,
            n: 2,
            back: Back::Tight,
            lh: 6.,
            trim: Trim::Welt,
            fab: "fabric-navy",
            ..S
        },
    ),
    (
        "Canale Sofa By Poly And Bark",
        Sofa {
            w: 81.,
            d: 34.,
            h: 31.,
            seat: 17.,
            aw: 3.,
            ah: 22.5,
            n: 3,
            back: Back::Cushions(3),
            leg: Leg::Splay,
            lh: 7.5,
            trim: Trim::Bolster,
            fab: "leather-tan",
            ..S
        },
    ),
    (
        "Charming 3 Seat Sofa",
        Sofa {
            w: 76.,
            d: 33.,
            h: 33.,
            arm: Arm::Round,
            aw: 5.5,
            ah: 24.,
            n: 3,
            back: Back::Tuft(6, 1),
            leg: Leg::Splay,
            lh: 6.,
            fab: "fabric-blush",
            wood: "wood-oak",
            ..S
        },
    ),
    (
        "Chelsey 3 Cushion Leather Sofa",
        Sofa {
            w: 90.,
            d: 39.,
            h: 35.,
            arm: Arm::Pillow,
            aw: 8.,
            ah: 25.,
            leg: Leg::Bun,
            lh: 3.5,
            fab: "leather-brown",
            ..S
        },
    ),
    (
        "Chesterfield",
        Sofa {
            w: 92.,
            d: 38.,
            h: 30.,
            arm: Arm::Rolled,
            aw: 9.,
            ah: 30.,
            n: 0,
            back: Back::Tuft(9, 3),
            leg: Leg::Bun,
            lh: 4.,
            trim: Trim::Nails,
            fab: "leather-brown",
            ..S
        },
    ),
    (
        "Chesterfield 2-Cushion Sofa",
        Sofa {
            w: 70.,
            d: 37.,
            h: 30.,
            arm: Arm::Rolled,
            aw: 8.5,
            ah: 30.,
            n: 2,
            back: Back::Tuft(6, 3),
            leg: Leg::Turned,
            lh: 5.,
            trim: Trim::Nails,
            fab: "velvet-green",
            ..S
        },
    ),
    (
        "Chesterfield 3-Cushion Sofa",
        Sofa {
            w: 86.,
            d: 37.,
            h: 31.,
            arm: Arm::Rolled,
            aw: 8.5,
            ah: 31.,
            n: 3,
            back: Back::Tuft(8, 2),
            leg: Leg::Bun,
            lh: 4.5,
            trim: Trim::Nails,
            fab: "velvet-blue",
            ..S
        },
    ),
    (
        "Clairsville Leather Sofa",
        Sofa {
            w: 85.,
            d: 38.,
            h: 37.,
            seat: 19.,
            arm: Arm::Rolled,
            aw: 7.,
            ah: 26.,
            n: 3,
            back: Back::Tight,
            leg: Leg::Turned,
            lh: 5.,
            trim: Trim::Nails,
            fab: "leather-cognac",
            ..S
        },
    ),
    (
        "Dahlia Sofa",
        Sofa {
            w: 86.,
            d: 40.,
            h: 31.,
            aw: 5.,
            ah: 25.,
            n: 1,
            back: Back::Curved,
            leg: Leg::Plinth,
            lh: 2.,
            fab: "velvet-rose",
            wood: "metal-brass",
            ..S
        },
    ),
    (
        "Dahlia Sofa Remapped",
        Sofa {
            w: 86.,
            d: 40.,
            h: 31.,
            aw: 5.,
            ah: 25.,
            n: 2,
            back: Back::Curved,
            leg: Leg::Plinth,
            lh: 2.,
            fab: "fabric-blush",
            wood: "metal-brass",
            ..S
        },
    ),
    (
        "Danilo Costa Love Seat Sofa",
        Sofa {
            w: 62.,
            d: 34.,
            h: 31.,
            arm: Arm::Wood,
            aw: 3.5,
            ah: 23.,
            n: 2,
            back: Back::Cushions(2),
            lh: 10.,
            fab: "fabric-mustard",
            wood: "wood-teak",
            ..S
        },
    ),
    (
        "Emerald Tufted Sofa",
        Sofa {
            w: 84.,
            d: 35.,
            h: 33.,
            arm: Arm::Flare,
            aw: 5.,
            ah: 25.,
            n: 1,
            back: Back::Tuft(8, 2),
            lh: 6.5,
            fab: "velvet-green",
            wood: "metal-gold",
            ..S
        },
    ),
    (
        "Fitz Sofa By CB2",
        Sofa {
            w: 82.,
            d: 35.,
            h: 29.,
            arm: Arm::Shelter,
            aw: 4.,
            ah: 29.,
            n: 1,
            back: Back::Channels(12),
            leg: Leg::Plinth,
            lh: 2.5,
            fab: "velvet-blue",
            wood: "metal-black",
            ..S
        },
    ),
    (
        "Four Spaces Keena Slipcover Sofa",
        Sofa {
            w: 87.,
            d: 41.,
            h: 36.,
            arm: Arm::Track,
            aw: 6.,
            ah: 26.,
            n: 2,
            back: Back::Loose(2),
            leg: Leg::Skirt,
            lh: 6.,
            trim: Trim::Slip,
            fab: "fabric-white",
            ..S
        },
    ),
    (
        "Frank Couch-Unwrapped",
        Sofa {
            w: 94.,
            d: 41.,
            h: 34.,
            arm: Arm::Pillow,
            aw: 9.,
            ah: 24.,
            n: 3,
            back: Back::Loose(3),
            leg: Leg::Block,
            lh: 2.,
            fab: "leather-tan",
            ..S
        },
    ),
    (
        "Fringe Sofa",
        Sofa {
            w: 80.,
            d: 36.,
            h: 31.,
            arm: Arm::Round,
            aw: 6.,
            ah: 25.,
            n: 2,
            back: Back::Tight,
            leg: Leg::Plinth,
            lh: 7.,
            trim: Trim::Fringe,
            fab: "velvet-mustard",
            ..S
        },
    ),
    (
        "Hagen Sofa",
        Sofa {
            w: 78.,
            d: 35.,
            h: 32.,
            arm: Arm::Track,
            aw: 3.,
            ah: 24.,
            n: 2,
            back: Back::Tuft(5, 1),
            leg: Leg::Taper,
            lh: 7.,
            fab: "fabric-tweed",
            ..S
        },
    ),
    (
        "Hannah Sectional",
        Sofa {
            w: 100.,
            d: 37.,
            h: 33.,
            aw: 5.,
            ah: 23.,
            n: 3,
            plan: Plan::Corner(-1., 100.),
            leg: Leg::Taper,
            lh: 5.,
            pillows: 2,
            fab: "fabric-beige",
            ..S
        },
    ),
    (
        "Kittrell Sofa",
        Sofa {
            w: 83.,
            d: 36.,
            h: 38.,
            seat: 20.,
            arm: Arm::Rolled,
            aw: 6.5,
            ah: 27.,
            n: 3,
            back: Back::Camel(5.),
            leg: Leg::Turned,
            lh: 7.,
            fab: "fabric-green",
            ..S
        },
    ),
    (
        "Laura Sofa With Chaise",
        Sofa {
            w: 98.,
            d: 37.,
            h: 33.,
            arm: Arm::Slope,
            aw: 4.5,
            ah: 23.,
            plan: Plan::Chaise(1., 64.),
            leg: Leg::Splay,
            lh: 6.,
            fab: "fabric-teal",
            ..S
        },
    ),
    (
        "Pillow-Back Sofa",
        Sofa {
            w: 90.,
            d: 40.,
            h: 35.,
            aw: 6.,
            ah: 24.,
            back: Back::Loose(5),
            leg: Leg::Block,
            lh: 3.,
            fab: "fabric-chambray",
            ..S
        },
    ),
    (
        "Pleureur Settee",
        Sofa {
            w: 51.,
            d: 28.,
            h: 37.,
            seat: 19.,
            arm: Arm::Wood,
            aw: 3.,
            ah: 26.,
            n: 1,
            back: Back::Camel(7.),
            lh: 12.,
            fab: "fabric-green",
            wood: "wood-mahogany",
            ..S
        },
    ),
    (
        "Rabs Alder Sofa",
        Sofa {
            w: 86.,
            d: 38.,
            h: 32.,
            arm: Arm::Wood,
            aw: 4.,
            ah: 22.,
            n: 2,
            back: Back::Loose(2),
            lh: 9.,
            fab: "fabric-cream",
            wood: "wood-ash",
            ..S
        },
    ),
    (
        "Rabs Chester the Couch",
        Sofa {
            w: 78.,
            d: 36.,
            h: 29.,
            arm: Arm::Rolled,
            aw: 8.,
            ah: 29.,
            n: 1,
            back: Back::Tuft(7, 2),
            leg: Leg::Taper,
            lh: 5.,
            fab: "leather-black",
            wood: "wood-ebony",
            ..S
        },
    ),
    (
        "Rabs Custom Sofa",
        Sofa {
            w: 96.,
            d: 40.,
            h: 30.,
            aw: 7.,
            ah: 21.,
            n: 2,
            back: Back::Cushions(4),
            leg: Leg::Plinth,
            lh: 3.,
            pillows: 2,
            fab: "fabric-tweed",
            ..S
        },
    ),
    (
        "Rabs Custom Sofa",
        Sofa {
            w: 108.,
            d: 42.,
            h: 30.,
            aw: 10.,
            ah: 19.,
            n: 3,
            back: Back::Loose(3),
            leg: Leg::Plinth,
            lh: 3.,
            pillows: 4,
            fab: "fabric-charcoal",
            ..S
        },
    ),
    (
        "Rabs Frank Leather Sofa with Chaise",
        Sofa {
            w: 116.,
            d: 41.,
            h: 34.,
            arm: Arm::Pillow,
            aw: 9.,
            ah: 24.,
            back: Back::Loose(3),
            plan: Plan::Chaise(-1., 68.),
            leg: Leg::Block,
            lh: 2.,
            fab: "leather-cognac",
            ..S
        },
    ),
    (
        "Rabs Kaufman Sofa",
        Sofa {
            w: 90.,
            d: 36.,
            h: 31.,
            seat: 17.,
            arm: Arm::Track,
            aw: 2.5,
            ah: 22.,
            n: 3,
            back: Back::Tuft(9, 2),
            leg: Leg::Sled,
            lh: 7.,
            fab: "leather-gray",
            wood: "metal-chrome",
            ..S
        },
    ),
    (
        "Rabs Patricia Urquiola Husk Sofa Corded",
        Sofa {
            w: 93.,
            d: 39.,
            h: 31.,
            arm: Arm::Round,
            aw: 8.,
            ah: 27.,
            n: 1,
            back: Back::Tuft(5, 2),
            leg: Leg::Splay,
            lh: 5.,
            trim: Trim::Cord,
            fab: "fabric-gray",
            ..S
        },
    ),
    (
        "Rabs Remy by CB2",
        Sofa {
            w: 84.,
            d: 37.,
            h: 27.,
            seat: 16.,
            arm: Arm::Shelter,
            aw: 6.,
            ah: 27.,
            n: 2,
            back: Back::Tight,
            leg: Leg::Plinth,
            lh: 2.,
            fab: "fabric-cream",
            ..S
        },
    ),
    (
        "Rabs Square Tufted Leather Sofa Sectional",
        Sofa {
            w: 110.,
            d: 36.,
            h: 30.,
            aw: 5.,
            ah: 22.,
            back: Back::Tuft(9, 2),
            plan: Plan::Corner(1., 82.),
            leg: Leg::Sled,
            lh: 6.,
            fab: "leather-black",
            wood: "metal-chrome",
            ..S
        },
    ),
    (
        "Rabs Tiered Tufted Sofa",
        Sofa {
            w: 82.,
            d: 38.,
            h: 32.,
            arm: Arm::Round,
            aw: 7.,
            ah: 24.,
            n: 1,
            back: Back::Tiers(4),
            leg: Leg::Bun,
            lh: 2.5,
            fab: "velvet-mustard",
            ..S
        },
    ),
    (
        "Rabs Velvet Dahlia Sofa",
        Sofa {
            w: 94.,
            d: 42.,
            h: 32.,
            aw: 6.,
            ah: 26.,
            n: 1,
            back: Back::Curved,
            leg: Leg::Plinth,
            lh: 2.,
            pillows: 2,
            fab: "velvet-green",
            wood: "metal-brass",
            ..S
        },
    ),
    (
        "Rochester Sectional",
        Sofa {
            w: 118.,
            d: 40.,
            h: 36.,
            arm: Arm::Rolled,
            aw: 8.,
            ah: 26.,
            plan: Plan::Corner(-1., 92.),
            leg: Leg::Bun,
            lh: 3.5,
            trim: Trim::Nails,
            fab: "leather-brown",
            ..S
        },
    ),
    (
        "Saldana 3-Piece Sofa Sectional",
        Sofa {
            w: 122.,
            d: 38.,
            h: 33.,
            aw: 6.,
            ah: 24.,
            n: 2,
            back: Back::Cushions(2),
            plan: Plan::Both(66.),
            leg: Leg::Block,
            lh: 3.,
            fab: "fabric-blue",
            ..S
        },
    ),
    (
        "Serafin Sofa by CB2",
        Sofa {
            w: 88.,
            d: 38.,
            h: 28.,
            seat: 16.,
            arm: Arm::Track,
            aw: 8.,
            ah: 20.,
            n: 2,
            back: Back::Loose(2),
            leg: Leg::Plinth,
            lh: 3.,
            fab: "fabric-linen",
            wood: "wood-white-oak",
            ..S
        },
    ),
    (
        "Serafin Sofa In Leather by CB2",
        Sofa {
            w: 88.,
            d: 38.,
            h: 28.,
            seat: 16.,
            arm: Arm::Track,
            aw: 8.,
            ah: 20.,
            n: 2,
            back: Back::Cushions(2),
            leg: Leg::Plinth,
            lh: 3.,
            fab: "leather-cognac",
            wood: "wood-white-oak",
            ..S
        },
    ),
    (
        "Sofa With Chaise Lounge",
        Sofa {
            w: 92.,
            d: 36.,
            h: 34.,
            aw: 5.5,
            ah: 25.,
            plan: Plan::Chaise(-1., 62.),
            leg: Leg::Taper,
            lh: 4.,
            pillows: 2,
            fab: "fabric-gray",
            ..S
        },
    ),
    (
        "Spencer 3-Cushion Sofa",
        Sofa {
            w: 85.,
            d: 37.,
            h: 34.,
            arm: Arm::Slope,
            aw: 5.,
            ah: 25.,
            leg: Leg::Taper,
            lh: 5.5,
            trim: Trim::Welt,
            fab: "fabric-linen",
            ..S
        },
    ),
    (
        "Spencer Sofa",
        Sofa {
            w: 72.,
            d: 37.,
            h: 34.,
            arm: Arm::Slope,
            aw: 5.,
            ah: 25.,
            n: 2,
            back: Back::Cushions(2),
            leg: Leg::Taper,
            lh: 5.5,
            trim: Trim::Welt,
            fab: "fabric-blue",
            ..S
        },
    ),
    (
        "Traditional 6' Sofa",
        Sofa {
            w: 72.,
            d: 36.,
            h: 35.,
            seat: 19.,
            arm: Arm::Rolled,
            aw: 7.,
            ah: 26.,
            n: 2,
            back: Back::Cushions(2),
            leg: Leg::Skirt,
            lh: 7.,
            trim: Trim::Slip,
            fab: "fabric-beige",
            ..S
        },
    ),
    (
        "U Shaped Large Sectional",
        Sofa {
            w: 142.,
            d: 39.,
            h: 34.,
            aw: 6.,
            ah: 24.,
            n: 3,
            plan: Plan::Both(92.),
            leg: Leg::Block,
            lh: 3.,
            pillows: 4,
            fab: "fabric-cream",
            ..S
        },
    ),
    (
        "Walton Lane Sofa",
        Sofa {
            w: 80.,
            d: 36.,
            h: 36.,
            seat: 19.,
            arm: Arm::Flare,
            aw: 6.,
            ah: 26.,
            n: 2,
            back: Back::Camel(4.),
            leg: Leg::Taper,
            lh: 6.,
            trim: Trim::Nails,
            pillows: 2,
            fab: "fabric-navy",
            ..S
        },
    ),
    (
        "Wath-Upon-Dearne Sectional",
        Sofa {
            w: 104.,
            d: 40.,
            h: 32.,
            seat: 17.,
            arm: Arm::Pillow,
            aw: 7.5,
            ah: 22.,
            n: 2,
            back: Back::Loose(4),
            plan: Plan::Corner(1., 104.),
            leg: Leg::Block,
            lh: 2.,
            fab: "fabric-charcoal",
            ..S
        },
    ),
    (
        "West Elm Axel",
        Sofa {
            w: 77.,
            d: 38.,
            h: 32.,
            seat: 17.5,
            aw: 4.,
            ah: 21.,
            n: 2,
            back: Back::Cushions(2),
            leg: Leg::Sled,
            lh: 6.5,
            trim: Trim::Welt,
            fab: "leather-gray",
            wood: "metal-black",
            ..S
        },
    ),
    (
        "Zander Sofa By West Elm",
        Sofa {
            w: 85.,
            d: 36.,
            h: 30.,
            arm: Arm::Track,
            aw: 4.,
            ah: 30.,
            n: 1,
            back: Back::Tight,
            leg: Leg::Sled,
            lh: 7.,
            fab: "leather-tan",
            wood: "metal-black",
            ..S
        },
    ),
    (
        "Rabs West Elm Lounger Sofa",
        Sofa {
            w: 96.,
            d: 43.,
            h: 31.,
            seat: 16.,
            arm: Arm::Pillow,
            aw: 11.,
            ah: 22.,
            n: 2,
            back: Back::Loose(2),
            leg: Leg::Plinth,
            lh: 2.,
            pillows: 2,
            fab: "fabric-white",
            ..S
        },
    ),
    (
        "KELLEY Minsk Corner Sofa",
        Sofa {
            w: 88.,
            d: 33.,
            h: 28.,
            seat: 16.,
            arm: Arm::Wood,
            aw: 3.5,
            ah: 22.,
            n: 2,
            back: Back::Frame(2),
            plan: Plan::Corner(1., 88.),
            leg: Leg::Block,
            lh: 9.,
            fab: "fabric-gray",
            wood: "wood-teak",
            ..S
        },
    ),
    (
        "Rabs Stella Couch",
        Sofa {
            w: 132.,
            d: 42.,
            h: 29.,
            seat: 16.,
            arm: Arm::Round,
            aw: 12.,
            ah: 22.,
            n: 3,
            back: Back::Loose(3),
            leg: Leg::Plinth,
            lh: 1.5,
            pillows: 2,
            fab: "fabric-cream",
            ..S
        },
    ),
    (
        "Stella Couch Middle Section",
        Sofa {
            w: 36.,
            d: 42.,
            h: 29.,
            seat: 16.,
            arm: Arm::No,
            n: 1,
            back: Back::Loose(1),
            leg: Leg::Plinth,
            lh: 1.5,
            fab: "fabric-cream",
            ..S
        },
    ),
    (
        "Rabs-Santa Teresa Day Bed",
        Sofa {
            w: 80.,
            d: 40.,
            h: 32.,
            seat: 17.,
            arm: Arm::Wood,
            aw: 4.,
            ah: 25.,
            n: 1,
            back: Back::Frame(3),
            leg: Leg::Block,
            lh: 9.,
            trim: Trim::Bolster,
            fab: "fabric-white",
            wood: "wood-teak",
            ..S
        },
    ),
];

const DINING_CHAIRS: &[(&str, Chair)] = &[
    (
        "Bainbridge Side Chair",
        Chair {
            w: 19.5,
            h: 38.,
            rest: Rest::Rungs(4),
            base: Base::Legs(Leg::Turned),
            seat: Seat::Cane,
            wood: "wood-oak",
            ..C
        },
    ),
    (
        "Bucket Upholstered Chair",
        Chair {
            w: 23.,
            d: 23.,
            h: 31.,
            rest: Rest::Bucket,
            base: Base::Legs(Leg::Splay),
            fab: "fabric-gray",
            wood: "wood-oak",
            ..C
        },
    ),
    (
        "F-102",
        Chair {
            w: 20.,
            d: 21.,
            h: 31.,
            seat: Seat::Wood,
            rest: Rest::Rungs(1),
            hand: Hand::Open,
            base: Base::Legs(Leg::Splay),
            wood: "wood-ash",
            ..C
        },
    ),
    (
        "Madeira Dining Chair Chaps Saddle",
        Chair {
            w: 19.,
            h: 36.,
            rest: Rest::Tuft(3, 2),
            base: Base::Legs(Leg::Block),
            fab: "leather-cognac",
            ..C
        },
    ),
    (
        "Madeira Dining Chair Dover Crescent",
        Chair {
            w: 19.,
            h: 36.,
            rest: Rest::Channels(5),
            base: Base::Legs(Leg::Block),
            fab: "fabric-cream",
            wood: "wood-ash",
            ..C
        },
    ),
    (
        "Madeira Dining Chair Sonoma Black",
        Chair {
            w: 19.,
            h: 36.,
            rest: Rest::Pad,
            base: Base::Legs(Leg::Block),
            fab: "leather-black",
            wood: "wood-ebony",
            ..C
        },
    ),
    (
        "Rabs Shinto Dining Chair",
        Chair {
            w: 21.,
            d: 20.,
            h: 29.,
            seat: Seat::Cane,
            rest: Rest::Low,
            hand: Hand::Open,
            base: Base::Legs(Leg::Taper),
            fab: "wood-oak",
            wood: "wood-oak",
            ..C
        },
    ),
    (
        "Whiteabbey Side Chair",
        Chair {
            w: 18.5,
            h: 32.,
            seat: Seat::Wood,
            rest: Rest::Shell,
            base: Base::Legs(Leg::Splay),
            fab: "plastic-white",
            wood: "wood-maple",
            ..C
        },
    ),
    (
        "Rabs Wayfair Chair",
        Chair {
            w: 22.,
            d: 24.,
            h: 35.,
            t: 3.5,
            rest: Rest::Tuft(4, 2),
            base: Base::Legs(Leg::Taper),
            fab: "fabric-teal",
            ..C
        },
    ),
];

const STOOLS: &[(&str, Chair)] = &[
    (
        "ANSSI Barstool",
        Chair {
            w: 17.,
            d: 17.,
            sh: 29.5,
            h: 38.,
            seat: Seat::Round,
            rest: Rest::Rungs(1),
            base: Base::Legs(Leg::Splay),
            fab: "leather-black",
            wood: "wood-oak",
            ..K
        },
    ),
    (
        "Banqueta Barstool",
        Chair {
            w: 15.,
            d: 15.,
            sh: 30.,
            h: 30.,
            seat: Seat::Cane,
            base: Base::Legs(Leg::Block),
            foot: 8.,
            wood: "wood-teak",
            ..K
        },
    ),
    (
        "BENJAMIN Stool",
        Chair {
            w: 14.,
            d: 14.,
            sh: 24.5,
            h: 24.5,
            seat: Seat::Round,
            base: Base::Legs(Leg::Taper),
            wood: "wood-pine",
            ..K
        },
    ),
    (
        "BENJAMIN Stool with Table",
        Chair {
            w: 14.,
            d: 14.,
            sh: 24.5,
            h: 24.5,
            seat: Seat::Round,
            base: Base::Legs(Leg::Taper),
            wood: "wood-pine",
            ..K
        },
    ),
    (
        "Blaney 24\" Bar Stool",
        Chair {
            w: 17.,
            d: 16.,
            sh: 24.,
            h: 33.,
            rest: Rest::Cross,
            base: Base::Legs(Leg::Taper),
            wood: "metal-gunmetal",
            fab: "wood-pine",
            ..K
        },
    ),
    (
        "Cadan Counter Stool",
        Chair {
            w: 19.,
            d: 18.,
            sh: 26.,
            h: 36.,
            rest: Rest::Barrel,
            base: Base::Legs(Leg::Taper),
            fab: "fabric-linen",
            ..K
        },
    ),
    (
        "Calligraphy Stool",
        Chair {
            w: 16.,
            d: 16.,
            sh: 26.,
            h: 34.,
            seat: Seat::Saddle,
            rest: Rest::Hoop,
            base: Base::Legs(Leg::Hairpin),
            wood: "metal-black",
            fab: "leather-black",
            ..K
        },
    ),
    (
        "Cesca Stool",
        Chair {
            w: 18.5,
            d: 18.,
            sh: 26.,
            h: 37.,
            seat: Seat::Cane,
            rest: Rest::Cane,
            base: Base::Cantilever,
            wood: "metal-chrome",
            ..K
        },
    ),
    (
        "Clear Creek Counter Stool",
        Chair {
            w: 18.,
            d: 18.,
            sh: 25.,
            h: 40.,
            seat: Seat::Wood,
            rest: Rest::Slats(5),
            base: Base::Legs(Leg::Turned),
            wood: "wood-cherry",
            ..K
        },
    ),
    (
        "Fitz Barstool",
        Chair {
            w: 19.,
            d: 19.,
            sh: 30.,
            h: 40.,
            rest: Rest::Channels(6),
            base: Base::Pedestal,
            fab: "velvet-blue",
            wood: "metal-brass",
            foot: 12.,
            ..K
        },
    ),
    (
        "Frame Stool",
        Chair {
            w: 15.5,
            d: 13.,
            sh: 26.,
            h: 26.,
            seat: Seat::Wood,
            base: Base::Legs(Leg::Sled),
            foot: 7.,
            wood: "metal-black",
            ..K
        },
    ),
    (
        "Habit Bar Stool C10791-00",
        Chair {
            w: 18.,
            d: 19.,
            sh: 30.,
            h: 42.,
            rest: Rest::Pad,
            base: Base::Column,
            fab: "leather-gray",
            wood: "metal-brushed",
            foot: 11.,
            ..K
        },
    ),
    (
        "Hollis Bar Stool",
        Chair {
            w: 19.,
            d: 20.,
            sh: 30.,
            h: 44.,
            rest: Rest::Tuft(3, 2),
            base: Base::Legs(Leg::Taper),
            fab: "fabric-beige",
            foot: 11.,
            ..K
        },
    ),
    (
        "Ikea Stool",
        Chair {
            w: 14.,
            d: 14.,
            sh: 17.5,
            h: 17.5,
            t: 1.,
            seat: Seat::Wood,
            base: Base::Legs(Leg::Splay),
            foot: 0.,
            wood: "wood-maple",
            ..K
        },
    ),
    (
        "Jean Prouvé Barstool",
        Chair {
            w: 16.5,
            d: 17.,
            sh: 29.5,
            h: 40.,
            seat: Seat::Wood,
            rest: Rest::Low,
            base: Base::Tripod,
            fab: "wood-oak",
            wood: "metal-black",
            foot: 10.,
            ..K
        },
    ),
    (
        "Limonio Barstool",
        Chair {
            w: 16.,
            d: 16.,
            sh: 29.,
            h: 36.,
            seat: Seat::Saddle,
            rest: Rest::Shell,
            base: Base::Pedestal,
            fab: "paint-yellow",
            wood: "metal-chrome",
            foot: 11.,
            ..K
        },
    ),
    (
        "Mckayla Bar Stool",
        Chair {
            w: 20.,
            d: 21.,
            sh: 30.,
            h: 43.,
            rest: Rest::Wing,
            base: Base::Legs(Leg::Taper),
            fab: "fabric-charcoal",
            foot: 11.,
            lean: 0.08,
            ..K
        },
    ),
    (
        "Moroso Barstool",
        Chair {
            w: 17.,
            d: 17.,
            sh: 30.,
            h: 37.,
            rest: Rest::Bucket,
            base: Base::Trumpet,
            fab: "fabric-red",
            wood: "metal-white",
            foot: 11.,
            ..K
        },
    ),
    (
        "Peak 03P Barstool",
        Chair {
            w: 17.,
            d: 18.,
            sh: 30.5,
            h: 39.,
            seat: Seat::Pad,
            rest: Rest::Split,
            base: Base::Legs(Leg::Sled),
            fab: "leather-tan",
            wood: "metal-black",
            foot: 10.,
            ..K
        },
    ),
    (
        "Rabs Favorite Stool/Chair",
        Chair {
            w: 18.,
            d: 18.,
            sh: 25.,
            h: 35.,
            seat: Seat::Tractor,
            rest: Rest::Arch(5),
            base: Base::Legs(Leg::Splay),
            wood: "wood-walnut",
            ..K
        },
    ),
    (
        "Rabs Modern Stool-1",
        Chair {
            w: 16.,
            d: 16.,
            sh: 27.,
            h: 33.,
            rest: Rest::Low,
            base: Base::Trumpet,
            fab: "leather-white",
            wood: "metal-chrome",
            foot: 10.,
            ..K
        },
    ),
    (
        "Rabs Montecito Counter Stool",
        Chair {
            w: 20.,
            d: 19.,
            sh: 26.,
            h: 37.,
            seat: Seat::Cane,
            rest: Rest::Cane,
            hand: Hand::Open,
            base: Base::Legs(Leg::Block),
            wood: "wood-white-oak",
            ..K
        },
    ),
    (
        "Rabs West Elm Canover Stool",
        Chair {
            w: 17.,
            d: 17.,
            sh: 26.,
            h: 34.,
            seat: Seat::Round,
            rest: Rest::Low,
            base: Base::Legs(Leg::Taper),
            fab: "leather-cognac",
            wood: "wood-walnut",
            ..K
        },
    ),
    (
        "Rabs West Elm Caton Stool",
        Chair {
            w: 18.,
            d: 18.,
            sh: 26.,
            h: 36.,
            rest: Rest::Rungs(2),
            base: Base::Legs(Leg::Block),
            fab: "leather-black",
            wood: "wood-oak",
            ..K
        },
    ),
    (
        "Rabs West Elm Halsey Stool",
        Chair {
            w: 18.,
            d: 17.,
            sh: 26.,
            h: 26.,
            seat: Seat::Saddle,
            base: Base::Legs(Leg::Block),
            fab: "leather-tan",
            wood: "wood-ash",
            ..K
        },
    ),
    (
        "Ratan Stool",
        Chair {
            w: 17.,
            d: 17.,
            sh: 25.,
            h: 25.,
            seat: Seat::Round,
            base: Base::Drum,
            fab: "fabric-white",
            wood: "wood-ash",
            foot: 0.,
            ..K
        },
    ),
    (
        "SEBASTIAN Stool 29\"",
        Chair {
            w: 17.,
            d: 14.,
            sh: 29.,
            h: 29.,
            seat: Seat::Saddle,
            base: Base::Legs(Leg::Taper),
            fab: "wood-cherry",
            wood: "wood-cherry",
            foot: 9.,
            ..K
        },
    ),
    (
        "SEBASTIAN Stool 34\"",
        Chair {
            w: 18.,
            d: 14.5,
            sh: 34.,
            h: 34.,
            seat: Seat::Saddle,
            base: Base::Legs(Leg::Taper),
            fab: "wood-cherry",
            wood: "wood-cherry",
            foot: 13.,
            ..K
        },
    ),
    (
        "Simmons Casegoods Harrells Bar Stool",
        Chair {
            w: 18.,
            d: 19.,
            sh: 29.,
            h: 45.,
            rest: Rest::Rungs(3),
            base: Base::Legs(Leg::Turned),
            fab: "leather-brown",
            wood: "wood-mahogany",
            foot: 11.,
            ..K
        },
    ),
    (
        "Stool Mod-1",
        Chair {
            w: 15.,
            d: 15.,
            sh: 28.,
            h: 28.,
            t: 3.,
            seat: Seat::Round,
            base: Base::Pedestal,
            fab: "fabric-red",
            wood: "metal-chrome",
            foot: 10.,
            ..K
        },
    ),
    (
        "Valerie Stool",
        Chair {
            w: 18.,
            d: 18.,
            sh: 26.,
            h: 38.,
            rest: Rest::Medallion,
            base: Base::Legs(Leg::Turned),
            fab: "fabric-cream",
            wood: "wood-driftwood",
            ..K
        },
    ),
    (
        "Astro Turf Stool",
        Chair {
            w: 15.,
            d: 15.,
            sh: 24.,
            h: 24.,
            t: 1.5,
            seat: Seat::Round,
            base: Base::Legs(Leg::Splay),
            fab: "grass-lush",
            wood: "metal-white",
            ..K
        },
    ),
    (
        "Rabs Acrylic Stool",
        Chair {
            w: 16.,
            d: 12.,
            sh: 18.,
            h: 18.,
            t: 0.8,
            seat: Seat::Wood,
            base: Base::Panels,
            wood: "acrylic-clear",
            foot: 0.,
            ..K
        },
    ),
    (
        "Rabs Acrylic T Stool",
        Chair {
            w: 16.,
            d: 12.,
            sh: 18.,
            h: 18.,
            t: 0.8,
            seat: Seat::Wood,
            base: Base::Column,
            wood: "acrylic-clear",
            foot: 0.,
            ..K
        },
    ),
];

const LOUNGE: &[(&str, Chair)] = &[
    (
        "Claren Lounge Chair",
        Chair {
            w: 29.,
            h: 31.,
            rest: Rest::Channels(6),
            base: Base::Legs(Leg::Taper),
            fab: "velvet-green",
            ..L
        },
    ),
    (
        "Craig Expressed By West Elm",
        Chair {
            w: 28.,
            d: 31.,
            h: 30.,
            hand: Hand::Open,
            base: Base::Legs(Leg::Taper),
            fab: "leather-cognac",
            ..L
        },
    ),
    (
        "Danver Lounge Chair By West Elm",
        Chair {
            w: 27.,
            d: 30.,
            h: 29.,
            rest: Rest::Puffy,
            hand: Hand::No,
            base: Base::Legs(Leg::Sled),
            fab: "leather-black",
            wood: "metal-bronze",
            ..L
        },
    ),
    (
        "Desmond Chair By West Elm",
        Chair {
            w: 29.,
            d: 32.,
            h: 31.,
            rest: Rest::Rungs(4),
            hand: Hand::Open,
            base: Base::Legs(Leg::Splay),
            fab: "fabric-gray",
            wood: "wood-oak",
            ..L
        },
    ),
    (
        "Frances Lounge Chair By West Elm",
        Chair {
            w: 31.,
            d: 31.,
            h: 30.,
            rest: Rest::Barrel,
            base: Base::Legs(Leg::Splay),
            fab: "fabric-mustard",
            ..L
        },
    ),
    (
        "Gigliottie Club Chair",
        Chair {
            w: 33.,
            d: 34.,
            h: 33.,
            hand: Hand::Rolled,
            rest: Rest::Tuft(3, 2),
            base: Base::Legs(Leg::Bun),
            fab: "leather-brown",
            ..L
        },
    ),
    (
        "Hermann Miller Can Loung Chair",
        Chair {
            w: 34.,
            d: 30.,
            h: 28.,
            t: 7.,
            rest: Rest::Barrel,
            base: Base::Legs(Leg::Sled),
            fab: "fabric-red",
            wood: "metal-chrome",
            ..L
        },
    ),
    (
        "Hugo Chair By West Elm",
        Chair {
            w: 28.,
            d: 30.,
            h: 33.,
            rest: Rest::Shell,
            hand: Hand::No,
            base: Base::Legs(Leg::Hairpin),
            fab: "leather-tan",
            wood: "metal-black",
            ..L
        },
    ),
    (
        "Jenni Kayne Sofa Lounge Chair",
        Chair {
            w: 38.,
            d: 38.,
            h: 31.,
            t: 7.,
            rest: Rest::Puffy,
            base: Base::Legs(Leg::Plinth),
            fab: "fabric-cream",
            wood: "wood-white-oak",
            ..L
        },
    ),
    (
        "Josephine Arm Chair",
        Chair {
            w: 28.,
            d: 29.,
            h: 37.,
            rest: Rest::Medallion,
            hand: Hand::Open,
            base: Base::Legs(Leg::Turned),
            fab: "fabric-blush",
            wood: "wood-ash",
            lean: 0.12,
            ..L
        },
    ),
    (
        "Kristoff Lounge Chair West Elm",
        Chair {
            w: 30.,
            d: 33.,
            h: 32.,
            rest: Rest::Split,
            hand: Hand::Open,
            base: Base::Legs(Leg::Sled),
            fab: "leather-cognac",
            wood: "metal-black",
            ..L
        },
    ),
    (
        "Landisburg Tufted Club Chair",
        Chair {
            w: 34.,
            d: 33.,
            h: 32.,
            rest: Rest::Tuft(4, 3),
            hand: Hand::Rolled,
            base: Base::Legs(Leg::Turned),
            fab: "velvet-blue",
            ..L
        },
    ),
    (
        "Laurence Barrel Chair",
        Chair {
            w: 30.,
            d: 30.,
            h: 29.,
            rest: Rest::Barrel,
            base: Base::Legs(Leg::Plinth),
            fab: "velvet-rose",
            wood: "metal-brass",
            ..L
        },
    ),
    (
        "Mid Century Retro Rab",
        Chair {
            w: 29.,
            d: 31.,
            h: 33.,
            rest: Rest::Tuft(3, 2),
            hand: Hand::Open,
            base: Base::Legs(Leg::Splay),
            fab: "fabric-teal",
            ..L
        },
    ),
    (
        "Nakasi Lounge Chair",
        Chair {
            w: 28.,
            d: 30.,
            h: 30.,
            t: 4.,
            seat: Seat::Cane,
            rest: Rest::Cane,
            hand: Hand::Open,
            base: Base::Legs(Leg::Block),
            wood: "wood-teak",
            ..L
        },
    ),
    (
        "Rabs Beaumont Sofa Chair By Jonathan Adler",
        Chair {
            w: 33.,
            d: 34.,
            h: 29.,
            t: 7.,
            rest: Rest::Channels(7),
            base: Base::Legs(Leg::Plinth),
            fab: "velvet-mustard",
            wood: "metal-brass",
            ..L
        },
    ),
    (
        "Rabs Jenni Kayne Chair",
        Chair {
            w: 29.,
            d: 31.,
            h: 29.,
            rest: Rest::Low,
            t: 5.,
            hand: Hand::Open,
            base: Base::Legs(Leg::Block),
            fab: "fabric-white",
            wood: "wood-white-oak",
            ..L
        },
    ),
    (
        "Rabs Leather Wing Recliner Swivel",
        Chair {
            w: 32.,
            d: 35.,
            h: 42.,
            rest: Rest::Wing,
            base: Base::Swivel,
            fab: "leather-brown",
            wood: "metal-black",
            ..L
        },
    ),
    (
        "Rabs Modern Leather Swivel Rocker",
        Chair {
            w: 33.,
            d: 36.,
            h: 38.,
            t: 7.,
            rest: Rest::Puffy,
            base: Base::Swivel,
            fab: "leather-gray",
            wood: "wood-ebony",
            ..L
        },
    ),
    (
        "Rabs Penn Chair West Elm",
        Chair {
            w: 28.,
            d: 30.,
            h: 34.,
            rest: Rest::Hoop,
            hand: Hand::Open,
            base: Base::Legs(Leg::Taper),
            fab: "fabric-chambray",
            ..L
        },
    ),
    (
        "Rabs Round Sofa Chair",
        Chair {
            w: 40.,
            d: 40.,
            h: 29.,
            t: 7.,
            rest: Rest::Barrel,
            base: Base::Legs(Leg::Plinth),
            fab: "fabric-white",
            ..L
        },
    ),
    (
        "Rabs West Elm Lounger Chair",
        Chair {
            w: 42.,
            d: 43.,
            h: 31.,
            sh: 16.,
            t: 7.,
            rest: Rest::Puffy,
            base: Base::Legs(Leg::Plinth),
            fab: "fabric-white",
            ..L
        },
    ),
    (
        "Rabs-Eames Lounge Chair",
        Chair {
            w: 33.,
            d: 32.,
            sh: 15.,
            h: 33.,
            t: 5.,
            rest: Rest::Puffy,
            hand: Hand::Padded,
            base: Base::Star,
            fab: "leather-black",
            wood: "wood-walnut",
            lean: 0.35,
            ..L
        },
    ),
    (
        "Saginaw Upholstered Club Chair",
        Chair {
            w: 31.,
            d: 32.,
            h: 34.,
            base: Base::Legs(Leg::Taper),
            fab: "fabric-navy",
            ..L
        },
    ),
    (
        "Sera Lounge Chair",
        Chair {
            w: 27.,
            d: 29.,
            h: 28.,
            rest: Rest::Bucket,
            base: Base::Legs(Leg::Sled),
            fab: "fabric-blush",
            wood: "metal-gold",
            ..L
        },
    ),
    (
        "Shirling All Leather Chair",
        Chair {
            w: 28.,
            d: 31.,
            h: 31.,
            rest: Rest::Pad,
            hand: Hand::Panel,
            base: Base::Panels,
            fab: "leather-tan",
            wood: "wood-oak",
            ..L
        },
    ),
    (
        "Shirling Cheetah Leather Chair",
        Chair {
            w: 28.,
            d: 31.,
            h: 31.,
            rest: Rest::Split,
            hand: Hand::Panel,
            base: Base::Panels,
            fab: "velvet-mustard",
            wood: "wood-ebony",
            ..L
        },
    ),
    (
        "Shirling Sheep Leather Chair",
        Chair {
            w: 28.,
            d: 31.,
            h: 31.,
            rest: Rest::Puffy,
            hand: Hand::Panel,
            base: Base::Panels,
            fab: "fabric-cream",
            wood: "wood-oak",
            ..L
        },
    ),
    (
        "Soto+Concave+Arm+Chair+-+6653",
        Chair {
            w: 32.,
            d: 30.,
            h: 27.,
            rest: Rest::Barrel,
            base: Base::Pedestal,
            fab: "fabric-gray",
            wood: "metal-brushed",
            ..L
        },
    ),
    (
        "West Elm Haven Swivel Chair Optimized",
        Chair {
            w: 37.,
            d: 38.,
            h: 30.,
            t: 7.,
            rest: Rest::Barrel,
            base: Base::Swivel,
            fab: "fabric-linen",
            wood: "wood-walnut",
            ..L
        },
    ),
    (
        "Whiteabbey Molded Arm Chair",
        Chair {
            w: 25.,
            d: 24.,
            sh: 17.,
            h: 31.,
            t: 2.,
            rest: Rest::Bucket,
            seat: Seat::Saddle,
            hand: Hand::No,
            base: Base::Legs(Leg::Splay),
            fab: "plastic-white",
            wood: "wood-maple",
            ..L
        },
    ),
    (
        "Wing Chair",
        Chair {
            w: 30.,
            d: 32.,
            sh: 18.,
            h: 44.,
            rest: Rest::Wing,
            hand: Hand::Rolled,
            base: Base::Legs(Leg::Turned),
            fab: "fabric-green",
            lean: 0.12,
            ..L
        },
    ),
    (
        "KELLEY Arch-back Chair (slatted seat)",
        Chair {
            w: 23.,
            d: 23.,
            h: 34.,
            t: 1.6,
            seat: Seat::Slats(7),
            rest: Rest::Arch(7),
            hand: Hand::Open,
            base: Base::Legs(Leg::Block),
            wood: "wood-teak",
            ..C
        },
    ),
    (
        "KELLEY Minsk Armchair",
        Chair {
            w: 31.,
            d: 32.,
            h: 28.,
            rest: Rest::Rungs(5),
            hand: Hand::Panel,
            base: Base::Legs(Leg::Block),
            fab: "fabric-gray",
            wood: "wood-teak",
            ..L
        },
    ),
];

const DESK_CHAIRS: &[(&str, Chair)] = &[
    (
        "Adeline Executive Chair",
        Chair {
            w: 27.,
            d: 27.,
            h: 45.,
            t: 4.4,
            rest: Rest::Tuft(3, 4),
            fab: "leather-brown",
            wood: "wood-walnut",
            ..O
        },
    ),
    (
        "Bloomingdale Desk Chair",
        Chair {
            w: 23.,
            d: 23.,
            h: 35.,
            rest: Rest::Barrel,
            hand: Hand::No,
            fab: "velvet-rose",
            wood: "metal-gold",
            ..O
        },
    ),
    (
        "Cruz Mid-Back Desk Chair",
        Chair {
            w: 24.,
            h: 37.,
            rest: Rest::Rungs(6),
            fab: "leather-black",
            ..O
        },
    ),
    (
        "Daoust Office Chairs",
        Chair {
            w: 25.,
            d: 25.,
            h: 41.,
            rest: Rest::Cane,
            fab: "fabric-charcoal",
            wood: "plastic-black",
            ..O
        },
    ),
    (
        "Keon Executive Chair",
        Chair {
            w: 28.,
            d: 28.,
            h: 47.,
            t: 4.4,
            rest: Rest::Puffy,
            fab: "leather-gray",
            ..O
        },
    ),
    (
        "Kingston Desk Chair",
        Chair {
            w: 25.,
            d: 25.,
            h: 38.,
            rest: Rest::Channels(5),
            fab: "leather-cognac",
            wood: "metal-bronze",
            ..O
        },
    ),
    (
        "Murrin Fairport Banker's Chair",
        Chair {
            w: 24.,
            d: 22.,
            h: 36.,
            t: 1.6,
            seat: Seat::Tractor,
            rest: Rest::Arch(7),
            hand: Hand::Open,
            wood: "wood-oak",
            ..O
        },
    ),
    (
        "Newton Aycliffe Desk Chair",
        Chair {
            w: 22.,
            d: 22.,
            h: 34.,
            rest: Rest::Shell,
            hand: Hand::No,
            fab: "fabric-blue",
            ..O
        },
    ),
    (
        "Rabs Desk Chair",
        Chair {
            w: 25.,
            d: 25.,
            h: 40.,
            rest: Rest::Pad,
            fab: "leather-white",
            ..O
        },
    ),
    (
        "Rabs Desk Chair",
        Chair {
            w: 23.,
            d: 23.,
            h: 34.,
            rest: Rest::Low,
            hand: Hand::No,
            seat: Seat::Round,
            fab: "fabric-tweed",
            wood: "metal-black",
            ..O
        },
    ),
    (
        "Respawn RSP-300-RED",
        Chair {
            w: 27.,
            d: 27.,
            h: 49.,
            t: 4.4,
            rest: Rest::Wing,
            fab: "fabric-red",
            wood: "plastic-black",
            ..O
        },
    ),
    (
        "Rybicki Mid-Back Desk Chair",
        Chair {
            w: 24.,
            d: 24.,
            h: 36.,
            rest: Rest::Tuft(4, 2),
            hand: Hand::Loop,
            fab: "fabric-gray",
            ..O
        },
    ),
];

const OTTOMANS: &[(&str, Chair)] = &[
    (
        "Chelsey Ottoman",
        Chair {
            w: 30.,
            d: 24.,
            sh: 18.,
            h: 18.,
            t: 6.,
            seat: Seat::Pad,
            rest: Rest::No,
            base: Base::Legs(Leg::Bun),
            fab: "leather-brown",
            ..C
        },
    ),
    (
        "Rabs West Elm Lounger Ottoman",
        Chair {
            w: 42.,
            d: 30.,
            sh: 16.,
            h: 16.,
            t: 7.,
            rest: Rest::No,
            base: Base::Legs(Leg::Plinth),
            fab: "fabric-white",
            ..C
        },
    ),
    (
        "SM_LeatherOttomon_01a",
        Chair {
            w: 25.,
            d: 25.,
            sh: 17.,
            h: 17.,
            t: 5.,
            rest: Rest::No,
            base: Base::Legs(Leg::Block),
            fab: "leather-cognac",
            ..C
        },
    ),
    (
        "Rabs Stella Ottomon",
        Chair {
            w: 40.,
            d: 32.,
            sh: 16.,
            h: 16.,
            t: 6.5,
            rest: Rest::No,
            base: Base::Legs(Leg::Plinth),
            fab: "fabric-cream",
            ..C
        },
    ),
];

fn seating(c: &mut Catalog, row: Row, n: usize) -> bool {
    if let Some(s) = pick(SOFAS, row.name, n) {
        let sectional = !matches!(s.plan, Plan::Straight);
        let cat = if row.name.starts_with("KELLEY") {
            PATIO
        } else {
            LIVING
        };
        let it = x_item(row, cat)
            .words(if sectional {
                "X18,sofa,sectional,chaise,seating"
            } else {
                "X18,sofa,couch,settee,seating"
            })
            .cost(
                s.w * if s.fab.starts_with("leather") {
                    26.
                } else {
                    17.
                },
            );
        let accent = match s.trim {
            Trim::Nails => "metal-brass",
            Trim::Fringe => "fabric-mustard",
            Trim::Cord => "fabric-charcoal",
            _ => s.fab,
        };
        let fin = [("fabric", s.fab), ("frame", s.wood), ("accent", accent)];
        put(
            c,
            it,
            &fin,
            "Upholstered seating with named arm, back and leg construction",
            |m| sofa(m, s),
        );
        return true;
    }
    let groups: [(
        &'static [(&'static str, Chair)],
        &'static str,
        &'static str,
        f64,
    ); 5] = [
        (DINING_CHAIRS, DINING, "X18,chair,dining,seating", 210.),
        (
            STOOLS,
            "Furniture/Dining",
            "X18,stool,bar stool,counter stool,seating",
            190.,
        ),
        (LOUNGE, LIVING, "X18,chair,armchair,lounge,seating", 780.),
        (
            DESK_CHAIRS,
            OFFICE,
            "X18,chair,desk chair,office,casters",
            320.,
        ),
        (OTTOMANS, LIVING, "X18,ottoman,footstool,seating", 340.),
    ];
    for (list, cat, words, cost) in groups {
        let Some(s) = pick(list, row.name, n) else {
            continue;
        };
        let cat = if row.name.starts_with("KELLEY") {
            PATIO
        } else {
            cat
        };
        let it = x_item(row, cat).words(words).cost(cost).island();
        put(
            c,
            it,
            &[("fabric", s.fab), ("frame", s.wood), ("top", s.wood)],
            "Seat with a specific back, arm and base design",
            |m| {
                chair(m, s);
                if row.name.ends_with("with Table") {
                    m.place(at(24., -2., 0.), 0., |m| {
                        table(
                            m,
                            &Table {
                                w: 26.,
                                d: 22.,
                                h: 35.5,
                                top: Top::Rect(0.5),
                                under: Under::Legs(Leg::Block),
                                ..T
                            },
                        )
                    });
                }
            },
        );
        return true;
    }
    let tuft = match row.name {
        "The Belmont Tuft Stool" => Some((22., 22., 17., 3, 3, "fabric-linen", Leg::Turned)),
        "Tufted Square Stool" => Some((18., 18., 18., 2, 2, "velvet-green", Leg::Taper)),
        "RABS BED BENCH" => Some((54., 19., 19., 7, 2, "fabric-beige", Leg::Cross)),
        _ => None,
    };
    if let Some((w, d, h, cols, rows, fab, leg)) = tuft {
        let bench = w > 50.;
        let it = x_item(row, if bench { BEDROOM } else { LIVING })
            .words("X18,stool,bench,ottoman,tufted,seating")
            .cost(w * 9.)
            .island();
        put(
            c,
            it,
            &[("fabric", fab)],
            "Button tufted seat on an open base",
            |m| {
                legs(m, leg, [-w * 0.5, w * 0.5], [0., d], h - 5.);
                pad(
                    m,
                    "fabric",
                    [-w * 0.5, w * 0.5],
                    [0., d],
                    [h - 5.5, h - 2.],
                    1.2,
                );
                m.place(at(0., 0., h - 2.4), 0., |m| {
                    m.tilt([0.; 3], -FRAC_PI_2, |m| {
                        // The panel is drawn upright, then laid on its back.
                        tufted(
                            m,
                            "fabric",
                            [-w * 0.5 + 0.4, w * 0.5 - 0.4],
                            [0., 2.4],
                            [-d + 0.4, -0.4],
                            cols,
                            rows,
                        );
                    });
                });
            },
        );
        return true;
    }
    let it = |cost: f64| {
        x_item(row, LIVING)
            .words("X18,chair,lounge,seating")
            .cost(cost)
            .island()
    };
    match row.name {
        "Knoll Web Chair" => put(
            c,
            it(1400.),
            &[("frame", "metal-chrome"), ("fabric", "fabric-navy")],
            "Wide shell of woven straps on a tube frame",
            |m| {
                let x = 15.;
                for s in [-1., 1.] {
                    let q = [
                        at(s * x, 3., 38.),
                        at(s * x, 6., 14.),
                        at(s * x, 30., 17.),
                        at(s * x, 31., 15.),
                        at(s * x, 26., 0.5),
                        at(s * x, 4., 0.5),
                        at(s * x, 8., 13.5),
                    ];
                    m.tube("frame", &curve(&q, 3.), 0.5, 6);
                }
                for (y, z) in [(3., 38.), (30., 17.), (4., 0.5), (26., 0.5)] {
                    bar6(m, "frame", at(-x, y, z), at(x, y, z), 0.45);
                }
                for i in 0..9 {
                    let t = i as f64 / 8.;
                    let (y, z) = (lerp(6.8, 29., t), lerp(14.4, 17.4, t));
                    m.block("fabric", [-x, x], [y - 1.05, y + 1.05], [z, z + 0.25]);
                    let (y, z) = (lerp(5.8, 3., t), lerp(16., 37., t));
                    m.block("fabric", [-x, x], [y, y + 0.25], [z - 1., z + 1.]);
                }
                for i in 0..7 {
                    let px = lerp(-12.6, 12.6, i as f64 / 6.);
                    m.run(
                        "fabric",
                        &[
                            [29.8, 17.2],
                            [6.2, 14.2],
                            [3.2, 38.],
                            [3.5, 38.1],
                            [6.5, 14.5],
                            [29.8, 17.5],
                        ],
                        px - 0.9,
                        px + 0.9,
                    );
                }
            },
        ),
        "Karakoo Chair" => put(
            c,
            it(560.),
            &[("frame", "wood-teak"), ("fabric", "leather-tan")],
            "Folding frame with a one piece leather sling",
            |m| {
                for s in [-1., 1.] {
                    bar6(
                        m,
                        "frame",
                        at(s * 12., 2., 33.),
                        at(s * 12., 27., 0.7),
                        0.75,
                    );
                    bar6(
                        m,
                        "frame",
                        at(s * 10.4, 28., 18.),
                        at(s * 10.4, 4., 0.7),
                        0.75,
                    );
                }
                for (y, z) in [(2., 33.), (27., 0.9), (28., 18.), (4., 0.9)] {
                    bar6(m, "frame", at(-12.5, y, z), at(12.5, y, z), 0.7);
                }
                sling(m, "fabric", 9.8, at(0., 2.4, 33.), at(0., 28., 18.4), 9.);
            },
        ),
        "Pod Chair with Blanket" => put(
            c,
            it(950.),
            &[
                ("fabric", "fabric-gray"),
                ("blanket", "fabric-mustard"),
                ("frame", "metal-black"),
            ],
            "Egg shaped shell on a disc base with a folded throw",
            |m| {
                pod(m, 16., 20.);
                m.lathe(
                    "frame",
                    [0., 16.],
                    &[[13., 0.], [13., 0.6], [1.6, 1.4], [1.4, 16.], [4., 19.9]],
                    18,
                );
                m.place(at(0., 14.6, 26.8), 0.12, |m| {
                    sheet(m, "blanket", 5, 6, |u, v| {
                        let (x, t) = ((u - 0.5) * 13., v * 21.);
                        let (y, z) = if t < 12. {
                            (t, 0.)
                        } else {
                            (12. + (t - 12.) * 0.12, 12. - t)
                        };
                        let wave = (u * 9.).sin() * 0.3;
                        (at(x, y + 0.4, z + 0.5 + wave), at(x, y, z))
                    });
                });
            },
        ),
        "Rabs Bean Bag Chair 01a" | "Rabs Bean Bag Chair-02a" => {
            let tall = row.name.ends_with("02a");
            let fin = [("fabric", if tall { "leather-brown" } else { "fabric-navy" })];
            put(
                c,
                it(180.),
                &fin,
                "Loose filled seat with gathered panels",
                |m| {
                    let (w, h) = if tall { (17., 34.) } else { (19., 25.) };
                    sheet_ball(m, w, h, tall);
                    m.ball("fabric", at(0., if tall { 8. } else { 12. }, h - 0.4), 1.3);
                },
            )
        }
        "Rabs Custom Suspension Chair" | "Rabs Suspension Chair" => {
            let custom = row.name.contains("Custom");
            let fin = [
                ("frame", if custom { "metal-black" } else { "wood-ash" }),
                (
                    "fabric",
                    if custom {
                        "fabric-charcoal"
                    } else {
                        "fabric-white"
                    },
                ),
            ];
            put(
                c,
                it(480.).ceiling(),
                &fin,
                "Hanging seat, 78 in from the ceiling hook to its lowest point",
                |m| {
                    if custom {
                        m.hoop("frame", &loop_path(&circle(0., 18., 17., 20), 18.), 0.8, 6);
                        m.hoop("frame", &loop_path(&circle(0., 18., 12., 16), 4.), 0.6, 6);
                        for i in 0..10 {
                            let (s, k) = (TAU * i as f64 / 10.).sin_cos();
                            bar6(
                                m,
                                "frame",
                                at(k * 17., 18. + s * 17., 18.),
                                at(k * 12., 18. + s * 12., 4.),
                                0.35,
                            );
                        }
                        for i in 0..4 {
                            let (s, k) = (FRAC_PI_2 * (i as f64 + 0.5)).sin_cos();
                            bar6(
                                m,
                                "metal",
                                at(k * 17., 18. + s * 17., 18.),
                                at(0., 18., 70.),
                                0.18,
                            );
                        }
                        m.lathe(
                            "fabric",
                            [0., 18.],
                            &[[11.5, 4.4], [14., 6.], [13.5, 9.], [9., 10.]],
                            16,
                        );
                    } else {
                        pod(m, 17., 12.);
                        bar6(m, "metal", at(0., 5., 42.), at(0., 5., 70.), 0.35);
                    }
                    m.lathe(
                        "metal",
                        [0., if custom { 18. } else { 5. }],
                        &[[0.5, 70.], [2.6, 77.2], [2.6, 78.]],
                        12,
                    );
                },
            )
        }
        "Rabs Hammock Chair" => put(
            c,
            it(160.).ceiling(),
            &[("frame", "wood-oak"), ("fabric", "fabric-awning-stripe")],
            "Cloth sling below a wood spreader bar",
            |m| {
                m.rod("frame", at(-20., 10., 52.), at(20., 10., 52.), 0.8);
                sling(m, "fabric", 18., at(0., 9., 50.), at(0., 26., 26.), 14.);
                for s in [-1., 1.] {
                    bar6(m, "hanger", at(s * 19., 10., 52.), at(0., 10., 76.), 0.22);
                    bar6(
                        m,
                        "hanger",
                        at(s * 19., 10., 52.),
                        at(s * 17.8, 26., 26.),
                        0.2,
                    );
                }
                m.disc("metal", at(0., 10., 75.5), at(0., 10., 78.), 1.);
            },
        ),
        "Stella Couch Side" => put(
            c,
            it(700.),
            &[("fabric", "fabric-cream")],
            "Round arm end section for a modular sofa",
            |m| {
                pad(m, "fabric", [-6., 6.], [0., 40.], [1.5, 22.], 5.6);
                m.block("frame", [-5., 5.], [2., 38.], [0., 1.6]);
            },
        ),
        "Spindle Stool Legs" => put(
            c,
            it(70.),
            &[("frame", "wood-maple")],
            "Turned stool base without a seat",
            |m| {
                legs(m, Leg::Turned, [-9., 9.], [0., 18.], 24.);
                for (a, b) in [
                    ([-6.8, 2.2], [6.8, 2.2]),
                    ([-6.8, 15.8], [6.8, 15.8]),
                    ([-6.8, 2.2], [-6.8, 15.8]),
                    ([6.8, 2.2], [6.8, 15.8]),
                ] {
                    bar6(m, "frame", at(a[0], a[1], 9.), at(b[0], b[1], 9.), 0.5);
                    bar6(m, "frame", at(a[0], a[1], 22.4), at(b[0], b[1], 22.4), 0.8);
                }
            },
        ),
        "Astro Turf Top" => put(
            c,
            it(30.).raised(24.),
            &[("fabric", "grass-lush"), ("frame", "wood-pine")],
            "Round turf covered stool top",
            |m| {
                m.lathe("frame", [0., 0.], &[[7., 0.], [7.2, 0.2], [7.2, 1.]], 20);
                m.lathe(
                    "fabric",
                    [0., 0.],
                    &[[7.3, 0.9], [7.5, 1.1], [7.5, 1.7], [7.2, 1.9]],
                    20,
                );
                for i in 0..24 {
                    let (s, k) = (i as f64 * 2.4).sin_cos();
                    let r = 7. * ((i as f64 + 0.5) / 24.).sqrt();
                    leaf(
                        m,
                        "fabric",
                        at(r * k, r * s, 1.8),
                        i as f64,
                        1.2,
                        0.9,
                        0.35,
                        SPEAR,
                        0.,
                    );
                }
            },
        ),
        "Chair Parts 1" => put(
            c,
            it(90.),
            &[("frame", "wood-oak"), ("fabric", "leather-black")],
            "Seat, back rail and four loose legs laid out for assembly",
            |m| {
                pad(m, "fabric", [-10., 10.], [0., 18.], [0., 2.4], 1.5);
                m.place(at(0., 22., 0.), 0., |m| {
                    bowed(m, "frame", 9.5, 0., 4., 0.9, 1.6)
                });
                for i in 0..4 {
                    let y = 27. + i as f64 * 2.6;
                    m.pipe(
                        "frame",
                        &[at(-8., y, 1.1), at(9., y, 0.7)],
                        |i| [1.1, 0.65][i],
                        8,
                        false,
                    );
                }
            },
        ),
        "Desk Chair Bottom" | "5 Star Chair Base" => {
            let r = if row.name.starts_with("Desk") {
                13.
            } else if n == 0 {
                12.
            } else {
                14.
            };
            let fin = [(
                "frame",
                if r == 13. {
                    "plastic-black"
                } else if n == 0 {
                    "metal-chrome"
                } else {
                    "metal-aluminum"
                },
            )];
            put(c, it(75.), &fin, "Five arm swivel base on casters", |m| {
                star_base(m, [0., 0.], r, 14. + (r - 12.), 5);
                m.block(
                    "black",
                    [-3.4, 3.4],
                    [-3.4, 3.4],
                    [13.6 + (r - 12.), 14.4 + (r - 12.)],
                );
                if r == 13. {
                    pad(m, "black", [-9.5, 9.5], [-9., 9.], [15.2, 16.2], 2.);
                    bar6(m, "black", at(3., 0., 14.6), at(9., 1., 14.2), 0.3);
                }
            })
        }
        "Stool Seat-1" => put(
            c,
            it(45.).raised(24.),
            &[("fabric", "wood-walnut")],
            "Dished wood stool seat",
            |m| {
                sheet(m, "fabric", 8, 6, |u, v| {
                    let (s, t) = (u * 2. - 1., v * 2. - 1.);
                    let z = 1.8 - 0.9 * (1. - s * s) * (1. - t * t);
                    let k = 1. - 0.12 * t * t;
                    (at(s * 8.5 * k, t * 6.5, z), at(s * 7.6 * k, t * 5.8, 0.))
                });
            },
        ),
        "Stool Top-2" => put(
            c,
            it(55.).raised(24.),
            &[("fabric", "leather-cognac"), ("frame", "metal-brass")],
            "Round upholstered stool top with a metal band",
            |m| {
                m.lathe(
                    "frame",
                    [0., 0.],
                    &[[7.6, 0.], [8., 0.1], [8., 1.1], [7.6, 1.2]],
                    20,
                );
                m.lathe(
                    "fabric",
                    [0., 0.],
                    &[[7.7, 1.], [7.9, 1.6], [7.5, 2.8], [4.5, 3.4]],
                    20,
                );
                stud(m, "fabric", at(0., 0., 3.3), 0.6);
            },
        ),
        _ => return false,
    }
    true
}
/// Cloth hung between two points, sagging below the straight line.
fn sling(m: &mut Mesh, slot: &'static str, a: f64, p: P3, q: P3, sag: f64) {
    sheet(m, slot, 4, 10, |u, v| {
        let s = u * 2. - 1.;
        let low = sag * (PI * v).sin() * (1. - 0.18 * s * s);
        let (y, z) = (lerp(p[1], q[1], v), lerp(p[2], q[2], v) - low);
        (at(s * a, y + 0.12, z + 0.2), at(s * a, y, z))
    });
}
/// Egg shaped shell with an oval opening toward the room.
fn pod(m: &mut Mesh, r: f64, z0: f64) {
    let h = r * 1.15;
    sheet(m, "fabric", 12, 7, |u, v| {
        let a = PI * 1.5 + (u - 0.5) * PI * 1.35;
        let b = -FRAC_PI_2 * 0.96 + v * PI * 0.92;
        let p = |k: f64| {
            at(
                r * k * b.cos() * a.cos(),
                r + r * k * b.cos() * a.sin(),
                z0 + h * 0.9 + h * k * b.sin(),
            )
        };
        (p(1.), p(0.93))
    });
    m.lathe(
        "fabric",
        [0., r],
        &[
            [r * 0.55, z0 - h * 0.02],
            [r * 0.8, z0 + h * 0.18],
            [r * 0.7, z0 + h * 0.34],
        ],
        14,
    );
}
fn sheet_ball(m: &mut Mesh, w: f64, h: f64, tall: bool) {
    let n = 16;
    let shape: &[(f64, f64, f64)] = if tall {
        &[
            (0.8, 0., 0.),
            (1., 0.14, 0.),
            (0.97, 0.34, -0.05),
            (0.72, 0.55, -0.2),
            (0.6, 0.78, -0.42),
            (0.38, 0.94, -0.5),
            (0.08, 1., -0.52),
        ]
    } else {
        &[
            (0.82, 0., 0.),
            (1., 0.18, 0.),
            (0.98, 0.42, -0.04),
            (0.8, 0.68, -0.14),
            (0.46, 0.9, -0.26),
            (0.1, 1., -0.3),
        ]
    };
    let rings: Vec<Vec<P3>> = shape
        .iter()
        .map(|&(r, z, y)| {
            (0..n)
                .map(|i| {
                    let (s, k) = (TAU * i as f64 / n as f64).sin_cos();
                    let f = r * w * if i % 4 == 0 { 0.94 } else { 1. };
                    at(f * k, w + y * w + f * s, z * h)
                })
                .collect()
        })
        .collect();
    m.loft("fabric", &rings, false);
}

// Tables and desks

#[derive(Clone, Copy, PartialEq)]
enum Top {
    Rect(f64),
    Round,
    Oval,
    Sides(usize),
    Live,
    Planks(usize),
    Tray,
    RoundTray,
    Glass(f64),
    RoundGlass,
    Pill,
}
#[derive(Clone, Copy, PartialEq)]
enum Under {
    Legs(Leg),
    Pedestal,
    Trumpet,
    Trestle,
    CrossX,
    Drum(f64),
    Waterfall,
    Hourglass,
    Slabs,
    Frame,
    Tripod,
    Fluted(usize),
    Discs(usize),
    Facets(usize),
    Offset,
    Cylinders,
    Blades(usize),
    None,
}
#[derive(Clone, Copy)]
struct Table {
    w: f64,
    d: f64,
    h: f64,
    t: f64,
    top: Top,
    under: Under,
    /// Height of a lower shelf, or 0.
    shelf: f64,
    drawers: usize,
    apron: f64,
    over: &'static str,
    base: &'static str,
}
const T: Table = Table {
    w: 48.,
    d: 26.,
    h: 16.,
    t: 1.25,
    top: Top::Rect(0.4),
    under: Under::Legs(Leg::Taper),
    shelf: 0.,
    drawers: 0,
    apron: 0.,
    over: "wood-walnut",
    base: "wood-walnut",
};
fn oval_at(a: f64, b: f64, c: P2, e: f64) -> Vec<P2> {
    oval(&rays(a, b, 3), c, a, b, e)
}
fn table(m: &mut Mesh, t: &Table) {
    let (a, b) = (t.w * 0.5, t.d * 0.5);
    let z = t.h - t.t;
    let mid = [0., b];
    match t.top {
        Top::Rect(r) => pad(m, "top", [-a, a], [0., t.d], [z, t.h], r),
        Top::Glass(r) => m.prism("glass", &rounded(-a, a, 0., t.d, r, 2), z, t.h),
        Top::RoundGlass => m.lathe(
            "glass",
            mid,
            &[[a - 0.2, z], [a, z + 0.15], [a, t.h - 0.1], [a - 0.2, t.h]],
            28,
        ),
        Top::Round => m.lathe(
            "top",
            mid,
            &[
                [a - 0.5, z],
                [a, z + t.t * 0.4],
                [a, t.h - 0.2],
                [a - 0.2, t.h],
            ],
            28,
        ),
        Top::Oval | Top::Pill => {
            let e = if t.top == Top::Oval { 2.2 } else { 3.6 };
            let q = |i: f64, z: f64| lift(&oval_at(a - i, b - i, mid, e), z);
            m.loft(
                "top",
                &[
                    q(0.6, z),
                    q(0., z + t.t * 0.4),
                    q(0., t.h - 0.15),
                    q(0.2, t.h),
                ],
                false,
            );
        }
        Top::Sides(n) => {
            let q = |k: f64, z: f64| -> Vec<P3> {
                circle(0., 0., 1., n)
                    .iter()
                    .map(|p| at(p[0] * a * k, b + p[1] * b * k, z))
                    .collect()
            };
            m.loft(
                "top",
                &[q(0.96, z), q(1., z + t.t * 0.5), q(1., t.h)],
                false,
            );
        }
        Top::Live => {
            let edge =
                |i: usize| ((i as f64 * 1.9).sin() + 0.6 * (i as f64 * 3.7).sin()) * t.d * 0.028;
            let mut q: Vec<P2> = (0..=10)
                .map(|i| [lerp(-a, a, i as f64 / 10.), t.d * 0.05 + edge(i)])
                .collect();
            q.extend(
                (0..=10)
                    .rev()
                    .map(|i| [lerp(-a, a, i as f64 / 10.), t.d * 0.95 + edge(i + 5)]),
            );
            m.prism("top", &q, z, t.h);
        }
        Top::Planks(n) => {
            for i in 0..n {
                let y = lerp(0., t.d, i as f64 / n as f64);
                m.block("top", [-a, a], [y, y + t.d / n as f64 - 0.25], [z, t.h]);
            }
            for x in [-a * 0.7, a * 0.7] {
                m.block(
                    "frame",
                    [x - 1.2, x + 1.2],
                    [1., t.d - 1.],
                    [z - 0.8, z + 0.05],
                );
            }
        }
        Top::Tray => {
            m.block("top", [-a + 0.4, a - 0.4], [0.4, t.d - 0.4], [z, z + 0.7]);
            let q = |i: f64, z: f64| lift(&rect(-a + i, a - i, i, t.d - i), z);
            m.loft(
                "frame",
                &[q(0., z - 0.2), q(0., t.h), q(0.6, t.h), q(0.6, z - 0.2)],
                true,
            );
        }
        Top::RoundTray => {
            m.lathe(
                "top",
                mid,
                &[
                    [a - 0.3, z],
                    [a, z + 0.1],
                    [a, t.h],
                    [a - 0.4, t.h],
                    [a - 0.5, z + 0.5],
                    [0., z + 0.5],
                ],
                26,
            );
        }
    }
    let f = "frame";
    let round = matches!(
        t.top,
        Top::Round | Top::Oval | Top::Sides(_) | Top::RoundTray | Top::RoundGlass
    );
    let k = if round { 0.72 } else { 1. };
    let (x, y) = (
        [-a * k + 0.3, a * k - 0.3],
        [b - b * k + 0.3, b + b * k - 0.3],
    );
    if t.apron > 0. {
        let q = |i: f64, z: f64| {
            if round {
                lift(&oval_at(a * 0.8 - i, b * 0.8 - i, mid, 2.), z)
            } else {
                lift(
                    &rect(
                        x[0] + 1.6 + i,
                        x[1] - 1.6 - i,
                        y[0] + 1.6 + i,
                        y[1] - 1.6 - i,
                    ),
                    z,
                )
            }
        };
        m.loft(
            f,
            &[q(0., z - t.apron), q(0., z), q(0.8, z), q(0.8, z - t.apron)],
            true,
        );
        for i in 0..t.drawers {
            let w = (x[1] - x[0] - 8.) / t.drawers as f64;
            let l = x[0] + 4. + w * i as f64;
            m.block(
                f,
                [l + 0.3, l + w - 0.3],
                [y[1] - 1.7, y[1] - 1.1],
                [z - t.apron + 0.5, z - 0.4],
            );
            m.disc(
                "knob",
                at(l + w * 0.5, y[1] - 1.2, z - t.apron * 0.5),
                at(l + w * 0.5, y[1] - 0.3, z - t.apron * 0.5),
                0.5,
            );
        }
    }
    match t.under {
        Under::Legs(kind) => legs(m, kind, x, y, z),
        Under::Pedestal => {
            let r = a.min(b);
            m.lathe(
                f,
                mid,
                &[
                    [r * 0.62, 0.],
                    [r * 0.62, 0.6],
                    [r * 0.2, 1.6],
                    [r * 0.12, z * 0.3],
                    [r * 0.12, z * 0.8],
                    [r * 0.4, z],
                ],
                20,
            );
        }
        Under::Trumpet => {
            let q = |k: f64, z: f64| lift(&oval_at(a * k, b * k, mid, 2.), z);
            m.loft(
                f,
                &[
                    q(0.6, 0.),
                    q(0.58, 0.5),
                    q(0.26, z * 0.14),
                    q(0.09, z * 0.45),
                    q(0.1, z * 0.75),
                    q(0.32, z),
                ],
                false,
            );
        }
        Under::Trestle => {
            for s in [-1., 1.] {
                let x = s * a * 0.66;
                m.block(f, [x - 1.5, x + 1.5], [b * 0.25, t.d - b * 0.25], [0., 2.2]);
                m.block(f, [x - 1.2, x + 1.2], [b - 3., b + 3.], [2., z - 2.]);
                m.block(
                    f,
                    [x - 1.5, x + 1.5],
                    [b * 0.35, t.d - b * 0.35],
                    [z - 2.2, z],
                );
            }
            m.block(
                f,
                [-a * 0.66, a * 0.66],
                [b - 0.8, b + 0.8],
                [z * 0.3, z * 0.3 + 3.],
            );
        }
        Under::CrossX => {
            for s in [-1., 1.] {
                let x = s * a * 0.74;
                bar6(m, f, at(x, 2., 0.6), at(x, t.d - 2., z - 0.3), 1.1);
                bar6(m, f, at(x, t.d - 2., 0.6), at(x, 2., z - 0.3), 1.1);
            }
            bar6(
                m,
                f,
                at(-a * 0.74, b, z * 0.5),
                at(a * 0.74, b, z * 0.5),
                0.8,
            );
        }
        Under::Drum(k) => {
            let r = a.min(b) * k;
            m.lathe(
                f,
                mid,
                &[[r * 0.96, 0.], [r, 0.4], [r, z - 0.3], [r * 0.96, z]],
                26,
            );
        }
        Under::Waterfall => {
            for s in [-1., 1.] {
                let x = [s * a, s * (a - t.t)];
                m.block("top", ord(x), [0., t.d], [0., z + 0.1]);
            }
        }
        Under::Hourglass => {
            let r = a.min(b);
            m.lathe(
                f,
                mid,
                &[
                    [r * 0.8, 0.],
                    [r * 0.82, 0.8],
                    [r * 0.34, z * 0.5],
                    [r * 0.82, z - 0.8],
                    [r * 0.8, z],
                ],
                22,
            );
        }
        Under::Slabs => {
            for s in [-1., 1.] {
                let x = s * a * 0.6;
                pad(
                    m,
                    f,
                    [x - 2.5, x + 2.5],
                    [t.d * 0.12, t.d * 0.88],
                    [0., z],
                    1.2,
                );
            }
        }
        Under::Frame => {
            for q in [0.45, z - 0.45] {
                for y in [0.8, t.d - 0.8] {
                    m.block(
                        f,
                        [-a + 0.4, a - 0.4],
                        [y - 0.4, y + 0.4],
                        [q - 0.45, q + 0.45],
                    );
                }
                for x in [-a + 0.8, a - 0.8] {
                    m.block(f, [x - 0.4, x + 0.4], [0.8, t.d - 0.8], [q - 0.4, q + 0.4]);
                }
            }
            for x in [-a + 0.8, a - 0.8] {
                for y in [0.8, t.d - 0.8] {
                    m.block(f, [x - 0.41, x + 0.41], [y - 0.41, y + 0.41], [0., z]);
                }
            }
        }
        Under::Tripod => {
            for i in 0..3 {
                let (s, k) = (TAU * i as f64 / 3. + FRAC_PI_2).sin_cos();
                taper(
                    m,
                    f,
                    at(k * a * 0.35, b + s * b * 0.35, z),
                    at(k * a * 0.82, b + s * b * 0.82, 0.),
                    [1.1, 0.7],
                );
            }
            m.hoop(
                f,
                &loop_path(&circle(0., b, a.min(b) * 0.58, 14), z * 0.45),
                0.35,
                5,
            );
        }
        Under::Fluted(n) => {
            let r = a.min(b) * 0.72;
            let q: Vec<P2> = (0..n * 2)
                .map(|i| {
                    let (s, k) = (PI * i as f64 / n as f64).sin_cos();
                    let r = if i % 2 == 0 { r } else { r * 0.92 };
                    [r * k, b + r * s]
                })
                .collect();
            m.prism(f, &q, 0., z);
        }
        Under::Discs(n) => {
            for i in 0..n {
                let r = a.min(b) * [0.5, 0.72, 0.58, 0.8][i % 4];
                let (p, q) = (z * i as f64 / n as f64, z * (i + 1) as f64 / n as f64);
                let g = (q - p) * 0.25;
                m.lathe(
                    f,
                    mid,
                    &[[r * 0.8, p], [r, p + g], [r, q - g], [r * 0.8, q]],
                    18,
                );
            }
        }
        Under::Facets(n) => {
            let ring = |k: f64, turn: f64, z: f64| -> Vec<P3> {
                (0..n)
                    .map(|i| {
                        let (s, c) = (TAU * (i as f64 + turn) / n as f64).sin_cos();
                        at(a * k * c, b + b * k * s, z)
                    })
                    .collect()
            };
            m.loft(
                f,
                &[
                    ring(0.62, 0., 0.),
                    ring(0.98, 0.5, z * 0.5),
                    ring(0.7, 1., z),
                ],
                false,
            );
        }
        Under::Offset => {
            m.lathe(f, mid, &[[a * 0.75, 0.], [a * 0.75, 0.7]], 22);
            m.rod(f, at(-a * 0.6, b, 0.4), at(-a * 0.6, b, z), 0.8);
        }
        Under::Cylinders => {
            for (x, y, r) in [
                (-a * 0.45, b * 0.75, 0.32),
                (a * 0.42, b * 0.7, 0.26),
                (0., b * 1.4, 0.3),
            ] {
                m.lathe(f, [x, y], &[[r * b, 0.], [r * b, z]], 14);
            }
        }
        Under::Blades(n) => {
            for i in 0..n {
                m.place(at(0., b, 0.), PI * i as f64 / n as f64, |m| {
                    let r = a.min(b) * 0.8;
                    m.face(
                        f,
                        &[[-r, 0.], [r, 0.], [r * 0.55, z], [-r * 0.55, z]],
                        -0.5,
                        0.5,
                    );
                });
            }
        }
        Under::None => (),
    }
    if t.shelf > 0. {
        if round {
            m.lathe(
                f,
                mid,
                &[[a * 0.62, t.shelf], [a * 0.64, t.shelf + 0.7]],
                20,
            );
        } else {
            m.block(
                f,
                [x[0] + 1.6, x[1] - 1.6],
                [y[0] + 1.6, y[1] - 1.6],
                [t.shelf, t.shelf + 0.8],
            );
        }
    }
}

const COFFEE: &[(&str, Table)] = &[
    (
        "Adam Coffee Table by CB2",
        Table {
            w: 50.,
            d: 28.,
            h: 14.,
            t: 2.5,
            under: Under::Slabs,
            over: "stone-travertine",
            base: "stone-travertine",
            ..T
        },
    ),
    (
        "Bodene Coffee Table By CB2",
        Table {
            w: 44.,
            d: 44.,
            h: 13.,
            t: 2.,
            top: Top::Round,
            under: Under::Cylinders,
            over: "counter-concrete",
            base: "counter-concrete",
            ..T
        },
    ),
    (
        "BUSKBO Coffee Table",
        Table {
            w: 31.5,
            d: 31.5,
            h: 15.7,
            top: Top::RoundTray,
            under: Under::Legs(Leg::Splay),
            over: "wood-ash",
            base: "wood-ash",
            ..T
        },
    ),
    (
        "Corona Coffee Table",
        Table {
            w: 39.,
            d: 23.6,
            h: 18.,
            t: 1.5,
            under: Under::Legs(Leg::Block),
            apron: 4.,
            drawers: 1,
            over: "wood-pine",
            base: "wood-pine",
            ..T
        },
    ),
    (
        "Elwell Coffee Table By West Elm",
        Table {
            w: 52.,
            d: 30.,
            h: 15.,
            t: 2.,
            top: Top::Pill,
            under: Under::Drum(0.7),
            over: "wood-oak",
            base: "wood-oak",
            ..T
        },
    ),
    (
        "Elwell Single Coffee Table",
        Table {
            w: 36.,
            d: 36.,
            h: 15.,
            t: 2.,
            top: Top::Round,
            under: Under::Drum(0.62),
            over: "wood-oak",
            base: "wood-oak",
            ..T
        },
    ),
    (
        "Estelle Coffee Table By CB2",
        Table {
            w: 48.,
            d: 27.,
            h: 14.5,
            t: 0.6,
            top: Top::Glass(2.),
            under: Under::Frame,
            base: "metal-brass",
            ..T
        },
    ),
    (
        "Rabs Plank Coffee Table",
        Table {
            w: 50.,
            d: 25.,
            h: 17.,
            t: 2.,
            top: Top::Planks(4),
            under: Under::CrossX,
            over: "wood-driftwood",
            base: "metal-black",
            ..T
        },
    ),
    (
        "Rabs West Elm Alexander Coffee Table",
        Table {
            w: 40.,
            d: 40.,
            h: 15.,
            t: 1.5,
            top: Top::Round,
            under: Under::Blades(3),
            over: "stone-marble-white",
            base: "wood-walnut",
            ..T
        },
    ),
    (
        "Rabs West Elm Maddox Coffee Table",
        Table {
            w: 46.,
            d: 24.,
            h: 16.,
            t: 1.4,
            under: Under::Frame,
            shelf: 5.,
            over: "wood-walnut",
            base: "metal-black",
            ..T
        },
    ),
    (
        "Rabs West Elm Monti Coffee Table",
        Table {
            w: 45.,
            d: 45.,
            h: 14.,
            t: 3.,
            top: Top::Rect(3.),
            under: Under::Fluted(18),
            over: "counter-concrete",
            base: "counter-concrete",
            ..T
        },
    ),
    (
        "West Elm Terrace Coffee Table",
        Table {
            w: 42.,
            d: 42.,
            h: 14.,
            t: 1.,
            top: Top::Round,
            under: Under::Legs(Leg::Hairpin),
            shelf: 6.,
            over: "stone-marble-white",
            base: "metal-brass",
            ..T
        },
    ),
    (
        "West Elm Terrace Coffee Table",
        Table {
            w: 54.,
            d: 26.,
            h: 14.,
            t: 1.,
            under: Under::Legs(Leg::Hairpin),
            shelf: 6.,
            over: "stone-marble-white",
            base: "metal-brass",
            ..T
        },
    ),
    (
        "Rabs Coffee Table",
        Table {
            w: 48.,
            d: 24.,
            h: 17.,
            t: 1.6,
            under: Under::Waterfall,
            over: "wood-oak",
            base: "wood-oak",
            shelf: 5.,
            ..T
        },
    ),
    (
        "Harlan Round Coffee Table",
        Table {
            w: 36.,
            d: 36.,
            h: 15.5,
            t: 1.5,
            top: Top::Sides(16),
            under: Under::Legs(Leg::Block),
            apron: 2.5,
            over: "wood-teak",
            base: "wood-teak",
            ..T
        },
    ),
    (
        "KELLEY Tapere Coffee Table",
        Table {
            w: 45.,
            d: 25.,
            h: 15.,
            t: 1.2,
            top: Top::Planks(6),
            under: Under::Legs(Leg::Taper),
            over: "wood-teak",
            base: "wood-teak",
            ..T
        },
    ),
];
const DINING_TABLES: &[(&str, Table)] = &[
    (
        "Amelie 72\" Dining Table",
        Table {
            w: 72.,
            d: 38.,
            h: 30.,
            t: 1.5,
            under: Under::Legs(Leg::Turned),
            apron: 3.5,
            over: "wood-oak",
            base: "paint-alabaster",
            ..T
        },
    ),
    (
        "Davison Table By CB2",
        Table {
            w: 84.,
            d: 40.,
            h: 29.5,
            t: 1.2,
            top: Top::Pill,
            under: Under::Slabs,
            over: "stone-granite-black",
            base: "metal-black",
            ..T
        },
    ),
    (
        "Jalen Table",
        Table {
            w: 60.,
            d: 36.,
            h: 30.,
            t: 0.6,
            top: Top::Glass(1.),
            under: Under::CrossX,
            base: "wood-walnut",
            ..T
        },
    ),
    (
        "Kasey Table By West Elm",
        Table {
            w: 44.,
            d: 44.,
            h: 29.5,
            t: 1.4,
            top: Top::Round,
            under: Under::Blades(2),
            over: "wood-walnut",
            base: "wood-walnut",
            ..T
        },
    ),
    (
        "Kosmas Dining Table",
        Table {
            w: 71.,
            d: 36.,
            h: 30.,
            t: 1.4,
            under: Under::Legs(Leg::Sled),
            over: "wood-oak",
            base: "metal-black",
            ..T
        },
    ),
    (
        "Mesa Cudrada Table",
        Table {
            w: 48.,
            d: 48.,
            h: 30.,
            t: 2.4,
            under: Under::Legs(Leg::Block),
            apron: 4.,
            over: "wood-mahogany",
            base: "wood-mahogany",
            ..T
        },
    ),
    (
        "Natural Wood Table",
        Table {
            w: 78.,
            d: 38.,
            h: 30.,
            t: 2.4,
            top: Top::Live,
            under: Under::Trestle,
            over: "wood-cherry",
            base: "wood-cherry",
            ..T
        },
    ),
    (
        "NORDEN Table",
        Table {
            w: 59.,
            d: 31.5,
            h: 29.,
            t: 1.2,
            under: Under::Legs(Leg::Block),
            apron: 5.,
            drawers: 3,
            over: "wood-pine",
            base: "paint-white",
            ..T
        },
    ),
    (
        "Rabs Finmark CB2",
        Table {
            w: 80.,
            d: 38.,
            h: 29.5,
            t: 1.8,
            top: Top::Planks(3),
            under: Under::Legs(Leg::Cross),
            over: "wood-ash",
            base: "wood-ash",
            ..T
        },
    ),
    (
        "Rabs Terra Table",
        Table {
            w: 54.,
            d: 54.,
            h: 30.,
            t: 1.8,
            top: Top::Round,
            under: Under::Fluted(16),
            over: "stone-travertine",
            base: "stone-travertine",
            ..T
        },
    ),
    (
        "Rabs Terra Table",
        Table {
            w: 82.,
            d: 42.,
            h: 30.,
            t: 1.8,
            top: Top::Oval,
            under: Under::Fluted(16),
            over: "stone-travertine",
            base: "stone-travertine",
            ..T
        },
    ),
    (
        "VIKA Glass Table",
        Table {
            w: 59.,
            d: 29.5,
            h: 29.,
            t: 0.5,
            top: Top::Glass(0.6),
            under: Under::Trestle,
            base: "metal-chrome",
            ..T
        },
    ),
    (
        "Butcher Block Table",
        Table {
            w: 48.,
            d: 26.,
            h: 36.,
            t: 3.,
            top: Top::Planks(8),
            under: Under::Legs(Leg::Block),
            shelf: 9.,
            over: "counter-butcher-block",
            base: "paint-white",
            ..T
        },
    ),
    (
        "KELLEY Calligaris Table",
        Table {
            w: 71.,
            d: 36.,
            h: 29.5,
            t: 1.2,
            top: Top::Planks(7),
            under: Under::Legs(Leg::Splay),
            over: "wood-teak",
            base: "metal-aluminum",
            ..T
        },
    ),
    (
        "KELLEY Round Dining Table",
        Table {
            w: 48.,
            d: 48.,
            h: 29.5,
            t: 1.4,
            top: Top::Round,
            under: Under::Legs(Leg::Block),
            apron: 3.,
            over: "wood-teak",
            base: "wood-teak",
            ..T
        },
    ),
];
const SIDE_TABLES: &[(&str, Table)] = &[
    (
        "Faceted West Elm Table",
        Table {
            w: 15.,
            d: 15.,
            h: 18.,
            t: 1.,
            top: Top::Sides(8),
            under: Under::Facets(8),
            over: "metal-brass",
            base: "metal-brass",
            ..T
        },
    ),
    (
        "Marble Table",
        Table {
            w: 18.,
            d: 18.,
            h: 20.,
            t: 1.2,
            top: Top::Round,
            under: Under::Trumpet,
            over: "stone-marble-white",
            base: "metal-white",
            ..T
        },
    ),
    (
        "Serengeti Side Table",
        Table {
            w: 17.,
            d: 17.,
            h: 21.,
            t: 1.5,
            top: Top::Round,
            under: Under::Hourglass,
            over: "wood-ebony",
            base: "wood-ebony",
            ..T
        },
    ),
    (
        "BLUE DOT TABLE LARGE",
        Table {
            w: 34.,
            d: 34.,
            h: 13.,
            t: 0.9,
            top: Top::Round,
            under: Under::Tripod,
            over: "paint-navy",
            base: "metal-black",
            ..T
        },
    ),
    (
        "BLUE DOT TABLE MEDIUM",
        Table {
            w: 24.,
            d: 24.,
            h: 16.5,
            t: 0.9,
            top: Top::Round,
            under: Under::Tripod,
            over: "paint-blue-gray",
            base: "metal-black",
            ..T
        },
    ),
    (
        "BLUE DOT TABLE TALL",
        Table {
            w: 16.,
            d: 16.,
            h: 22.,
            t: 0.9,
            top: Top::Round,
            under: Under::Tripod,
            over: "paint-sky",
            base: "metal-black",
            ..T
        },
    ),
    (
        "CB2 Cleo Side Table",
        Table {
            w: 16.,
            d: 16.,
            h: 20.,
            t: 1.,
            top: Top::RoundTray,
            under: Under::Discs(4),
            over: "metal-brass",
            base: "metal-brass",
            ..T
        },
    ),
    (
        "FORNBRO Occasional Table",
        Table {
            w: 17.5,
            d: 17.5,
            h: 20.,
            t: 1.,
            top: Top::RoundTray,
            under: Under::Legs(Leg::Splay),
            shelf: 7.,
            over: "metal-black",
            base: "wood-ash",
            ..T
        },
    ),
    (
        "Oxford Marble Side Table by CB2 2019",
        Table {
            w: 14.,
            d: 14.,
            h: 21.,
            t: 1.6,
            top: Top::Round,
            under: Under::Pedestal,
            over: "stone-marble-white",
            base: "stone-marble-white",
            ..T
        },
    ),
    (
        "Albi Side Table By CB2",
        Table {
            w: 18.,
            d: 12.,
            h: 19.,
            t: 1.6,
            top: Top::Pill,
            under: Under::Cylinders,
            over: "stone-granite-black",
            base: "stone-granite-black",
            ..T
        },
    ),
    (
        "Almera Side Table",
        Table {
            w: 20.,
            d: 20.,
            h: 23.,
            t: 1.,
            under: Under::Legs(Leg::Taper),
            apron: 4.,
            drawers: 1,
            shelf: 6.,
            over: "wood-oak",
            base: "wood-oak",
            ..T
        },
    ),
    (
        "Koa Side Table By CB2",
        Table {
            w: 15.,
            d: 15.,
            h: 19.,
            t: 1.8,
            top: Top::Round,
            under: Under::Fluted(12),
            over: "wood-walnut",
            base: "wood-walnut",
            ..T
        },
    ),
    (
        "Martini Side Table By CB2",
        Table {
            w: 12.,
            d: 12.,
            h: 21.,
            t: 0.8,
            top: Top::RoundTray,
            under: Under::Pedestal,
            over: "metal-black",
            base: "metal-black",
            ..T
        },
    ),
    (
        "Saul Side Table By CB2",
        Table {
            w: 16.,
            d: 16.,
            h: 18.,
            t: 1.5,
            top: Top::Rect(0.2),
            under: Under::Waterfall,
            over: "metal-gunmetal",
            base: "metal-gunmetal",
            ..T
        },
    ),
    (
        "Rabs Gold Round End Table",
        Table {
            w: 18.,
            d: 18.,
            h: 23.,
            t: 0.5,
            top: Top::RoundGlass,
            under: Under::Tripod,
            base: "metal-gold",
            ..T
        },
    ),
    (
        "Side Table 1",
        Table {
            w: 20.,
            d: 18.,
            h: 24.,
            t: 1.2,
            under: Under::Legs(Leg::Taper),
            shelf: 8.,
            over: "wood-walnut",
            base: "wood-walnut",
            ..T
        },
    ),
    (
        "Brass Bird CB2",
        Table {
            w: 16.,
            d: 16.,
            h: 21.,
            t: 0.6,
            top: Top::RoundTray,
            under: Under::Offset,
            over: "metal-brass",
            base: "metal-brass",
            ..T
        },
    ),
];
const WORK_TABLES: &[(&str, Table)] = &[
    (
        "Rabs Drafting Desk",
        Table {
            w: 48.,
            d: 30.,
            h: 38.,
            t: 1.2,
            under: Under::None,
            over: "wood-maple",
            base: "metal-black",
            ..T
        },
    ),
    (
        "Daoust Adjustable Desk",
        Table {
            w: 60.,
            d: 30.,
            h: 38.,
            t: 1.1,
            under: Under::None,
            over: "wood-oak",
            base: "metal-white",
            ..T
        },
    ),
    (
        "Rabs 2018 Desk",
        Table {
            w: 66.,
            d: 30.,
            h: 30.,
            t: 1.6,
            under: Under::Slabs,
            over: "wood-walnut",
            base: "metal-black",
            ..T
        },
    ),
    (
        "04504 Interchange Diamond Open-Front Desk",
        Table {
            w: 34.,
            d: 26.,
            h: 29.,
            t: 1.1,
            top: Top::Sides(4),
            under: Under::None,
            over: "wood-maple",
            base: "metal-chrome",
            ..T
        },
    ),
    (
        "Fellows Console Table",
        Table {
            w: 54.,
            d: 15.,
            h: 31.,
            t: 1.4,
            under: Under::Frame,
            shelf: 6.,
            over: "wood-oak",
            base: "metal-black",
            ..T
        },
    ),
];

fn tables(c: &mut Catalog, row: Row, n: usize) -> bool {
    let groups: [(
        &'static [(&'static str, Table)],
        &'static str,
        &'static str,
        f64,
    ); 4] = [
        (COFFEE, LIVING, "X18,coffee table,table,living room", 390.),
        (
            DINING_TABLES,
            DINING,
            "X18,dining table,table,kitchen",
            850.,
        ),
        (
            SIDE_TABLES,
            LIVING,
            "X18,side table,end table,nesting table,plant stand",
            190.,
        ),
        (
            WORK_TABLES,
            OFFICE,
            "X18,desk,console,work table,office",
            520.,
        ),
    ];
    for (table_rows, cat, words, cost) in groups {
        let Some(t) = pick(table_rows, row.name, n) else {
            continue;
        };
        let cat = match row.name {
            s if s.starts_with("KELLEY") || s.starts_with("Harlan") => PATIO,
            "Fellows Console Table" => LIVING,
            "Rabs Gold Round End Table" | "Side Table 1" => BEDROOM,
            _ => cat,
        };
        let it = x_item(row, cat).words(words).cost(cost).island();
        put(
            c,
            it,
            &[("top", t.over), ("frame", t.base)],
            "Table with its own top shape and base design",
            |m| {
                let (a, d, z) = (t.w * 0.5, t.d, t.h - t.t);
                match row.name {
                    "Rabs Drafting Desk" => {
                        m.tilt(at(0., 2., 38.), 0., |m| {
                            // Board falls toward the seated side.
                            m.tilt([0.; 3], 0.24, |m| {
                                pad(m, "top", [-a, a], [0., d], [-1.2, 0.], 0.3);
                                m.block("frame", [-a, a], [d - 0.2, d + 0.8], [-1.4, 0.7]);
                                m.block(
                                    "steel",
                                    [-a + 3., a - 3.],
                                    [d * 0.6, d * 0.6 + 2.],
                                    [-0.02, 0.2],
                                );
                            });
                        });
                        for s in [-1., 1.] {
                            let x = s * (a - 6.);
                            m.block("frame", [x - 1.2, x + 1.2], [2., d - 3.], [0., 2.]);
                            bar6(m, "frame", at(x, 5., 1.5), at(x, 16., 32.), 1.);
                            bar6(m, "frame", at(x, d - 5., 1.5), at(x, 12., 33.), 1.);
                        }
                        bar6(m, "frame", at(-a + 6., 10., 14.), at(a - 6., 10., 14.), 0.8);
                    }
                    "Daoust Adjustable Desk" => {
                        table(m, t);
                        for s in [-1., 1.] {
                            let x = s * (a - 9.);
                            m.block("frame", [x - 1.6, x + 1.6], [2., d - 2.], [0., 1.6]);
                            m.block(
                                "frame",
                                [x - 1.6, x + 1.6],
                                [d * 0.5 - 1.4, d * 0.5 + 1.4],
                                [1.5, 20.],
                            );
                            m.block(
                                "steel",
                                [x - 1.2, x + 1.2],
                                [d * 0.5 - 1., d * 0.5 + 1.],
                                [19.8, z],
                            );
                        }
                        m.block(
                            "frame",
                            [-a + 9., a - 9.],
                            [d * 0.5 - 1.2, d * 0.5 + 1.2],
                            [z - 2.4, z],
                        );
                        m.block(
                            "black",
                            [a - 16., a - 12.],
                            [d - 2., d - 0.2],
                            [z - 0.8, z + 0.02],
                        );
                    }
                    "Rabs 2018 Desk" => {
                        table(m, t);
                        m.block("top", [a * 0.3, a - 1.5], [3., d - 2.], [z - 5., z + 0.05]);
                        m.block(
                            "knob",
                            [a * 0.55, a * 0.75],
                            [d - 2.1, d - 1.6],
                            [z - 2.9, z - 2.3],
                        );
                    }
                    "04504 Interchange Diamond Open-Front Desk" => {
                        table(m, t);
                        let b = d * 0.5;
                        for (x, y) in [
                            (-a * 0.62, b),
                            (a * 0.62, b),
                            (0., b - b * 0.62),
                            (0., b + b * 0.62),
                        ] {
                            m.rod("frame", at(x, y, 1.), at(x, y, z), 0.55);
                            m.lathe("black", [x, y], &[[0.8, 0.], [0.9, 0.4], [0.6, 1.1]], 10);
                        }
                        let q: Vec<P2> =
                            vec![[-a * 0.55, b], [0., b * 0.45], [a * 0.55, b], [0., b * 1.2]];
                        m.prism("black", &q, z - 5., z - 4.5);
                    }
                    "Brass Bird CB2" => {
                        table(m, t);
                        m.pipe(
                            "frame",
                            &curve(
                                &[
                                    at(-3.4, 8., z + 0.8),
                                    at(0., 8., z + 1.8),
                                    at(2.4, 8., z + 3.2),
                                ],
                                2.,
                            ),
                            |i| [0.2, 0.9, 1.1, 1.0, 0.8][i],
                            8,
                            false,
                        );
                        m.pipe(
                            "frame",
                            &[at(2.2, 8., z + 3.1), at(4.2, 8., z + 3.3)],
                            |i| [0.7, 0.05][i],
                            8,
                            false,
                        );
                    }
                    _ => table(m, t),
                }
            },
        );
        return true;
    }
    let it = x_item(row, LIVING)
        .words("X18,table,stump,recreation")
        .cost(260.)
        .island();
    match row.name {
        "Rabs Tree Stump Table" => put(
            c,
            it,
            &[("top", "wood-oak")],
            "Solid trunk section with bark, growth rings and root flare",
            |m| {
                let ring = |r: f64, z: f64| -> Vec<P3> {
                    (0..18)
                        .map(|i| {
                            let v = TAU * i as f64 / 18.;
                            let r = r * (1. + 0.05 * (v * 3.).sin() + 0.035 * (v * 7.).cos());
                            at(r * v.cos(), 9. + r * v.sin(), z)
                        })
                        .collect()
                };
                m.loft(
                    "bark",
                    &[ring(9.6, 0.), ring(8.4, 2.5), ring(7.8, 9.), ring(8., 17.)],
                    false,
                );
                m.loft("top", &[ring(7.6, 16.9), ring(7.4, 17.3)], false);
                for r in [2., 4., 5.8] {
                    m.loft(
                        "bark",
                        &[
                            ring(r, 17.25),
                            ring(r, 17.36),
                            ring(r - 0.12, 17.36),
                            ring(r - 0.12, 17.25),
                        ],
                        true,
                    );
                }
            },
        ),
        "Rabs Poker Table Top" => put(
            c,
            it.raised(30.),
            &[
                ("fabric", "fabric-green"),
                ("frame", "leather-black"),
                ("top", "wood-mahogany"),
            ],
            "Eight place octagonal playing surface with cup holders",
            |m| {
                let ring = |r: f64, z: f64| lift(&circle(0., 24., r, 8), z);
                m.loft(
                    "top",
                    &[ring(23., 0.), ring(24., 0.8), ring(24., 1.4)],
                    false,
                );
                m.loft("fabric", &[ring(17.5, 1.3), ring(17.5, 1.6)], false);
                m.loft(
                    "frame",
                    &[
                        ring(24., 1.3),
                        ring(23.6, 2.4),
                        ring(21.6, 2.4),
                        ring(21., 1.3),
                    ],
                    true,
                );
                for i in 0..8 {
                    let (s, k) = (TAU * (i as f64 + 0.5) / 8.).sin_cos();
                    m.lathe(
                        "steel",
                        [k * 18., 24. + s * 18.],
                        &[[1.7, 1.35], [1.7, 1.8], [1.4, 1.8], [1.3, 1.4]],
                        12,
                    );
                }
            },
        ),
        "Classic Oak Pool Table" => put(
            c,
            it.cost(3200.),
            &[
                ("top", "wood-oak"),
                ("fabric", "fabric-green"),
                ("frame", "wood-oak"),
            ],
            "Eight foot table with six pockets, balls and a cue",
            |m| {
                let (a, d) = (50., 56.);
                m.block("frame", [-a + 2., a - 2.], [2., d - 2.], [22., 29.4]);
                m.block("fabric", [-a + 5., a - 5.], [5., d - 5.], [29.3, 30.]);
                let q = |i: f64, z: f64| lift(&rounded(-a + i, a - i, i, d - i, 5., 2), z);
                m.loft(
                    "top",
                    &[
                        q(0., 27.),
                        q(0., 31.6),
                        q(4.4, 31.6),
                        q(5.6, 30.8),
                        q(5.6, 29.6),
                        q(3., 27.),
                    ],
                    true,
                );
                for x in [-a + 5.4, 0., a - 5.4] {
                    for y in [5.4, d - 5.4] {
                        m.lathe("black", [x, y], &[[2.4, 29.9], [2.4, 31.75]], 12);
                    }
                }
                for x in [-a + 9., a - 9.] {
                    for y in [10., d - 10.] {
                        m.lathe(
                            "frame",
                            [x, y],
                            &[
                                [3., 0.],
                                [3.6, 1.6],
                                [2., 4.],
                                [4.2, 14.],
                                [3.2, 18.],
                                [4.4, 19.],
                                [4.4, 22.1],
                            ],
                            10,
                        );
                    }
                }
                for i in 0..6usize {
                    let r = [0, 1, 1, 2, 2, 2][i];
                    let k = [0., -0.5, 0.5, -1., 0., 1.][i];
                    let slot = [
                        "paint-yellow",
                        "paint-blue",
                        "paint-red",
                        "paint-plum",
                        "paint-black",
                        "paint-green",
                    ][i];
                    m.ball(slot, at(20. + r as f64 * 2., d * 0.5 + k * 2.3, 31.1), 1.12);
                }
                m.ball("dish", at(-22., d * 0.5, 31.1), 1.12);
                m.pipe(
                    "top",
                    &[at(-32., 12., 31.), at(20., 18., 31.)],
                    |i| [0.55, 0.25][i],
                    8,
                    false,
                );
            },
        ),
        _ => return false,
    }
    true
}

// Storage, beds and bedding

#[derive(Clone, Copy, PartialEq)]
enum Fill {
    Drawers,
    Doors,
    Open,
    DrawersOverDoors,
    DoorsBesideDrawers,
    Baskets,
}
#[derive(Clone, Copy, PartialEq)]
enum Pull {
    Knob,
    Bar,
    Slot,
    Ring,
}
#[derive(Clone, Copy)]
struct Case {
    w: f64,
    d: f64,
    h: f64,
    cols: usize,
    rows: usize,
    fill: Fill,
    pull: Pull,
    leg: Leg,
    lh: f64,
    top: f64,
    wood: &'static str,
    front: &'static str,
    metal: &'static str,
}
const B: Case = Case {
    w: 36.,
    d: 18.,
    h: 34.,
    cols: 1,
    rows: 3,
    fill: Fill::Drawers,
    pull: Pull::Bar,
    leg: Leg::Taper,
    lh: 5.,
    top: 1.,
    wood: "wood-walnut",
    front: "wood-walnut",
    metal: "metal-brass",
};
fn case(m: &mut Mesh, c: &Case) {
    let a = c.w * 0.5;
    let z1 = c.h - c.top;
    if c.lh > 0. {
        legs(m, c.leg, [-a + 0.4, a - 0.4], [0.4, c.d - 0.6], c.lh);
    }
    pad(
        m,
        "frame",
        [-a - 0.4, a + 0.4],
        [0., c.d + 0.4],
        [z1, c.h],
        0.4,
    );
    let open = matches!(c.fill, Fill::Open | Fill::Baskets);
    if open {
        m.block("frame", [-a, a], [0., 0.5], [c.lh, z1]);
        for i in 0..=c.cols {
            let x = lerp(-a + 0.4, a - 0.4, i as f64 / c.cols as f64);
            m.block("frame", [x - 0.4, x + 0.4], [0.4, c.d], [c.lh, z1 + 0.05]);
        }
        for j in 0..c.rows {
            let z = lerp(c.lh, z1, j as f64 / c.rows as f64);
            m.block("frame", [-a, a], [0.4, c.d - 0.2], [z, z + 0.8]);
        }
    } else {
        m.block("frame", [-a, a], [0., c.d - 0.8], [c.lh, z1 + 0.05]);
    }
    let pull = |m: &mut Mesh, x: f64, z: f64, w: f64| {
        let y = c.d;
        match c.pull {
            Pull::Knob => m.tube("knob", &[at(x, y - 0.1, z), at(x, y + 0.9, z)], 0.55, 8),
            Pull::Bar => {
                let l = (w * 0.16).clamp(1.5, 5.);
                m.block(
                    "knob",
                    [x - l, x + l],
                    [y + 0.5, y + 0.9],
                    [z - 0.2, z + 0.2],
                );
                for s in [-0.8, 0.8] {
                    m.block(
                        "knob",
                        [x + s * l - 0.2, x + s * l + 0.2],
                        [y - 0.1, y + 0.6],
                        [z - 0.18, z + 0.18],
                    );
                }
            }
            Pull::Slot => m.block(
                "black",
                [x - w * 0.12, x + w * 0.12],
                [y - 0.05, y + 0.06],
                [z - 0.5, z + 0.5],
            ),
            Pull::Ring => {
                m.tube(
                    "knob",
                    &[at(x, y - 0.1, z + 0.8), at(x, y + 0.4, z + 0.8)],
                    0.6,
                    8,
                );
                let ring: Vec<P3> = circle(x, z, 0.9, 10)
                    .iter()
                    .map(|p| at(p[0], y + 0.4, p[1]))
                    .collect();
                m.hoop("knob", &ring, 0.14, 4);
            }
        }
    };
    let panel = |m: &mut Mesh, x: P2, z: P2, door: Option<f64>| {
        m.block(
            "body",
            [x[0] + 0.15, x[1] - 0.15],
            [c.d - 0.9, c.d],
            [z[0] + 0.15, z[1] - 0.15],
        );
        let mid = [(x[0] + x[1]) * 0.5, (z[0] + z[1]) * 0.5];
        if let Some(s) = door {
            if x[1] - x[0] > 10. && z[1] - z[0] > 12. {
                let q = |i: f64| {
                    rect(
                        x[0] + 1.6 + i,
                        x[1] - 1.6 - i,
                        z[0] + 1.6 + i,
                        z[1] - 1.6 - i,
                    )
                };
                m.border("body", &q(0.), &q(0.5), c.d - 0.1, c.d + 0.2);
            }
            pull(m, if s < 0. { x[0] + 1.4 } else { x[1] - 1.4 }, mid[1], 3.);
        } else if x[1] - x[0] > 34. {
            for s in [-0.28, 0.28] {
                pull(m, mid[0] + s * (x[1] - x[0]), mid[1], 18.);
            }
        } else {
            pull(m, mid[0], mid[1], x[1] - x[0]);
        }
    };
    let cell = |i: usize| {
        [
            lerp(-a + 0.4, a - 0.4, i as f64 / c.cols as f64),
            lerp(-a + 0.4, a - 0.4, (i + 1) as f64 / c.cols as f64),
        ]
    };
    let (z0, z2) = (c.lh + 0.4, z1 - 0.3);
    let level = |j: usize, n: usize, p: f64, q: f64| {
        [
            lerp(p, q, j as f64 / n as f64),
            lerp(p, q, (j + 1) as f64 / n as f64),
        ]
    };
    for i in 0..c.cols {
        let x = cell(i);
        let side = if i % 2 == 0 { 1. } else { -1. };
        match c.fill {
            Fill::Drawers => (0..c.rows).for_each(|j| panel(m, x, level(j, c.rows, z0, z2), None)),
            Fill::Doors => panel(m, x, [z0, z2], Some(side)),
            Fill::DrawersOverDoors => {
                let cut = lerp(z0, z2, 0.72);
                panel(m, x, [z0, cut], Some(side));
                panel(m, x, [cut, z2], None);
            }
            Fill::DoorsBesideDrawers => {
                if i == 0 || i + 1 == c.cols {
                    panel(m, x, [z0, z2], Some(if i == 0 { 1. } else { -1. }));
                } else {
                    (0..c.rows).for_each(|j| panel(m, x, level(j, c.rows, z0, z2), None));
                }
            }
            Fill::Baskets => {
                for j in 0..c.rows {
                    let z = level(j, c.rows, c.lh, z1);
                    pad(
                        m,
                        "wicker",
                        [x[0] + 0.8, x[1] - 0.8],
                        [1., c.d - 0.6],
                        [z[0] + 0.85, lerp(z[0], z[1], 0.72)],
                        0.8,
                    );
                }
            }
            Fill::Open => (),
        }
    }
}

const CASES: &[(&str, (&str, Case))] = &[
    (
        "Bluffstone 4 Drawer Chest",
        (
            BEDROOM,
            Case {
                w: 32.,
                d: 18.,
                h: 42.,
                rows: 4,
                pull: Pull::Knob,
                leg: Leg::Bun,
                lh: 4.,
                wood: "wood-oak",
                front: "wood-oak",
                metal: "metal-bronze",
                ..B
            },
        ),
    ),
    (
        "Rabs Blorange Dresser",
        (
            BEDROOM,
            Case {
                w: 60.,
                d: 19.,
                h: 32.,
                cols: 3,
                rows: 3,
                leg: Leg::Splay,
                lh: 7.,
                wood: "paint-navy",
                front: "paint-coral",
                ..B
            },
        ),
    ),
    (
        "BJURSTA Sideboard",
        (
            DINING,
            Case {
                w: 55.,
                d: 19.7,
                h: 35.4,
                cols: 3,
                rows: 3,
                fill: Fill::DoorsBesideDrawers,
                leg: Leg::Block,
                lh: 5.,
                wood: "wood-ebony",
                front: "wood-ebony",
                metal: "metal-brushed",
                ..B
            },
        ),
    ),
    (
        "BONDE Sideboard",
        (
            LIVING,
            Case {
                w: 71.,
                d: 16.5,
                h: 25.,
                cols: 4,
                fill: Fill::DrawersOverDoors,
                leg: Leg::Plinth,
                lh: 2.5,
                pull: Pull::Slot,
                wood: "wood-oak",
                front: "paint-white",
                ..B
            },
        ),
    ),
    (
        "Rabs Ikea Modded Filing Cabinet",
        (
            OFFICE,
            Case {
                w: 31.5,
                d: 19.,
                h: 28.,
                cols: 2,
                rows: 3,
                leg: Leg::Caster,
                lh: 3.,
                pull: Pull::Slot,
                wood: "paint-white",
                front: "wood-maple",
                ..B
            },
        ),
    ),
    (
        "FIRA Drawers, Mini",
        (
            DECOR,
            Case {
                w: 14.,
                d: 9.8,
                h: 13.4,
                cols: 3,
                rows: 4,
                lh: 0.,
                top: 0.5,
                pull: Pull::Slot,
                wood: "wood-pine",
                front: "wood-pine",
                ..B
            },
        ),
    ),
    (
        "keller_sample_cab1",
        (
            OFFICE,
            Case {
                w: 30.,
                d: 21.,
                h: 36.,
                cols: 2,
                fill: Fill::DrawersOverDoors,
                leg: Leg::Plinth,
                lh: 4.,
                top: 1.5,
                wood: "cabinet-maple",
                front: "cabinet-maple",
                metal: "metal-brushed",
                ..B
            },
        ),
    ),
    (
        "Kelley's Shelving Unit",
        (
            LIVING,
            Case {
                w: 48.,
                d: 14.,
                h: 72.,
                cols: 3,
                rows: 5,
                fill: Fill::Baskets,
                leg: Leg::Plinth,
                lh: 3.,
                wood: "paint-white",
                front: "paint-white",
                ..B
            },
        ),
    ),
];

fn storage(c: &mut Catalog, row: Row, n: usize) -> bool {
    if let Some((cat, s)) = pick(CASES, row.name, n) {
        let mini = s.h < 14.;
        let mut it = x_item(row, cat)
            .words("X18,storage,cabinet,dresser,drawers,sideboard")
            .cost(s.w * s.h * 0.28);
        if mini {
            it = it.raised(30.);
        }
        put(
            c,
            it,
            &[("frame", s.wood), ("body", s.front), ("knob", s.metal)],
            "Casework with its own front layout, pulls and base",
            |m| {
                case(m, s);
                if row.name.starts_with("keller") {
                    // Sample chips on the top.
                    for i in 0..5 {
                        let x = -11. + i as f64 * 5.5;
                        let slot = [
                            "paint-sage",
                            "paint-navy",
                            "wood-oak",
                            "wood-walnut",
                            "paint-greige",
                        ][i];
                        m.tilt(at(x, 6., 36.), -0.3, |m| {
                            m.block(slot, [-2.2, 2.2], [0., 0.6], [0., 6.])
                        });
                    }
                }
            },
        );
        return true;
    }
    let it = x_item(row, LIVING)
        .words("X18,storage,armoire,wardrobe,cabinet")
        .cost(1500.);
    match row.name {
        "Margot Armoire Scan" => put(
            c,
            it,
            &[("frame", "wood-ash"), ("body", "wood-ash")],
            "Two door armoire with an arched crown and a base drawer",
            |m| {
                let k = Case {
                    w: 46.,
                    d: 22.,
                    h: 68.,
                    cols: 2,
                    fill: Fill::Doors,
                    leg: Leg::Turned,
                    lh: 6.,
                    pull: Pull::Ring,
                    ..B
                };
                case(m, &k);
                let mut q = vec![[-23.4, 67.9], [23.4, 67.9]];
                q.extend((0..=12).map(|i| {
                    let t = 1. - i as f64 / 6.;
                    [t * 23.4, 69. + 8. * (1. - t * t)]
                }));
                m.face("frame", &q, 0.5, 21.5);
                m.block("body", [-21., 21.], [21., 22.4], [7., 14.]);
            },
        ),
        "Rabs Ornate Armoire" => put(
            c,
            it.cost(2800.),
            &[
                ("frame", "wood-mahogany"),
                ("body", "wood-cherry"),
                ("knob", "metal-gold"),
            ],
            "Three door armoire with columns, crown steps and a carved crest",
            |m| {
                let k = Case {
                    w: 66.,
                    d: 24.,
                    h: 80.,
                    cols: 3,
                    fill: Fill::DrawersOverDoors,
                    leg: Leg::Bun,
                    lh: 5.,
                    pull: Pull::Ring,
                    ..B
                };
                case(m, &k);
                for (i, z) in [80., 81.6, 83.4].into_iter().enumerate() {
                    let g = i as f64 * 1.1;
                    m.block(
                        "frame",
                        [-33.6 - g, 33.6 + g],
                        [0., 24.6 + g],
                        [z - 0.05, z + 1.8],
                    );
                }
                for x in [-32.4, -11., 11., 32.4] {
                    m.lathe(
                        "knob",
                        [x, 24.6],
                        &[[1.1, 6.], [0.8, 8.], [0.7, 40.], [0.8, 74.], [1.2, 78.]],
                        8,
                    );
                }
                for i in 0..7 {
                    let v = PI * i as f64 / 6.;
                    m.pipe(
                        "knob",
                        &[
                            at(0., 22., 85.4),
                            at(9. * v.cos(), 23., 85.6 + 7. * v.sin()),
                        ],
                        |j| [1.2, 0.5][j],
                        6,
                        false,
                    );
                }
            },
        ),
        "SAMBLE FLOORING DISPLAY" => put(
            c,
            it.cost(420.),
            &[("frame", "metal-black")],
            "Slanted showroom rack with twelve flooring samples",
            |m| {
                for s in [-1., 1.] {
                    m.run(
                        "frame",
                        &[[0., 0.], [26., 0.], [26., 6.], [8., 72.], [0., 72.]],
                        s * 25. - 0.8,
                        s * 25. + 0.8,
                    );
                }
                let woods = [
                    "wood-oak",
                    "wood-walnut",
                    "wood-maple",
                    "wood-cherry",
                    "wood-ash",
                    "wood-ebony",
                ];
                for j in 0..4 {
                    let z = 8. + j as f64 * 15.;
                    let y = 24. - (z - 6.) * 18. / 66.;
                    m.block("frame", [-24.4, 24.4], [1., y], [z - 1.2, z - 0.2]);
                    m.tilt(at(0., y - 3., z - 0.3), -0.27, |m| {
                        for i in 0..3 {
                            let x = -23. + i as f64 * 15.7;
                            m.block(woods[(i + j * 2) % 6], [x, x + 14.4], [0., 0.6], [0., 12.5]);
                        }
                    });
                }
            },
        ),
        "The Belmont Floating Shelf Wall Feature (Interior)" => put(
            c,
            it.wall(30.).cost(620.),
            &[("frame", "wood-oak"), ("body", "paint-greige")],
            "Panelled wall feature with three staggered floating shelves",
            |m| {
                m.block("body", [-36., 36.], [0., 0.75], [0., 60.]);
                for i in 0..5 {
                    let x = -30. + i as f64 * 15.;
                    m.block("frame", [x - 0.8, x + 0.8], [0.7, 1.3], [0., 60.]);
                }
                for (x0, x1, z) in [(-33., 15., 10.), (-15., 33., 27.), (-33., 9., 44.)] {
                    pad(m, "frame", [x0, x1], [0.7, 10.], [z, z + 2.2], 0.3);
                }
                things(
                    m,
                    &[
                        ("books", -22., 6., 12.2, 9., 9.),
                        ("vase", 14., 5.5, 29.2, 5., 11.),
                        ("bowl", -6., 6., 46.2, 8., 3.),
                    ],
                );
            },
        ),
        "Rabs Live-Edge-1" => put(
            c,
            x_item(row, STORAGE)
                .words("X18,shelf,live edge,wood")
                .wall(54.)
                .cost(180.),
            &[("top", "wood-walnut"), ("frame", "metal-black")],
            "Live edge shelf on two steel brackets",
            |m| {
                let mut q = vec![[-24., 0.], [24., 0.]];
                q.extend((0..=10).map(|i| {
                    [
                        24. - 4.8 * i as f64,
                        9.4 + (i as f64 * 2.1).sin() * 0.7 + (i as f64 * 0.9).cos() * 0.5,
                    ]
                }));
                m.prism("top", &q, 6., 8.);
                for x in [-15., 15.] {
                    m.block("frame", [x - 0.8, x + 0.8], [0., 0.3], [0., 6.]);
                    m.block("frame", [x - 0.8, x + 0.8], [0.2, 7.5], [5.6, 6.05]);
                    bar6(m, "frame", at(x, 0.4, 0.8), at(x, 6.6, 5.7), 0.3);
                }
            },
        ),
        _ => return false,
    }
    true
}

#[derive(Clone, Copy, PartialEq)]
enum Head {
    None,
    Panel,
    Slats(usize),
    Tuft(usize, usize),
    Arch,
    Sleigh,
    Shelter,
    Posts,
}
#[derive(Clone, Copy)]
struct Bed {
    w: f64,
    l: f64,
    head: Head,
    hh: f64,
    foot: f64,
    rail: f64,
    leg: Leg,
    mat: f64,
    /// 0 sheets only, 1 folded cover, 2 full duvet, 3 end throw as well.
    cover: usize,
    pillows: usize,
    wood: &'static str,
    fab: &'static str,
    bedding: &'static str,
}
const D: Bed = Bed {
    w: 76.,
    l: 80.,
    head: Head::Panel,
    hh: 44.,
    foot: 0.,
    rail: 13.,
    leg: Leg::Block,
    mat: 10.,
    cover: 2,
    pillows: 4,
    wood: "wood-walnut",
    fab: "fabric-linen",
    bedding: "fabric-white",
};
fn duvet(m: &mut Mesh, slot: &'static str, w: f64, y: P2, z: f64, drop: f64, loft: f64) {
    sheet(m, slot, 12, 8, |u, v| {
        // The first and last sixth of the width hang over the edges.
        let s = u * 2. - 1.;
        let edge = 0.72;
        let out = ((s.abs() - edge) / (1. - edge)).max(0.);
        let x = s.signum() * (s.abs().min(edge) / edge * w * 0.5 + if out > 0. { 0.6 } else { 0. });
        let down = out * drop;
        let puff = loft * (0.72 + 0.28 * (u * PI * 5.).sin() * (v * PI * 4.).cos());
        let py = lerp(y[0], y[1], v);
        if out > 0. {
            (
                at(x + s.signum() * puff * 0.55, py, z + loft * 0.4 - down),
                at(x, py, z - down - 0.02),
            )
        } else {
            (at(x, py, z + puff), at(x, py, z))
        }
    });
}
fn bed(m: &mut Mesh, b: &Bed) {
    let a = b.w * 0.5 + 1.5;
    let y0 = if b.head == Head::None { 0. } else { 3. };
    let end = y0 + b.l + 1.5;
    let base = b.rail - 6.;
    if b.rail > 0. {
        for x in [[-a, -a + 1.5], [a - 1.5, a]] {
            m.block("frame", x, [y0 - 0.5, end], [base, b.rail]);
        }
        m.block("frame", [-a, a], [end - 1.5, end], [base, b.rail]);
        for i in 0..7 {
            let y = lerp(y0 + 3., end - 6., i as f64 / 6.);
            m.block(
                "frame",
                [-a + 1., a - 1.],
                [y, y + 3.],
                [b.rail - 3.8, b.rail - 3.],
            );
        }
        legs(m, b.leg, [-a + 0.3, a - 0.3], [y0, end - 0.3], base + 0.1);
    }
    let deck = if b.rail > 0. { b.rail - 3. } else { 0. };
    let top = deck + b.mat;
    if b.mat > 0. {
        mattress(m, [-b.w * 0.5, b.w * 0.5], [y0, y0 + b.l], [deck, top]);
    }
    match b.head {
        Head::None => (),
        Head::Panel => {
            m.block("frame", [-a, a], [0.4, 2.2], [0., b.hh]);
            pad(
                m,
                "frame",
                [-a - 0.6, a + 0.6],
                [0., 2.8],
                [b.hh - 0.1, b.hh + 1.4],
                0.4,
            );
            for s in [-0.5, 0.5] {
                let q = |i: f64| {
                    rect(
                        s * a - a * 0.44 + i,
                        s * a + a * 0.44 - i,
                        b.rail + 5. + i,
                        b.hh - 2.5 - i,
                    )
                };
                m.border("frame", &q(0.), &q(0.8), 2.1, 2.7);
            }
        }
        Head::Slats(n) => {
            for x in [-a, a - 2.] {
                m.block("frame", [x, x + 2.], [0.3, 2.3], [0., b.hh]);
            }
            for i in 0..n {
                let z = lerp(b.rail, b.hh, (i as f64 + 0.3) / n as f64);
                m.block(
                    "frame",
                    [-a + 1.9, a - 1.9],
                    [0.7, 1.9],
                    [z, z + (b.hh - b.rail) / n as f64 * 0.62],
                );
            }
        }
        Head::Tuft(cols, rows) => {
            pad(m, "fabric", [-a - 1., a + 1.], [0., 2.], [0., b.hh], 0.8);
            tufted(
                m,
                "fabric",
                [-a, a],
                [1.8, 4.6],
                [b.rail, b.hh - 0.8],
                cols,
                rows,
            );
        }
        Head::Arch => {
            let mut q = vec![[-a, 0.], [a, 0.]];
            q.extend((0..=14).map(|i| {
                let t = 1. - i as f64 / 7.;
                [t * a, b.hh - 14. + 14. * (1. - t * t).max(0.).sqrt()]
            }));
            m.face("fabric", &q, 0., 2.8);
        }
        Head::Sleigh => sleigh(m, a + 1., 2., -1., b.hh),
        Head::Shelter => {
            pad(m, "fabric", [-a - 3., a + 3.], [0., 3.5], [0., b.hh], 1.4);
            for s in [-1., 1.] {
                let x = [s * (a - 0.2), s * (a + 3.)];
                pad(m, "fabric", ord(x), [3., 15.], [0., b.hh], 1.2);
            }
        }
        Head::Posts => {
            for x in [-a + 1., a - 1.] {
                m.lathe(
                    "frame",
                    [x, 1.4],
                    &[
                        [1.2, 0.],
                        [1.6, b.rail],
                        [1.1, b.rail + 4.],
                        [1.3, b.hh - 3.],
                        [1.8, b.hh],
                        [0.6, b.hh + 2.2],
                    ],
                    10,
                );
            }
            for i in 0..9 {
                let x = lerp(-a + 5., a - 5., i as f64 / 8.);
                bar6(m, "frame", at(x, 1.4, b.rail), at(x, 1.4, b.hh - 3.), 0.5);
            }
            m.block(
                "frame",
                [-a + 1., a - 1.],
                [0.7, 2.1],
                [b.hh - 4., b.hh - 1.5],
            );
        }
    }
    if b.foot > 0. {
        if b.head == Head::Sleigh {
            sleigh(m, a + 1., end + 1., 1., b.foot);
        } else {
            m.block("frame", [-a, a], [end - 0.2, end + 1.6], [0., b.foot]);
        }
    }
    let nose = y0 + b.l;
    match b.cover {
        1 => duvet(
            m,
            "cushion",
            b.w,
            [y0 + b.l * 0.45, nose - 0.5],
            top,
            9.,
            1.6,
        ),
        2 => duvet(
            m,
            "cushion",
            b.w,
            [y0 + b.l * 0.26, nose - 0.5],
            top,
            10.,
            2.2,
        ),
        3 => {
            duvet(
                m,
                "cushion",
                b.w,
                [y0 + b.l * 0.26, nose - 0.5],
                top,
                10.,
                2.,
            );
            duvet(
                m,
                "blanket",
                b.w + 2.2,
                [nose - 27., nose - 6.],
                top + 2.1,
                12.,
                0.7,
            );
        }
        _ => (),
    }
    bed_pillows(m, b.w, y0 + 2., top, b.pillows);
}
fn sleigh(m: &mut Mesh, a: f64, y: f64, way: f64, h: f64) {
    let edge = |k: f64| {
        (0..=8).map(move |i| {
            let t = i as f64 / 8.;
            let roll = way * (7. * t * t - 1.5 * (t * PI).sin());
            [y + roll + k, h * t]
        })
    };
    let mut q: Vec<P2> = edge(-0.9).chain(edge(0.9).rev()).collect();
    if area2(&q) < 0. {
        q.reverse();
    }
    m.run("frame", &q, -a, a);
    m.tube(
        "frame",
        &[at(-a - 0.4, y + way * 7., h), at(a + 0.4, y + way * 7., h)],
        1.7,
        10,
    );
}
fn mattress(m: &mut Mesh, x: P2, y: P2, z: P2) {
    let r = 4.;
    let q = |i: f64, z: f64| lift(&rounded(x[0] + i, x[1] - i, y[0] + i, y[1] - i, r, 2), z);
    let (a, b) = (z[0], z[1]);
    m.loft(
        "pillow",
        &[
            q(0.8, a),
            q(0., a + 0.7),
            q(0.3, a + 1.1),
            q(0.3, b - 1.1),
            q(0., b - 0.7),
            q(0.8, b),
        ],
        false,
    );
}
fn bed_pillows(m: &mut Mesh, w: f64, y: f64, z: f64, n: usize) {
    let across = if n >= 2 { 2 } else { 1 };
    for i in 0..n {
        let layer = i / across;
        let pw = if across == 1 {
            26.
        } else {
            (w * 0.46).min(34.)
        } - layer as f64 * 5.;
        let x = if across == 1 {
            0.
        } else {
            (i % 2) as f64 * w * 0.48 - w * 0.24
        };
        let slot = if layer == 0 { "pillow" } else { "blanket" };
        pillow(
            m,
            slot,
            at(x, y + 4. + layer as f64 * 5.6, z - 0.2),
            pw,
            18. - layer as f64 * 3.,
            7.,
            0.,
            0.42,
        );
    }
}
const BEDS: &[(&str, Bed)] = &[
    (
        "Bed and Mattress Only",
        Bed {
            w: 60.,
            head: Head::None,
            rail: 14.,
            cover: 0,
            pillows: 0,
            ..D
        },
    ),
    (
        "Dawn Up Bed With Blanket",
        Bed {
            w: 60.,
            head: Head::Shelter,
            hh: 42.,
            cover: 3,
            pillows: 2,
            fab: "fabric-gray",
            ..D
        },
    ),
    (
        "Hawthorne Bed High Poly",
        Bed {
            head: Head::Panel,
            hh: 52.,
            foot: 24.,
            rail: 16.,
            pillows: 4,
            wood: "wood-cherry",
            ..D
        },
    ),
    (
        "RABBITTS BED SQUARE LEGS",
        Bed {
            head: Head::Tuft(7, 2),
            hh: 46.,
            rail: 14.,
            leg: Leg::Block,
            fab: "leather-gray",
            cover: 2,
            ..D
        },
    ),
    (
        "Rabs Ackles Slat Bed",
        Bed {
            w: 60.,
            head: Head::Slats(4),
            hh: 40.,
            leg: Leg::Taper,
            wood: "wood-oak",
            pillows: 2,
            ..D
        },
    ),
    (
        "Rabs Bed-2",
        Bed {
            w: 60.,
            head: Head::Arch,
            hh: 48.,
            fab: "velvet-green",
            cover: 1,
            pillows: 4,
            ..D
        },
    ),
    (
        "Rabs West Elm Arne Bed",
        Bed {
            head: Head::Tuft(5, 1),
            hh: 38.,
            leg: Leg::Splay,
            fab: "leather-cognac",
            cover: 1,
            pillows: 2,
            ..D
        },
    ),
    (
        "Rabs Penny Double Bed(furnishing)",
        Bed {
            w: 54.,
            l: 75.,
            head: Head::Posts,
            hh: 46.,
            foot: 22.,
            wood: "paint-white",
            bedding: "fabric-blush",
            pillows: 2,
            ..D
        },
    ),
    (
        "Rabs King Size Sleigh Bed",
        Bed {
            head: Head::Sleigh,
            hh: 50.,
            foot: 30.,
            rail: 15.,
            wood: "wood-mahogany",
            cover: 3,
            pillows: 4,
            ..D
        },
    ),
    (
        "RABS MATTRESS ON CA BED FRAME",
        Bed {
            w: 72.,
            l: 84.,
            head: Head::None,
            rail: 12.,
            leg: Leg::Caster,
            wood: "metal-black",
            cover: 0,
            pillows: 2,
            mat: 12.,
            ..D
        },
    ),
    (
        "King Mattress",
        Bed {
            head: Head::None,
            rail: 0.,
            cover: 0,
            pillows: 0,
            mat: 12.,
            ..D
        },
    ),
    (
        "Rabs Mattress",
        Bed {
            w: 60.,
            head: Head::None,
            rail: 0.,
            cover: 0,
            pillows: 0,
            mat: 9.,
            ..D
        },
    ),
    (
        "Rex Mattress And Pillows",
        Bed {
            head: Head::None,
            rail: 0.,
            cover: 1,
            pillows: 4,
            mat: 11.,
            ..D
        },
    ),
    (
        "Mattress With Pillows",
        Bed {
            w: 60.,
            head: Head::None,
            rail: 0.,
            cover: 0,
            pillows: 2,
            mat: 10.,
            ..D
        },
    ),
];

fn bedroom(c: &mut Catalog, row: Row, n: usize) -> bool {
    if let Some(b) = pick(BEDS, row.name, n) {
        let it = x_item(row, BEDROOM)
            .words("X18,bed,mattress,bedroom,sleep")
            .cost(b.w * if b.rail > 0. { 15. } else { 8. });
        put(
            c,
            it,
            &[("frame", b.wood), ("fabric", b.fab), ("cushion", b.bedding)],
            "Bed or mattress in a standard size, dressed as described by its name",
            |m| bed(m, b),
        );
        return true;
    }
    let soft = |cost: f64| {
        x_item(row, BEDROOM)
            .words("X18,bedding,pillow,blanket,duvet,cushion")
            .cost(cost)
    };
    // Width, height, thickness, finish and decoration.
    let cushion = match row.name {
        "Pillow" => Some((26., 18., 6., "fabric-white", 0)),
        "Rabs Bed Pillow" => Some((34., 19., 7., "fabric-linen", 1)),
        "BED PILLOW" => Some((28., 20., 8., "fabric-cream", 0)),
        "Rabs Couch Pillow" => Some((18., 18., 6., "fabric-mustard", 2)),
        "Rabs Frank Pillow" if n == 0 => Some((20., 20., 7., "leather-tan", 0)),
        "Rabs Frank Pillow" => Some((22., 14., 6., "leather-tan", 1)),
        "Rabs Frank Pillow_2" => Some((24., 24., 8., "leather-cognac", 3)),
        "Rabs Pillow for Verdi Couch" => Some((20., 13., 5.5, "velvet-green", 4)),
        "Stella Couch Pillow" => Some((28., 21., 9., "fabric-cream", 0)),
        _ => None,
    };
    if let Some((w, h, t, fab, kind)) = cushion {
        put(
            c,
            soft(38.).raised(18.),
            &[("pillow", fab), ("accent", "fabric-charcoal")],
            "Filled pillow with its own size and edge detail",
            |m| {
                m.tilt(at(0., 6., 0.), -0.35, |m| {
                    pillow(m, "pillow", [0.; 3], w, h, t, 0., 0.);
                    match kind {
                        1 => {
                            let q = |i: f64| {
                                rect(-w * 0.5 - 1.4 + i, w * 0.5 + 1.4 - i, -1. + i, h + 1. - i)
                            };
                            m.border("pillow", &q(0.), &q(2.4), -0.15, 0.15);
                        }
                        2 => {
                            for z in [0.3, 0.5, 0.7] {
                                m.block(
                                    "accent",
                                    [-w * 0.42, w * 0.42],
                                    [t * 0.3, t * 0.53],
                                    [h * z - 0.4, h * z + 0.4],
                                );
                            }
                        }
                        3 => stud(m, "accent", at(0., t * 0.56, h * 0.5), 0.9),
                        4 => {
                            for s in [-1., 1.] {
                                for z in [0.6, h - 0.6] {
                                    for i in 0..3 {
                                        bar6(
                                            m,
                                            "accent",
                                            at(s * w * 0.48, 0., z),
                                            at(s * (w * 0.48 + 1.6), i as f64 * 0.5 - 0.5, z - 1.),
                                            0.16,
                                        );
                                    }
                                }
                            }
                        }
                        _ => (),
                    }
                });
            },
        );
        return true;
    }
    match row.name {
        "Realistic Mattress" => put(
            c,
            soft(900.),
            &[("pillow", "fabric-cream"), ("accent", "fabric-gray")],
            "Queen mattress with a quilted top, border tape and handles",
            |m| {
                mattress(m, [-30., 30.], [0., 80.], [0., 11.]);
                m.place(at(0., 0., 10.4), 0., |m| {
                    m.tilt([0.; 3], -FRAC_PI_2, |m| {
                        tufted(m, "pillow", [-28.6, 28.6], [0., 1.8], [-78.6, -1.4], 6, 8)
                    });
                });
                for s in [-1., 1.] {
                    for y in [22., 58.] {
                        let x = [s * 29.6, s * 30.4];
                        m.block("accent", ord(x), [y - 4., y + 4.], [5., 6.4]);
                    }
                }
            },
        ),
        "Cassies Blanket" => put(
            c,
            soft(70.).raised(24.),
            &[("blanket", "fabric-blush")],
            "Knit blanket spread over a bed end, with hanging sides",
            |m| {
                duvet(m, "blanket", 60., [0., 34.], 12., 12., 0.9);
                for i in 0..16 {
                    let y = 1. + i as f64 * 2.1;
                    for s in [-1., 1.] {
                        m.block(
                            "blanket",
                            [s * 31. - 0.3, s * 31. + 0.3],
                            [y, y + 0.7],
                            [-2., 0.6],
                        );
                    }
                }
            },
        ),
        "Rabs Down Duvet" => put(
            c,
            soft(210.).raised(24.),
            &[("cushion", "fabric-white")],
            "Thick king duvet with baffled filling",
            |m| {
                duvet(m, "cushion", 76., [0., 66.], 11., 11., 4.2);
            },
        ),
        "Rabs Duvet Cover" => put(
            c,
            soft(110.).raised(24.),
            &[("cushion", "fabric-chambray"), ("accent", "fabric-white")],
            "Flat queen cover with a turned back upper edge",
            |m| {
                duvet(m, "cushion", 60., [8., 64.], 10., 10., 1.3);
                duvet(m, "accent", 61., [0., 9.], 11., 9., 0.8);
            },
        ),
        "Rabs Frank Blanket" => put(
            c,
            soft(85.).raised(18.),
            &[("blanket", "fabric-tweed")],
            "Folded throw with a fringed end",
            |m| {
                for i in 0..3 {
                    let z = i as f64 * 1.1;
                    pad(
                        m,
                        "blanket",
                        [-11., 11. - i as f64 * 0.3],
                        [0., 15. - i as f64 * 0.4],
                        [z, z + 1.1],
                        0.8,
                    );
                }
                for i in 0..18 {
                    let x = -10.4 + i as f64 * 1.2;
                    m.block("blanket", [x, x + 0.5], [14.6, 17.], [0.1, 0.4]);
                }
            },
        ),
        _ => return false,
    }
    true
}

// Pictures, mirrors and floor coverings

fn ink(name: &str) -> &'static str {
    match name {
        "red" => "paint-red",
        "navy" => "paint-navy",
        "blue" => "paint-blue",
        "sky" => "paint-sky",
        "teal" => "paint-teal",
        "aqua" => "paint-aqua",
        "green" => "paint-green",
        "forest" => "paint-forest",
        "sage" => "paint-sage",
        "olive" => "paint-olive",
        "yellow" => "paint-yellow",
        "mustard" => "paint-mustard",
        "butter" => "paint-butter",
        "coral" => "paint-coral",
        "peach" => "paint-peach",
        "rose" => "paint-rose",
        "blush" => "paint-blush",
        "plum" => "paint-plum",
        "wine" => "paint-burgundy",
        "brown" => "paint-chocolate",
        "terra" => "paint-terracotta",
        "taupe" => "paint-taupe",
        "tan" => "paint-beige",
        "cream" => "paint-cream",
        "white" => "paint-white",
        "gray" => "paint-gray",
        "slate" => "paint-slate",
        "coal" => "paint-charcoal",
        "black" => "paint-black",
        "gold" => "metal-gold",
        "lilac" => "paint-lavender",
        _ => panic!("No color named {name}"),
    }
}
/// Draws a flat composition as thin raised shapes over a panel at depth y.
/// Every shape has a kind, a center, two sizes and a color. Positions are
/// percentages of the panel and sizes are percentages of its short side,
/// except that rectangles use the panel and lines give their other end.
fn compose(m: &mut Mesh, w: f64, h: f64, z0: f64, y: f64, text: &str) {
    let words: Vec<&str> = text.split_whitespace().collect();
    assert!(words.len() % 6 == 0, "Incomplete shape in {text}");
    let s = w.min(h) / 100.;
    for (i, k) in words.chunks(6).enumerate() {
        let v = |j: usize| {
            k[j].parse::<f64>()
                .unwrap_or_else(|_| panic!("Bad number in {text}"))
        };
        let (cx, cy, a, b) = (v(1), v(2), v(3), v(4));
        let c = [(cx / 100. - 0.5) * w, z0 + cy / 100. * h];
        let arc = |a0: f64, a1: f64, n: usize, k: f64| -> Vec<P2> {
            (0..n)
                .map(|j| {
                    let t = lerp(a0, a1, j as f64 / n as f64);
                    [c[0] + (a - k) * s * t.cos(), c[1] + (b - k) * s * t.sin()]
                })
                .collect()
        };
        let line = |t: f64| {
            let e = [(a / 100. - 0.5) * w, z0 + b / 100. * h];
            let l = (e[0] - c[0]).hypot(e[1] - c[1]);
            let n = [-(e[1] - c[1]) / l * t * s, (e[0] - c[0]) / l * t * s];
            vec![
                [c[0] - n[0], c[1] - n[1]],
                [e[0] - n[0], e[1] - n[1]],
                [e[0] + n[0], e[1] + n[1]],
                [c[0] + n[0], c[1] + n[1]],
            ]
        };
        let clip = |q: Vec<P2>| -> Vec<P2> {
            q.iter()
                .map(|p| [p[0].clamp(-w * 0.5, w * 0.5), p[1].clamp(z0, z0 + h)])
                .collect()
        };
        let (y0, y1) = (y - 0.02, y + 0.03 * (i + 1) as f64);
        let color = ink(k[5]);
        let q = match k[0] {
            "d" => arc(0., TAU, 14, 0.),
            "o" => {
                let ring = |r: f64| -> Vec<P2> {
                    circle(c[0], c[1], r * s, 16)
                        .into_iter()
                        .map(|p| [p[0].clamp(-w * 0.5, w * 0.5), p[1].clamp(z0, z0 + h)])
                        .collect()
                };
                m.border(color, &ring(a), &ring(a - b), y0, y1);
                continue;
            }
            "h" => {
                let mut q = arc(0., PI, 8, 0.);
                q.push([c[0] - a * s, c[1]]);
                q
            }
            "u" => {
                let mut q = arc(PI, TAU, 8, 0.);
                q.push([c[0] + a * s, c[1]]);
                q
            }
            "r" => {
                let (a, b) = (a / 200. * w, b / 200. * h);
                rect(c[0] - a, c[0] + a, c[1] - b, c[1] + b)
            }
            "t" => vec![
                [c[0] - a * s, c[1]],
                [c[0] + a * s, c[1]],
                [c[0], c[1] + b * s],
            ],
            "v" => vec![
                [c[0] - a * s, c[1]],
                [c[0], c[1] - b * s],
                [c[0] + a * s, c[1]],
            ],
            "z" => vec![
                [c[0] - a * s, c[1]],
                [c[0], c[1] - b * s],
                [c[0] + a * s, c[1]],
                [c[0], c[1] + b * s],
            ],
            "l" => line(0.8),
            "k" => line(2.6),
            other => panic!("No shape {other}"),
        };
        m.face(color, &clip(q), y0, y1);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Frm {
    Canvas,
    Floater,
    Matted,
    Triple,
    Thin,
    Wide,
    Ornate,
    Beaded,
    Glass,
    Poster,
    Hang,
}
fn picture(m: &mut Mesh, w: f64, h: f64, style: Frm, art: &str) {
    let a = w * 0.5;
    let ring = |i: f64| rect(-a + i, a - i, i, h - i);
    let framed = |m: &mut Mesh, wide: f64, y: f64| m.border("frame", &ring(0.), &ring(wide), 0., y);
    let mat = |m: &mut Mesh, slot: &'static str, i: f64, y: f64| {
        let q = ring(i);
        m.face(slot, &q, 0.05, y);
    };
    let inner = |m: &mut Mesh, i: f64, y: f64| compose(m, w - i * 2., h - i * 2., i, y, art);
    match style {
        Frm::Canvas => {
            pad(m, "canvas", [-a, a], [0., 1.5], [0., h], 0.12);
            inner(m, 0.15, 1.5);
        }
        Frm::Floater => {
            framed(m, 0.6, 1.9);
            m.face("black", &ring(0.5), 0., 0.25);
            m.face("canvas", &ring(1.), 0.2, 1.5);
            inner(m, 1., 1.5);
        }
        Frm::Matted => {
            framed(m, 1., 1.1);
            mat(m, "mat", 0.9, 0.5);
            let i = w.min(h) * 0.17;
            m.face("canvas", &ring(i), 0.4, 0.56);
            inner(m, i, 0.56);
        }
        Frm::Triple => {
            framed(m, 1.4, 1.4);
            for (j, slot) in ["mat", "accent", "mat"].into_iter().enumerate() {
                mat(m, slot, 1.3 + j as f64 * 1.3, 0.4 + j as f64 * 0.12);
            }
            m.face("canvas", &ring(5.2), 0.4, 0.76);
            inner(m, 5.2, 0.76);
        }
        Frm::Thin => {
            framed(m, 0.45, 0.9);
            m.face("canvas", &ring(0.4), 0.05, 0.5);
            inner(m, 0.5, 0.5);
        }
        Frm::Wide => {
            m.border("frame", &ring(0.), &ring(2.6), 0., 1.);
            m.border("frame", &ring(0.4), &ring(1.4), 0.9, 1.5);
            m.face("canvas", &ring(2.5), 0.05, 0.6);
            inner(m, 2.7, 0.6);
        }
        Frm::Ornate => {
            m.border("frame", &ring(0.), &ring(3.4), 0., 1.);
            m.border("frame", &ring(0.6), &ring(1.7), 0.9, 1.9);
            m.border("frame", &ring(2.6), &ring(3.4), 0.9, 1.3);
            for (x, z) in [(-a, 0.), (a, 0.), (-a, h), (a, h), (0., h), (0., 0.)] {
                let (sx, sz) = (
                    if x == 0. { 0. } else { -x.signum() },
                    if z == 0. { 1. } else { -1. },
                );
                m.ball("frame", at(x + sx * 1.8, 1.2, z + sz * 1.8), 1.7);
                for t in [-0.7, 0., 0.7] {
                    let v = t + if x == 0. {
                        PI * if z == 0. { 0.5 } else { 1.5 }
                    } else {
                        (sz).atan2(sx)
                    };
                    m.pipe(
                        "frame",
                        &[
                            at(x + sx * 1.8, 1.5, z + sz * 1.8),
                            at(
                                x + sx * 1.8 + 4.2 * v.cos(),
                                1.3,
                                z + sz * 1.8 + 4.2 * v.sin(),
                            ),
                        ],
                        |i| [0.8, 0.15][i],
                        5,
                        false,
                    );
                }
            }
            m.face("canvas", &ring(3.3), 0.05, 0.5);
            inner(m, 3.5, 0.5);
        }
        Frm::Beaded => {
            m.border("frame", &ring(0.), &ring(2.), 0., 0.9);
            let (nx, nz) = ((w / 1.6) as usize, (h / 1.6) as usize);
            for i in 0..nx {
                let x = lerp(-a + 0.9, a - 0.9, i as f64 / (nx - 1) as f64);
                for z in [0.9, h - 0.9] {
                    stud(m, "frame", at(x, 0.88, z), 0.62);
                }
            }
            for i in 1..nz - 1 {
                let z = lerp(0.9, h - 0.9, i as f64 / (nz - 1) as f64);
                for x in [-a + 0.9, a - 0.9] {
                    stud(m, "frame", at(x, 0.88, z), 0.62);
                }
            }
            m.face("canvas", &ring(1.9), 0.05, 0.5);
            inner(m, 2.1, 0.5);
        }
        Frm::Glass => {
            framed(m, 0.4, 0.9);
            let i = w.min(h) * 0.18;
            m.face("canvas", &ring(i), 0.35, 0.45);
            inner(m, i, 0.45);
            m.face("glass", &ring(0.3), 0.66, 0.76);
        }
        Frm::Poster => {
            m.face("canvas", &ring(0.), 0., 0.12);
            for z in [0., h - 0.7] {
                m.block("frame", [-a - 0.2, a + 0.2], [0., 0.6], [z, z + 0.7]);
            }
            inner(m, 0.8, 0.12);
        }
        Frm::Hang => {
            m.rod("frame", at(-a - 1.6, 0.8, h), at(a + 1.6, 0.8, h), 0.5);
            for s in [-1., 1.] {
                m.ball("frame", at(s * (a + 1.8), 0.8, h), 0.9);
            }
            m.face("canvas", &ring(0.), 0.6, 0.95);
            inner(m, 0.6, 0.95);
            let n = (w / 1.5) as usize;
            for i in 0..n {
                let x = lerp(-a, a - 0.5, i as f64 / (n - 1) as f64);
                m.block("canvas", [x, x + 0.5], [0.65, 0.9], [-3., 0.05]);
            }
        }
    }
}

type Pic = (f64, f64, Frm, &'static str, &'static str, &'static str);
/// Width, height, frame, frame finish, ground finish and composition.
const PICTURES: &[(&str, Pic)] = &[
    ("Art-Old Friends-Stephan Kuhn 2023", (40., 30., Frm::Floater, "wood-oak", "paint-butter", "d 34 52 17 24 terra d 64 50 17 26 teal d 34 86 9 10 brown d 64 86 9 10 navy k 40 45 58 45 gold")),
    ("Art-The Magic Of Joy-Stephan Kuhn 2023", (36., 36., Frm::Floater, "wood-oak", "paint-sky", "d 50 50 20 20 yellow k 50 76 50 94 coral k 50 24 50 6 coral k 76 50 94 50 rose k 24 50 6 50 rose k 69 69 82 82 mustard k 31 31 18 18 mustard")),
    ("Art-The Magic Of Nosara-Stephan Kuhn 2023", (48., 32., Frm::Floater, "wood-oak", "paint-peach", "r 50 14 100 28 butter r 50 34 100 14 aqua d 72 62 15 15 coral k 22 28 28 78 brown t 30 74 22 10 forest t 20 76 20 12 green")),
    ("Cloth Tapestry", (42., 56., Frm::Hang, "wood-walnut", "fabric-cream", "r 50 12 100 6 terra r 50 88 100 6 terra z 50 50 38 48 navy z 50 50 26 34 mustard z 50 50 13 18 terra")),
    ("Cow Photo", (30., 24., Frm::Thin, "metal-black", "paint-light-gray", "d 50 46 21 27 white d 50 28 15 11 blush d 38 56 8 13 black d 43 26 2 3 brown d 57 26 2 3 brown d 24 68 10 5 black d 76 68 10 5 black d 44 55 2 3 coal d 58 55 2 3 coal")),
    ("Distressed Frame", (22., 26., Frm::Wide, "wood-driftwood", "paint-ivory", "r 50 50 70 72 sage l 15 20 85 24 white l 18 74 82 70 white")),
    ("Eve Gamble Eyes", (36., 20., Frm::Canvas, "metal-black", "paint-blush", "d 27 50 28 17 white d 73 50 28 17 white d 27 50 14 15 teal d 73 50 14 15 teal d 27 50 6 7 black d 73 50 6 7 black k 10 82 42 88 brown k 58 88 90 82 brown")),
    ("Large Palette Knife Color Art Framed", (60., 40., Frm::Floater, "metal-gold", "paint-ivory", "k 8 20 34 72 red k 20 14 48 80 coral k 36 12 58 88 mustard k 52 16 72 84 teal k 66 12 88 74 blue k 80 18 95 60 navy")),
    ("Metal Wall Art", (48., 24., Frm::Glass, "metal-bronze", "metal-bronze", "o 25 50 38 4 gold o 50 50 38 4 gold o 75 50 38 4 gold d 50 50 12 12 gold")),
    ("Rabs 3 Days Peace Framed Concert Art", (24., 36., Frm::Matted, "metal-black", "paint-red", "k 40 12 40 70 white k 52 12 52 74 white k 64 12 64 70 white d 62 76 14 9 blue t 78 76 5 6 gold")),
    ("Rabs Canvas Frame With Abstract Art", (36., 36., Frm::Floater, "wood-walnut", "paint-greige", "h 36 40 30 30 terra u 64 60 30 30 navy r 50 50 90 1 black d 74 78 8 8 gold")),
    ("Rabs Doors Canned Heat Framed and Matted", (22., 30., Frm::Matted, "wood-walnut", "paint-mustard", "r 30 58 22 60 wine r 58 58 22 60 plum d 36 56 2 2 gold d 64 56 2 2 gold r 84 26 18 24 gray r 84 26 18 10 red")),
    ("Rabs Floating Glass Frame", (16., 20., Frm::Glass, "metal-black", "paint-ivory", "l 50 8 50 88 forest d 40 60 14 6 green d 60 72 14 6 green d 40 36 14 6 sage")),
    ("Rabs Floating Glass Frame", (24., 24., Frm::Glass, "metal-gold", "paint-ivory", "d 50 50 34 34 blush d 50 50 22 22 rose d 50 50 9 9 mustard")),
    ("Rabs Frame w/o Matting", (18., 24., Frm::Thin, "wood-oak", "paint-linen", "r 50 26 100 52 slate d 50 58 24 24 cream")),
    ("Rabs Framed Matted Cobalt Crush", (28., 34., Frm::Matted, "metal-white", "paint-white", "r 34 50 40 90 blue z 60 54 32 42 navy t 62 10 28 40 sky v 40 94 26 30 blue")),
    ("Rabs Gold Beaded Frame", (18., 22., Frm::Beaded, "metal-gold", "paint-ivory", "d 50 52 32 40 sage d 50 52 20 27 cream")),
    ("Rabs Gold Beaded Frame", (26., 20., Frm::Beaded, "metal-gold", "paint-ivory", "r 50 30 100 60 olive t 36 50 26 34 slate t 64 50 20 24 gray")),
    ("Rabs Hobby Lobby Frame", (20., 16., Frm::Wide, "wood-ash", "paint-linen", "r 50 52 72 4 brown r 50 72 46 4 brown r 50 32 58 4 brown d 50 88 3 3 rose")),
    ("Rabs Jimi Keiser Experience Framed Poster", (24., 36., Frm::Thin, "metal-black", "paint-plum", "o 50 58 42 7 coral o 50 58 30 7 mustard o 50 58 18 7 teal k 50 8 50 46 gold d 50 14 14 11 red")),
    ("Rabs John Lennon Poster", (24., 34., Frm::Poster, "metal-black", "paint-ivory", "o 34 60 16 2 black o 66 60 16 2 black l 44 62 56 62 black r 50 20 60 4 coal r 50 12 40 3 coal")),
    ("Rabs John Mayall Framed", (22., 28., Frm::Matted, "metal-black", "paint-slate", "r 50 52 76 24 gray r 50 58 70 7 black r 50 45 70 7 black r 50 82 60 4 sky r 50 20 44 4 sky")),
    ("Rabs Matted and Framed Keiser", (26., 32., Frm::Matted, "metal-gold", "paint-charcoal", "d 38 34 19 17 terra d 44 50 13 11 terra k 47 54 78 90 brown d 39 36 6 6 black")),
    ("Rabs Modern Small Bezel Picture Frame", (12., 16., Frm::Thin, "metal-black", "paint-ivory", "r 50 34 80 48 aqua d 66 76 10 10 yellow")),
    ("Rabs Modern Small Bezel Picture Frame", (16., 12., Frm::Thin, "metal-brushed", "paint-ivory", "t 34 16 26 56 forest t 62 16 24 42 sage")),
    ("Rabs Ornate Picture Frame", (30., 36., Frm::Ornate, "metal-gold", "paint-olive", "d 50 60 17 21 peach t 50 8 34 44 wine d 50 74 18 13 brown")),
    ("Rabs Small Frame", (7., 9., Frm::Wide, "wood-walnut", "paint-ivory", "h 50 30 26 34 rose")),
    ("Rabs Small Modern Picture Frame", (8., 10., Frm::Matted, "metal-brass", "paint-navy", "d 50 58 26 26 butter")),
    ("Rabs Square Frame", (20., 20., Frm::Matted, "wood-oak", "paint-ivory", "r 32 32 28 28 coral r 68 32 28 28 mustard r 32 68 28 28 teal r 68 68 28 28 navy")),
    ("Rabs Stretch Modern Frame", (60., 18., Frm::Thin, "metal-black", "paint-sky", "r 50 14 100 28 slate t 20 28 34 40 gray t 44 28 44 54 coal t 74 28 40 46 gray d 88 78 9 9 white")),
    ("Rabs Talking Heads Poster", (24., 36., Frm::Poster, "metal-black", "paint-coral", "r 28 72 38 24 blue r 72 72 38 24 sky r 28 44 38 24 sky r 72 44 38 24 blue d 28 72 11 14 peach d 72 72 11 14 peach d 28 44 11 14 peach d 72 44 11 14 peach r 50 14 80 8 white")),
    ("Rabs Triple Matte Artwork", (30., 30., Frm::Triple, "wood-walnut", "paint-cream", "o 50 50 40 5 navy z 50 50 25 25 terra d 50 50 9 9 mustard")),
    ("Rabs War Framed Poster", (24., 34., Frm::Thin, "metal-black", "paint-mustard", "v 50 92 40 60 coal r 50 26 72 6 red r 50 14 50 6 red d 50 66 10 10 white")),
    ("Rabs Warum Keiser Print", (20., 28., Frm::Matted, "metal-black", "paint-white", "k 28 14 28 88 black k 28 50 72 88 black k 28 50 72 14 red d 80 50 6 6 red")),
    ("Tapestry", (50., 40., Frm::Hang, "metal-black", "fabric-navy", "o 50 52 42 3 gold d 50 52 26 26 butter d 60 58 22 22 navy t 14 74 4 7 gold t 86 78 4 7 gold t 12 26 4 7 gold t 88 24 4 7 gold")),
    ("The Queen By Banksy?", (26., 34., Frm::Canvas, "metal-black", "paint-white", "d 50 48 24 32 gray r 50 22 26 12 coal d 41 54 4 3 black d 59 54 4 3 black l 43 38 57 38 black r 50 76 46 5 gold t 32 77 7 14 gold t 50 77 8 19 gold t 68 77 7 14 gold")),
    ("The Garza Gallery-Antibe Echo-Framed Canvas", (40., 30., Frm::Floater, "metal-black", "paint-aqua", "r 50 18 100 36 blue t 30 30 20 46 white t 54 30 16 34 cream t 74 30 11 22 blush l 12 24 88 24 white")),
    ("The Garza Gallery-Apples and Oranges-Canvas", (36., 24., Frm::Canvas, "metal-black", "paint-linen", "r 50 14 100 28 taupe d 22 40 17 17 red d 40 40 17 17 red d 62 38 15 15 coral d 78 38 15 15 mustard k 22 56 25 68 brown k 40 56 43 68 brown")),
    ("The Garza Gallery-Bad Soil", (30., 40., Frm::Canvas, "metal-black", "paint-mustard", "r 50 16 100 32 brown r 50 38 100 12 terra l 30 42 26 74 olive l 26 62 14 70 olive l 64 42 72 66 olive d 72 68 5 3 brown")),
    ("The Garza Gallery-Bart-Framed Canvas", (24., 30., Frm::Floater, "metal-black", "paint-sky", "r 50 44 44 48 yellow t 32 67 9 13 yellow t 44 67 9 13 yellow t 56 67 9 13 yellow t 68 67 9 13 yellow d 41 54 10 10 white d 60 54 10 10 white d 42 54 3 3 black d 59 54 3 3 black")),
    ("The Garza Gallery-Below Cambria-Framed and Matted", (34., 28., Frm::Matted, "wood-oak", "paint-peach", "r 50 24 100 48 blue r 28 56 56 18 olive t 72 46 40 26 sage r 50 6 100 12 butter")),
    ("The Garza Gallery-Beneath Literature", (30., 40., Frm::Canvas, "metal-black", "paint-forest", "r 50 82 86 10 wine r 46 70 78 10 mustard r 54 58 74 10 navy r 50 46 84 10 terra d 50 20 15 17 peach r 50 34 34 6 brown")),
    ("The Garza Gallery-Both Worlds-Framed Canvas", (48., 30., Frm::Floater, "metal-black", "paint-ivory", "r 25 50 50 100 navy d 40 50 32 32 coral d 60 50 32 32 teal d 50 50 13 24 butter")),
    ("The Garza Gallery-Breadcrumbs", (30., 30., Frm::Canvas, "metal-black", "paint-sage", "k 10 8 34 34 tan k 34 34 26 60 tan k 26 60 68 72 tan k 68 72 88 94 tan d 20 20 3 3 brown d 31 46 3 3 brown d 46 66 3 3 brown d 76 80 3 3 brown")),
    ("The Garza Gallery-Broken Beads", (36., 36., Frm::Canvas, "metal-black", "paint-charcoal", "l 8 80 46 58 gray l 60 40 92 16 gray d 14 77 6 6 red d 26 70 6 6 gold d 38 63 6 6 teal d 52 50 6 6 coral d 58 26 6 6 blue d 68 34 6 6 gold d 82 24 6 6 red")),
    ("The Garza Gallery-Calypso Sister", (30., 40., Frm::Canvas, "metal-black", "paint-teal", "t 50 8 42 62 coral d 50 66 13 15 brown d 50 80 24 9 yellow k 34 48 12 72 brown k 66 48 88 72 brown d 38 86 6 6 red")),
    ("The Garza Gallery-Cat Tree-Framed Canvas", (30., 40., Frm::Floater, "metal-black", "paint-butter", "k 50 4 50 60 brown d 50 70 38 30 forest d 34 66 9 7 black t 28 69 3 6 black t 38 69 3 6 black d 64 78 9 7 terra t 60 81 3 6 terra t 69 81 3 6 terra")),
    ("The Garza Gallery-City Skin-Framed Canvas", (48., 36., Frm::Floater, "metal-black", "paint-blush", "r 12 30 18 60 slate r 30 42 14 84 coal r 47 26 16 52 terra r 64 38 14 76 navy r 84 30 20 60 taupe r 50 4 100 8 peach")),
    ("The Garza Gallery-Cityscape With Goldfish", (48., 32., Frm::Canvas, "metal-black", "paint-navy", "r 16 26 16 52 slate r 34 34 14 68 gray r 80 30 16 60 slate d 58 56 22 12 coral v 40 66 9 20 coral d 66 58 2 2 white o 58 56 38 2 sky")),
    ("The Garza Gallery-Cocktail", (24., 36., Frm::Canvas, "metal-black", "paint-plum", "v 50 82 38 48 sky v 50 74 28 36 coral k 50 14 50 48 sky r 50 12 44 4 sky d 56 74 6 6 olive l 34 92 64 64 gold")),
    ("The Garza Gallery-Conception", (36., 36., Frm::Canvas, "metal-black", "paint-burgundy", "d 54 52 34 34 rose d 54 52 22 22 blush d 54 52 9 9 white l 6 20 30 40 cream d 30 40 4 4 cream")),
    ("The Garza Gallery-Cross Body Lead-Framed Canvas", (30., 40., Frm::Floater, "metal-black", "paint-mustard", "k 34 10 46 52 black k 46 52 40 70 black d 40 77 8 9 black k 66 10 58 50 red t 58 28 20 34 red d 60 74 8 9 red k 42 62 62 60 brown")),
    ("The Garza Gallery-Dancing in Djibouti", (40., 30., Frm::Canvas, "metal-black", "paint-terracotta", "r 50 10 100 20 butter t 24 16 17 50 blue d 24 74 8 9 brown t 50 16 17 56 green d 50 82 8 9 brown t 76 16 17 50 yellow d 76 74 8 9 brown l 24 50 50 56 brown l 50 56 76 50 brown")),
    ("The Garza Gallery-Dancing In The Box", (32., 32., Frm::Canvas, "metal-black", "paint-ivory", "r 50 50 78 78 navy r 50 50 68 68 sky k 38 20 50 50 coral k 62 20 50 50 coral k 50 50 50 64 coral k 50 58 26 72 coral k 50 58 74 72 coral d 50 74 8 8 coral")),
    ("The Garza Gallery-Detour-Framed Canvas", (40., 40., Frm::Floater, "metal-black", "paint-olive", "k 6 50 38 50 coal k 38 50 38 78 coal k 38 78 76 78 coal k 76 78 76 50 coal k 76 50 94 50 coal z 56 46 15 15 yellow l 48 46 62 46 black")),
    ("The Garza Gallery-Dissolution Of The Muse-Framed Canvas", (36., 48., Frm::Floater, "metal-black", "paint-lavender", "d 48 74 18 20 cream r 47 48 22 20 cream r 53 34 14 8 blush r 40 27 10 6 blush r 62 22 7 5 rose r 48 15 5 4 rose r 70 10 4 3 plum")),
    ("The Garza Gallery-Equation-Framed Canvas", (40., 24., Frm::Floater, "metal-black", "paint-charcoal", "d 14 50 16 16 coral k 28 50 40 50 white k 34 40 34 60 white t 54 34 17 32 teal k 67 56 77 56 white k 67 44 77 44 white r 89 50 14 34 yellow")),
    ("The Garza Gallery-Faces In The Crowd", (48., 30., Frm::Canvas, "metal-black", "paint-slate", "d 16 40 17 22 peach d 38 52 17 22 brown d 60 40 17 22 terra d 82 54 17 22 cream l 12 34 20 34 black l 34 46 42 46 black l 56 34 64 34 black l 78 48 86 48 black")),
    ("The Garza Gallery-Fifth Period", (36., 28., Frm::Canvas, "metal-black", "paint-cream", "r 50 72 84 34 forest l 18 78 40 78 white l 18 66 60 66 white r 24 22 26 5 terra r 54 22 26 5 terra r 82 22 18 5 terra o 86 88 11 2 black")),
    ("The Garza Gallery-Figure Ground", (30., 40., Frm::Canvas, "metal-black", "paint-black", "r 75 50 50 100 white h 50 26 25 60 gray d 50 74 15 17 gray")),
    ("The Garza Gallery-Golden State", (48., 30., Frm::Canvas, "metal-black", "paint-sky", "d 72 56 21 21 yellow t 28 24 50 44 mustard t 66 24 60 32 olive r 50 12 100 24 gold")),
    ("The Garza Gallery-Half Life", (32., 32., Frm::Canvas, "metal-black", "paint-ivory", "r 50 50 100 1 coal h 50 50 40 40 green h 50 50 26 26 olive h 50 50 13 13 yellow u 50 50 20 20 gray u 50 50 10 10 coal")),
    ("The Garza Gallery-Hide and Seek-Framed Canvas", (40., 32., Frm::Floater, "metal-black", "paint-sage", "k 20 4 20 96 brown k 44 4 44 96 brown k 72 4 72 96 brown d 28 42 9 10 peach d 78 30 9 10 terra k 20 20 20 66 brown r 50 5 100 10 forest")),
    ("The Garza Gallery-High Kick-Framed Canvas", (28., 40., Frm::Floater, "metal-black", "paint-rose", "k 42 8 44 48 navy k 44 48 82 78 navy k 44 48 36 72 cream k 36 66 12 52 cream d 34 80 9 10 brown t 86 78 5 8 gold")),
    ("The Garza Gallery-Jacks-Framed Canvas", (30., 30., Frm::Floater, "metal-black", "paint-butter", "k 14 30 46 58 gray k 14 58 46 30 gray k 30 22 30 66 gray k 58 60 88 84 slate k 58 84 88 60 slate k 73 54 73 90 slate d 72 26 13 13 red")),
    ("The Garza Gallery-Kingtop", (30., 36., Frm::Canvas, "metal-black", "paint-plum", "r 50 44 64 14 gold t 26 50 13 38 gold t 50 50 13 48 gold t 74 50 13 38 gold d 26 84 4 4 red d 50 92 4 4 red d 74 84 4 4 red")),
    ("The Garza Gallery-Landscape With Balls", (48., 30., Frm::Canvas, "metal-black", "paint-powder-blue", "r 50 20 100 40 green t 24 38 38 34 forest d 36 26 13 13 red d 58 22 17 17 blue d 80 28 10 10 yellow d 16 16 7 7 white")),
    ("The Garza Gallery-Linia De Propiedad", (40., 30., Frm::Canvas, "metal-black", "paint-butter", "r 26 50 52 100 terra l 52 2 52 98 black k 52 20 58 20 white k 52 50 58 50 white k 52 80 58 80 white r 24 34 24 28 cream t 24 48 21 18 red t 78 26 13 40 forest")),
    ("The Garza Gallery-Look Back", (30., 40., Frm::Canvas, "metal-black", "paint-aqua", "d 46 56 25 31 brown d 58 54 17 22 peach t 76 50 6 9 peach d 62 58 3 2 black r 44 18 60 28 mustard")),
    ("The Garza Gallery-Mikes Magic-Framed Canvas", (28., 36., Frm::Floater, "metal-black", "paint-navy", "r 50 36 36 34 black r 50 54 58 4 black r 50 48 36 4 red d 34 74 6 6 yellow d 50 82 6 6 coral d 66 74 6 6 teal l 74 16 92 44 white")),
    ("The Garza Gallery-Minim", (30., 30., Frm::Canvas, "metal-black", "paint-white", "d 38 30 13 10 black k 49 30 49 84 black")),
    ("The Garza Gallery-Modern Politics-Framed Canvas", (48., 32., Frm::Floater, "metal-black", "paint-ivory", "r 25 50 50 100 blue r 75 50 50 100 red d 30 58 17 20 cream d 70 58 17 20 cream l 40 50 34 50 black l 60 50 66 50 black t 30 16 24 28 navy t 70 16 24 28 wine")),
    ("The Garza Gallery-Morning Slip", (28., 40., Frm::Canvas, "metal-black", "paint-peach", "t 50 14 36 72 white r 42 72 3 18 white r 58 72 3 18 white r 50 92 40 2 brown h 84 4 20 20 yellow")),
    ("The Garza Gallery-Movie Night", (40., 28., Frm::Canvas, "metal-black", "paint-charcoal", "r 50 64 74 48 cream t 50 44 26 34 sky h 20 0 13 26 black h 40 0 13 26 wine h 60 0 13 26 black h 80 0 13 26 wine")),
    ("The Garza Gallery-Outside Cairo-Framed Canvas", (48., 30., Frm::Floater, "metal-black", "paint-peach", "r 50 14 100 28 tan t 34 26 42 54 mustard t 66 26 30 40 terra d 84 78 9 9 coral l 4 18 96 18 brown")),
    ("The Garza Gallery-Passage", (30., 42., Frm::Canvas, "metal-black", "paint-taupe", "r 50 38 62 76 slate h 50 62 31 31 slate r 50 32 42 64 gray h 50 56 21 21 gray r 50 26 22 52 butter h 50 48 11 11 butter")),
    ("The Garza Gallery-Peacock", (36., 36., Frm::Canvas, "metal-black", "paint-forest", "h 50 24 46 60 teal d 24 52 6 6 gold d 37 70 6 6 gold d 50 76 6 6 gold d 63 70 6 6 gold d 76 52 6 6 gold d 50 28 9 21 blue d 50 52 6 6 navy")),
    ("The Garza Gallery-Persistence of Presence", (36., 28., Frm::Canvas, "metal-black", "paint-linen", "r 30 50 18 70 taupe r 44 50 18 70 gray r 58 50 18 70 slate r 72 50 18 70 coal d 72 66 8 9 cream")),
    ("The Garza Gallery-Personal Space", (32., 32., Frm::Canvas, "metal-black", "paint-sky", "o 50 48 42 2 white o 50 48 31 2 white d 50 60 8 9 brown t 50 24 13 34 red d 12 88 6 6 slate d 90 84 6 6 slate")),
    ("The Garza Gallery-Picnic", (40., 30., Frm::Canvas, "metal-black", "paint-green", "r 50 44 64 52 white r 30 44 10 52 red r 50 44 10 52 red r 70 44 10 52 red r 50 44 64 10 red d 40 56 9 9 cream d 62 34 11 7 brown")),
    ("The Garza Gallery-Planset", (42., 30., Frm::Canvas, "metal-black", "paint-blue", "l 14 16 86 16 white l 86 16 86 84 white l 86 84 14 84 white l 14 84 14 16 white l 50 16 50 56 white l 50 56 86 56 white l 14 48 36 48 white o 36 48 15 1.6 sky")),
    ("The Garza Gallery-Playground", (40., 32., Frm::Canvas, "metal-black", "paint-butter", "k 14 10 30 80 red k 46 10 30 80 red k 30 78 74 78 red l 54 78 50 34 black l 62 78 58 34 black r 54 32 12 4 blue k 74 78 94 14 teal")),
    ("The Garza Gallery-Porto-Framed Canvas", (36., 44., Frm::Floater, "metal-black", "paint-sky", "r 50 10 100 20 blue r 20 40 24 42 mustard t 20 60 17 14 terra r 48 46 26 54 cream t 48 72 19 14 terra r 78 38 26 38 coral t 78 56 19 14 terra h 50 14 20 9 brown")),
    ("The Garza Gallery-Red Badge", (24., 30., Frm::Canvas, "metal-black", "paint-beige", "d 50 56 30 30 red t 50 50 24 27 gold v 50 68 24 27 gold d 50 58 9 9 red r 40 20 12 26 wine r 60 20 12 26 wine")),
    ("The Garza Gallery-Red Bluff-Framed Canvas", (48., 30., Frm::Floater, "metal-black", "paint-sky", "r 30 44 60 48 terra r 26 60 52 10 red r 30 40 60 6 wine r 50 10 100 20 olive l 2 16 98 12 blue")),
    ("The Garza Gallery-Red Tea", (28., 28., Frm::Canvas, "metal-black", "paint-ivory", "u 46 60 30 42 white d 46 60 30 7 gray d 46 60 25 5 red o 78 46 12 4 white r 46 14 66 4 coal")),
    ("The Garza Gallery-Round Trip", (36., 36., Frm::Canvas, "metal-black", "paint-aqua", "o 50 50 40 5 white t 88 50 9 13 coral v 12 50 9 13 coral d 50 90 5 5 navy d 50 10 5 5 navy")),
    ("The Garza Gallery-Six Before Seven", (42., 24., Frm::Canvas, "metal-black", "paint-slate", "r 10 40 9 50 coral r 22 44 9 58 mustard r 34 40 9 50 butter r 46 44 9 58 sage r 58 40 9 50 teal r 70 44 9 58 blue r 88 50 13 84 white")),
    ("The Garza Gallery-So Many Stools", (40., 30., Frm::Canvas, "metal-black", "paint-mint", "r 20 62 20 6 red l 13 60 9 16 brown l 27 60 31 16 brown r 50 74 20 6 blue l 43 72 39 16 brown l 57 72 61 16 brown r 80 54 20 6 mustard l 73 52 69 16 brown l 87 52 91 16 brown")),
    ("The Garza Gallery-So Much Tea-Framed Canvas", (36., 30., Frm::Floater, "metal-black", "paint-blush", "u 26 34 18 24 teal u 50 34 18 24 white u 74 34 18 24 navy u 38 64 18 24 mustard u 62 64 18 24 coral u 50 92 18 24 sage")),
    ("The Garza Gallery-Stand In", (24., 40., Frm::Canvas, "metal-black", "paint-light-gray", "r 50 40 40 56 cream d 50 78 19 21 cream r 74 34 40 56 coal d 74 72 19 21 coal")),
    ("The Garza Gallery-Still Life With Lemons", (36., 28., Frm::Canvas, "metal-black", "paint-navy", "r 50 14 100 28 brown u 40 48 34 28 sky d 28 52 11 9 yellow d 42 56 11 9 yellow d 54 51 11 9 yellow d 80 28 11 9 yellow l 54 60 62 68 forest")),
    ("The Garza Gallery-String Theory-Framed Canvas", (36., 36., Frm::Floater, "metal-black", "paint-ivory", "l 6 6 94 30 red l 6 20 94 50 coral l 6 34 94 70 mustard l 6 50 94 88 teal l 6 66 80 94 blue l 6 82 56 94 navy")),
    ("The Garza Gallery-Tea Time", (28., 32., Frm::Canvas, "metal-black", "paint-sage", "d 46 42 28 25 white k 70 44 88 62 white o 18 44 13 4 white d 46 68 6 5 white r 46 62 24 4 gray o 78 84 13 2 coal l 78 84 78 92 coal")),
    ("The Garza Gallery-The Arrogance of Exclusion-Framed Canvas", (48., 32., Frm::Floater, "metal-black", "paint-ivory", "d 26 60 11 11 navy d 40 60 11 11 navy d 26 36 11 11 navy d 40 36 11 11 navy k 58 6 58 94 gold d 82 40 9 9 coral")),
    ("The Garza Gallery-The Inheritors-Framed Canvas", (40., 34., Frm::Floater, "metal-black", "paint-olive", "r 50 22 86 14 brown d 26 60 10 11 cream t 26 28 15 28 slate d 50 72 12 13 cream t 50 28 19 38 wine d 74 54 9 10 cream t 74 28 13 24 gold")),
    ("The Garza Gallery-The Picnic Degenerated At That Point-Framed Canvas", (48., 34., Frm::Floater, "metal-black", "paint-sky", "r 50 24 100 48 green z 40 34 40 22 red z 40 34 24 13 white d 72 26 13 7 wine d 86 40 5 5 yellow k 60 44 74 62 brown t 24 48 9 19 black d 90 80 12 8 gray")),
    ("The Garza Gallery-The School Rule", (40., 24., Frm::Canvas, "metal-black", "paint-forest", "r 50 34 84 18 yellow l 16 32 16 42 black l 30 34 30 42 black l 44 32 44 42 black l 58 34 58 42 black l 72 32 72 42 black l 84 34 84 42 black l 16 72 70 72 white")),
    ("The Garza Gallery-Then She Said", (36., 30., Frm::Canvas, "metal-black", "paint-coral", "d 22 38 19 25 brown d 28 36 14 18 peach d 66 64 34 25 white v 48 52 9 19 white l 52 70 80 70 coal l 52 58 72 58 coal")),
    ("The Garza Gallery-Tom Tom", (30., 34., Frm::Canvas, "metal-black", "paint-mustard", "r 50 42 60 42 red d 50 20 30 9 red d 50 66 30 11 cream l 22 60 36 24 white l 50 56 36 24 white l 50 56 64 24 white l 78 60 64 24 white k 60 72 86 92 brown")),
    ("The Garza Gallery-Too Much Caffeine-Framed Canvas", (30., 30., Frm::Floater, "metal-black", "paint-yellow", "u 50 50 28 34 brown d 50 50 28 6 cream o 82 42 11 4 brown k 36 62 26 90 coal k 50 62 54 94 coal k 64 62 78 88 coal l 20 60 8 72 red l 84 60 94 70 red")),
    ("The Garza Gallery-Torso", (26., 40., Frm::Canvas, "metal-black", "paint-slate", "v 50 82 40 62 terra t 50 14 34 58 terra d 50 46 15 21 peach r 50 86 16 9 terra")),
    ("The Garza Gallery-Toy Box-Framed Canvas", (36., 30., Frm::Floater, "metal-black", "paint-cream", "r 50 24 78 34 blue r 50 42 84 5 navy d 28 60 14 14 red r 50 58 14 24 yellow t 72 46 15 32 green d 72 80 5 5 coral")),
    ("The Garza Gallery-Untitled", (40., 40., Frm::Canvas, "metal-black", "paint-ivory", "r 30 66 44 50 black r 72 30 36 40 terra r 72 74 28 20 mustard r 26 18 34 14 slate")),
    ("The Garza Gallery-Valley Of The Monkeys-Framed Canvas", (48., 34., Frm::Floater, "metal-black", "paint-butter", "t 14 0 60 80 forest t 86 0 60 80 green d 50 34 13 13 brown d 50 32 8 8 peach d 38 38 5 5 brown d 62 38 5 5 brown k 52 24 68 12 brown l 10 88 90 88 olive")),
    ("The Garza Gallery-Wood Ct", (32., 36., Frm::Canvas, "metal-black", "paint-sky", "r 50 12 100 24 sage r 50 38 60 34 brown r 50 34 60 2 tan r 50 44 60 2 tan t 50 54 42 28 coal r 50 30 14 20 red r 72 78 8 14 terra")),
];
fn pictures(c: &mut Catalog, row: Row, n: usize) -> bool {
    if let Some((w, h, style, frame, back, art)) = pick(PICTURES, row.name, n).copied() {
        let it = x_item(row, ART)
            .words("X18,art,picture,painting,frame,wall art,decor")
            .wall((60. - h * 0.5).max(6.))
            .cost(40. + w * h * 0.12);
        let fin = [
            ("frame", frame),
            ("canvas", back),
            ("accent", "paint-slate"),
        ];
        put(c, it, &fin, "Wall piece with a new abstract composition on the theme of its title, not a reproduction", |m| picture(m, w, h, style, art));
        return true;
    }
    let it = x_item(row, "Decor/Wall Decor")
        .words("X18,mirror,wall decor,frame")
        .wall(42.)
        .cost(160.);
    let round = |r: f64, z: f64| -> Vec<P2> { circle(0., z, r, 32) };
    match row.name {
        "Framed Facet Mirror" => put(
            c,
            it,
            &[("frame", "metal-brushed")],
            "Rectangular mirror with beveled mirror tiles as its frame",
            |m| {
                m.face("mirror", &rect(-10.4, 10.4, 3.6, 32.4), 0., 0.5);
                m.border(
                    "frame",
                    &rect(-14., 14., 0., 36.),
                    &rect(-10.4, 10.4, 3.6, 32.4),
                    0.,
                    0.5,
                );
                let mut tile = |x: P2, z: P2| {
                    let q = |i: f64, y: f64| -> Vec<P3> {
                        rect(x[0] + i, x[1] - i, z[0] + i, z[1] - i)
                            .iter()
                            .map(|p| at(p[0], y, p[1]))
                            .collect()
                    };
                    m.loft("mirror", &[q(0.1, 0.45), q(0.1, 0.6), q(0.8, 1.)], false);
                };
                for i in 0..5 {
                    let x = [-14. + i as f64 * 5.6, -8.4 + i as f64 * 5.6];
                    tile(x, [0., 3.6]);
                    tile(x, [32.4, 36.]);
                }
                for i in 0..6 {
                    let z = [3.6 + i as f64 * 4.8, 8.4 + i as f64 * 4.8];
                    tile([-14., -10.4], z);
                    tile([10.4, 14.], z);
                }
            },
        ),
        "Rabs Octagonal Mirror" => put(
            c,
            it,
            &[("frame", "metal-black")],
            "Octagon mirror in a flat metal frame",
            |m| {
                let q = |r: f64| -> Vec<P2> {
                    (0..8)
                        .map(|i| (TAU * (i as f64 + 0.5) / 8.).sin_cos())
                        .map(|(s, k)| [r * k, 15. + r * s])
                        .collect()
                };
                m.border("frame", &q(16.), &q(14.6), 0., 1.2);
                m.face("mirror", &q(14.7), 0., 0.6);
            },
        ),
        "Rabs Round Mirror With Frame" => put(
            c,
            it,
            &[("frame", "metal-brass")],
            "Thirty inch round mirror in a slim frame",
            |m| {
                m.border("frame", &round(15., 15.), &round(14.2, 15.), 0., 1.1);
                m.face("mirror", &round(14.3, 15.), 0., 0.6);
            },
        ),
        "Rabs Round Mirror with Standout Frame" => put(
            c,
            it,
            &[("frame", "wood-walnut")],
            "Round mirror inside a deep projecting ring",
            |m| {
                m.border("frame", &round(16., 16.), &round(15., 16.), 0., 4.);
                m.border("accent", &round(15.1, 16.), &round(14., 16.), 0., 1.);
                m.face("mirror", &round(14.1, 16.), 0., 0.7);
            },
        ),
        "Rabs Ornate Mirror" => put(
            c,
            it.cost(420.),
            &[("frame", "metal-gold")],
            "Oval mirror with scrolls and a crest",
            |m| {
                let q = |k: f64| -> Vec<P2> {
                    circle(0., 0., 1., 32)
                        .iter()
                        .map(|p| [p[0] * (13. + k), 20. + p[1] * (18. + k)])
                        .collect()
                };
                m.border("frame", &q(2.), &q(0.), 0., 1.3);
                m.border("frame", &q(1.4), &q(0.6), 1.2, 1.9);
                m.face("mirror", &q(0.1), 0., 0.6);
                for i in 0..16 {
                    let (s, k) = (TAU * i as f64 / 16.).sin_cos();
                    m.pipe(
                        "frame",
                        &[
                            at(k * 14.6, 0.8, 20. + s * 19.6),
                            at(k * 16.6 - s * 1.6, 0.9, 20. + s * 21.6 + k * 1.6),
                        ],
                        |j| [1.1, 0.25][j],
                        6,
                        false,
                    );
                }
                for i in 0..5 {
                    let v = PI * (0.2 + 0.15 * i as f64);
                    m.pipe(
                        "frame",
                        &[at(0., 1., 39.4), at(6. * v.cos(), 1.4, 39.8 + 6. * v.sin())],
                        |j| [1.2, 0.4][j],
                        6,
                        false,
                    );
                }
            },
        ),
        "Rabs Triangle Mirror" => put(
            c,
            it,
            &[("frame", "metal-gold")],
            "Triangle mirror with a small ledge",
            |m| {
                let q = |i: f64| {
                    vec![
                        [-14. + i * 1.73, i],
                        [14. - i * 1.73, i],
                        [0., 24.25 - i * 2.],
                    ]
                };
                m.border("frame", &q(0.), &q(0.6), 0., 1.);
                m.face("mirror", &q(0.5), 0., 0.5);
                m.block("frame", [-14., 14.], [0., 3.], [-0.4, 0.05]);
            },
        ),
        "Elk Horns" => put(
            c,
            x_item(row, "Decor/Wall Decor")
                .words("X18,antlers,elk,trophy,wall decor")
                .wall(60.)
                .cost(240.),
            &[("frame", "wood-walnut"), ("wood", "paint-beige")],
            "Pair of antlers with six tines on a shield plaque",
            |m| {
                m.face(
                    "frame",
                    &[
                        [-4.5, 9.],
                        [-4., 3.],
                        [0., 0.],
                        [4., 3.],
                        [4.5, 9.],
                        [0., 10.5],
                    ],
                    0.,
                    1.,
                );
                m.pipe(
                    "wood",
                    &[at(-3., 1.6, 7.), at(3., 1.6, 7.)],
                    |_| 1.3,
                    8,
                    false,
                );
                for s in [-1., 1.] {
                    let beam = [
                        at(s * 2., 1.6, 7.),
                        at(s * 8., 5., 12.),
                        at(s * 15., 8., 20.),
                        at(s * 17., 8., 31.),
                        at(s * 13., 6., 41.),
                    ];
                    m.pipe("wood", &beam, |i| [1.1, 1., 0.85, 0.65, 0.15][i], 7, false);
                    for (p, q) in [
                        ([3.5, 2.6, 8.4], [5., 12., 9.]),
                        ([8., 5., 12.], [7., 14., 17.]),
                        ([13., 7.2, 17.4], [12., 16., 23.]),
                        ([16.4, 8., 26.], [20., 14., 32.]),
                        ([17., 8., 31.], [22., 6., 38.]),
                    ] {
                        m.pipe(
                            "wood",
                            &[at(s * p[0], p[1], p[2]), at(s * q[0], q[1], q[2])],
                            |i| [0.6, 0.1][i],
                            6,
                            false,
                        );
                    }
                }
            },
        ),
        _ => return false,
    }
    true
}

#[derive(Clone, Copy, PartialEq)]
enum Pile {
    Flat,
    Fringe,
    Round,
    Shag,
    Hide,
    Fur,
    Weave,
    Braid,
    Border,
}
type Rug = (f64, f64, Pile, &'static str, &'static str, &'static str);
/// Width, depth, make, ground finish, edge finish and pattern.
const FLOOR_RUGS: &[(&str, Rug)] = &[
    ("Colca West Elm Rug", (96., 60., Pile::Fringe, "fabric-cream", "fabric-cream", "z 22 50 20 34 coal z 50 50 20 34 terra z 78 50 20 34 coal z 22 50 9 15 cream z 50 50 9 15 cream z 78 50 9 15 cream")),
    ("Cow Hide Rug - Black and White", (84., 72., Pile::Hide, "paint-white", "paint-white", "d 32 62 16 20 black d 62 38 20 14 black d 66 70 10 12 black d 40 28 8 9 black")),
    ("Cow Hide Rug - Brown Multi", (88., 74., Pile::Hide, "paint-chocolate", "paint-chocolate", "d 50 52 9 30 cream d 32 40 9 12 terra d 68 64 11 13 terra d 66 32 6 8 cream")),
    ("Glory Hand Woven Rug", (90., 60., Pile::Weave, "fabric-beige", "wood-ash", "")),
    ("Rabs Bath Mat", (30., 20., Pile::Border, "fabric-white", "fabric-white", "r 50 50 68 6 gray r 50 68 68 3 gray r 50 32 68 3 gray")),
    ("Rabs Frans Hand Rug", (96., 72., Pile::Flat, "fabric-linen", "fabric-linen", "d 28 42 22 19 sage d 58 64 27 17 taupe d 74 32 15 18 terra l 14 80 88 84 coal")),
    ("Rabs Lemaster Rug", (108., 72., Pile::Border, "fabric-navy", "fabric-cream", "o 50 50 32 4 cream z 50 50 22 22 terra z 50 50 11 11 cream z 16 50 11 20 terra z 84 50 11 20 terra")),
    ("Rabs Mallory Marine Rug", (96., 72., Pile::Fringe, "fabric-navy", "fabric-cream", "r 50 84 92 4 sky r 50 16 92 4 sky z 26 50 19 30 teal z 50 50 19 30 aqua z 74 50 19 30 teal z 50 50 8 13 cream")),
    ("Rabs Mallory Rust Rug", (96., 72., Pile::Fringe, "fabric-red", "fabric-cream", "r 50 84 92 4 peach r 50 16 92 4 peach z 26 50 19 30 terra z 50 50 19 30 coral z 74 50 19 30 terra z 50 50 8 13 cream")),
    ("Rabs Morin Rust Rug", (120., 84., Pile::Flat, "paint-terracotta", "paint-terracotta", "r 50 50 84 76 wine r 50 50 76 66 terra o 50 50 28 3 butter o 50 50 18 3 butter d 50 50 9 9 wine t 12 14 9 13 butter v 88 86 9 13 butter")),
    ("Rabs Orlie Rug", (96., 60., Pile::Flat, "fabric-cream", "fabric-cream", "h 20 50 24 34 mustard u 40 50 24 34 slate h 60 50 24 34 blush u 80 50 24 34 sage")),
    ("Rabs Realistic Rug 2", (96., 60., Pile::Fringe, "fabric-gray", "fabric-cream", "r 50 50 86 78 slate r 50 50 78 66 gray z 50 50 34 24 cream z 50 50 24 15 slate")),
    ("Rabs Realistic Rug 2", (120., 96., Pile::Fringe, "fabric-gray", "fabric-cream", "r 50 50 86 78 slate r 50 50 78 66 gray z 32 50 24 28 cream z 68 50 24 28 cream z 32 50 13 15 slate z 68 50 13 15 slate")),
    ("Rabs Realistic Rug-Aztec", (96., 60., Pile::Fringe, "fabric-red", "fabric-cream", "z 50 50 40 36 black z 50 50 30 26 mustard z 50 50 18 15 red t 14 10 14 20 cream v 14 90 14 20 cream t 86 10 14 20 cream v 86 90 14 20 cream")),
    ("Rabs Realistic Rug-Aztec 2", (96., 60., Pile::Fringe, "fabric-teal", "fabric-cream", "r 12 50 5 90 cream r 88 50 5 90 cream z 32 50 20 36 terra z 50 50 20 36 cream z 68 50 20 36 terra z 32 50 9 16 cream z 50 50 9 16 terra z 68 50 9 16 cream")),
    ("Rabs Realistic Rug-Aztec 3", (108., 72., Pile::Fringe, "fabric-beige", "fabric-charcoal", "r 50 82 94 7 coal r 50 18 94 7 coal t 20 30 13 20 terra t 40 30 13 20 coal t 60 30 13 20 terra t 80 30 13 20 coal v 20 72 13 20 coal v 40 72 13 20 terra v 60 72 13 20 coal v 80 72 13 20 terra")),
    ("Rabs Realistic Rug-Too Funky", (96., 72., Pile::Flat, "velvet-mustard", "velvet-mustard", "o 28 36 30 6 plum o 28 36 17 6 coral o 68 62 34 7 teal o 68 62 20 7 rose d 68 62 8 8 yellow d 28 36 6 6 aqua")),
    ("Rabs Tripoli Rug", (120., 84., Pile::Border, "fabric-linen", "fabric-gray", "l 20 14 80 86 gray l 20 86 80 14 gray l 50 10 50 90 gray l 10 50 90 50 gray z 50 50 24 24 slate z 50 50 12 12 cream")),
    ("Round Jute Rug", (72., 72., Pile::Braid, "wood-ash", "wood-ash", "")),
    ("Shag Rug", (84., 60., Pile::Shag, "fabric-white", "fabric-white", "")),
    ("small fur rug", (38., 26., Pile::Fur, "fabric-white", "fabric-white", "")),
    ("UNIVERSAL RUG", (96., 72., Pile::Flat, "fabric-gray", "fabric-gray", "")),
    ("UNIVERSAL RUG WITH BORDER", (96., 72., Pile::Border, "fabric-beige", "fabric-charcoal", "")),
    ("UNIVERSAL RUG-2", (96., 30., Pile::Border, "fabric-blue", "fabric-cream", "")),
    ("UNIVERSAL RUG-3", (72., 72., Pile::Round, "fabric-green", "fabric-cream", "")),
    ("WOVEN RUG", (72., 48., Pile::Weave, "fabric-cream", "fabric-tweed", "")),
];
fn floor_covers(c: &mut Catalog, row: Row, n: usize) -> bool {
    let Some((w, d, pile, base, edge, art)) = pick(FLOOR_RUGS, row.name, n).copied() else {
        return false;
    };
    let it = x_item(row, RUGS)
        .words("X18,rug,carpet,floor,textile")
        .cost(w * d * 0.055)
        .island();
    put(
        c,
        it,
        &[("rug", base), ("accent", edge)],
        "Low textile with a modeled pattern in its own colors",
        |m| {
            let a = w * 0.5;
            let mut top = 0.35;
            match pile {
                Pile::Flat | Pile::Fringe => {
                    pad(m, "rug", [-a, a], [0., d], [0., 0.35], 0.3);
                    if pile == Pile::Fringe {
                        let n = (d / 2.4) as usize;
                        for i in 0..n {
                            let y = lerp(0.3, d - 0.9, i as f64 / (n - 1) as f64);
                            for x in [[-a - 3., -a + 0.1], [a - 0.1, a + 3.]] {
                                m.block("accent", x, [y, y + 0.6], [0.02, 0.16]);
                            }
                        }
                    }
                }
                Pile::Border => {
                    pad(m, "accent", [-a, a], [0., d], [0., 0.35], 0.3);
                    let i = w.min(d) * 0.08;
                    m.block("rug", [-a + i, a - i], [i, d - i], [0.2, 0.46]);
                    top = 0.46;
                }
                Pile::Round => {
                    m.lathe(
                        "accent",
                        [0., a],
                        &[[a - 0.2, 0.], [a, 0.1], [a, 0.3], [a - 0.2, 0.36]],
                        32,
                    );
                    m.lathe("rug", [0., a], &[[a * 0.88, 0.2], [a * 0.88, 0.46]], 32);
                }
                Pile::Braid => {
                    for i in 0..8 {
                        let r = a * (1. - i as f64 / 8.);
                        let g = a / 8.;
                        if i == 7 {
                            m.lathe(
                                "rug",
                                [0., a],
                                &[[r - 0.1, 0.], [r - 0.1, 0.4], [r * 0.5, 0.62]],
                                20,
                            );
                        } else {
                            let ring = |r: f64, z: f64| lift(&circle(0., a, r, 24), z);
                            m.loft(
                                "rug",
                                &[
                                    ring(r, 0.),
                                    ring(r - g * 0.25, 0.6),
                                    ring(r - g * 0.75, 0.6),
                                    ring(r - g + 0.06, 0.),
                                ],
                                true,
                            );
                        }
                    }
                }
                Pile::Shag | Pile::Fur => {
                    let fur = pile == Pile::Fur;
                    let h = if fur { 1.5 } else { 1.1 };
                    let q = oval_at(
                        a - 1.5,
                        d * 0.5 - 1.5,
                        [0., d * 0.5],
                        if fur { 2.4 } else { 30. },
                    );
                    m.prism("rug", &q, 0., 0.5);
                    let (nx, ny) = if fur { (9, 7) } else { (15, 11) };
                    for i in 0..nx {
                        for j in 0..ny {
                            let k = i * ny + j;
                            let (u, v) = (
                                (i as f64 + 0.5) / nx as f64 * 2. - 1.,
                                (j as f64 + 0.5) / ny as f64 * 2. - 1.,
                            );
                            if fur && u * u + v * v > 1. {
                                continue;
                            }
                            let p = at(u * (a - 1.), d * 0.5 + v * (d * 0.5 - 1.), 0.4);
                            leaf(
                                m,
                                "rug",
                                p,
                                vary(k) * TAU,
                                0.35 + vary(k + 900) * 0.4,
                                w / nx as f64 * 0.95,
                                w / nx as f64 * 0.7,
                                SPEAR,
                                0.,
                            );
                            if vary(k + 77) > 0.4 {
                                stud_up(m, "rug", p, 1.3, h);
                            }
                        }
                    }
                }
                Pile::Hide => {
                    // Body, neck, four legs and tail.
                    let half = [
                        [0., 4.],
                        [10., 6.],
                        [16., 2.],
                        [24., 0.],
                        [27., 5.],
                        [20., 16.],
                        [19., 26.],
                        [22., 38.],
                        [21., 50.],
                        [30., 60.],
                        [29., 66.],
                        [19., 64.],
                        [9., 66.],
                        [3., 72.],
                    ];
                    let k = [w / 60., d / 72.];
                    let mut q: Vec<P2> = half.iter().map(|p| [p[0] * k[0], p[1] * k[1]]).collect();
                    q.extend(
                        half.iter()
                            .rev()
                            .filter(|p| p[0] > 0.)
                            .map(|p| [-p[0] * k[0], p[1] * k[1]]),
                    );
                    m.prism("rug", &q, 0., 0.3);
                    top = 0.3;
                }
                Pile::Weave => {
                    let thick = w > 80.;
                    m.block("rug", [-a, a], [0., d], [0., 0.2]);
                    let (nx, ny) = if thick { (9, 6) } else { (12, 8) };
                    for i in 0..nx {
                        for j in 0..ny {
                            let x = [
                                lerp(-a, a, i as f64 / nx as f64),
                                lerp(-a, a, (i + 1) as f64 / nx as f64),
                            ];
                            let y = [
                                lerp(0., d, j as f64 / ny as f64),
                                lerp(0., d, (j + 1) as f64 / ny as f64),
                            ];
                            let g = [(x[1] - x[0]) * 0.18, (y[1] - y[0]) * 0.18];
                            if (i + j) % 2 == 0 {
                                m.block(
                                    "accent",
                                    [x[0] + 0.05, x[1] - 0.05],
                                    [y[0] + g[1], y[1] - g[1]],
                                    [0.15, 0.42],
                                );
                            } else {
                                m.block(
                                    "rug",
                                    [x[0] + g[0], x[1] - g[0]],
                                    [y[0] + 0.05, y[1] - 0.05],
                                    [0.15, 0.42],
                                );
                            }
                        }
                    }
                }
            }
            if !art.is_empty() {
                // Lay the picture plane flat, facing up.
                m.within(
                    Frame {
                        m: [[1., 0., 0.], [0., 0., -1.], [0., 1., 0.]],
                        o: at(0., d, 0.),
                    },
                    |m| compose(m, w, d, 0., top, art),
                );
            }
        },
    );
    true
}
/// Small upright spike with a square foot.
fn stud_up(m: &mut Mesh, slot: &'static str, p: P3, r: f64, h: f64) {
    let q = [
        at(p[0] - r, p[1] - r, p[2]),
        at(p[0] + r, p[1] - r, p[2]),
        at(p[0] + r, p[1] + r, p[2]),
        at(p[0] - r, p[1] + r, p[2]),
        at(p[0], p[1], p[2] + h),
    ];
    m.solid(
        slot,
        &q,
        &[
            [0, 1, 4],
            [1, 2, 4],
            [2, 3, 4],
            [3, 0, 4],
            [0, 2, 1],
            [0, 3, 2],
        ],
    );
}

// Countertop and shelf items

/// Thin walled vessel, open at the top.
fn vessel(m: &mut Mesh, slot: &'static str, c: P2, z: f64, q: &[P2], wall: f64) {
    let last = q.len() - 1;
    let mut p: Vec<P2> = q.iter().map(|p| [p[0], z + p[1]]).collect();
    p.extend(
        q.iter()
            .rev()
            .map(|p| [(p[0] - wall).max(0.05), z + p[1].max(wall)]),
    );
    p[last + 1][1] = z + q[last][1];
    m.lathe(slot, c, &p, 14);
}
fn handle(m: &mut Mesh, slot: &'static str, c: P3, r: f64, h: f64, out: f64) {
    let q = [
        at(c[0] + r, c[1], c[2] + h * 0.78),
        at(c[0] + r + out, c[1], c[2] + h * 0.74),
        at(c[0] + r + out, c[1], c[2] + h * 0.24),
        at(c[0] + r, c[1], c[2] + h * 0.2),
    ];
    m.tube(slot, &curve(&q, out * 0.6), (h * 0.045).clamp(0.12, 0.4), 5);
}
/// Places items given as kind, x, y, z, width and height.
fn things(m: &mut Mesh, list: &[Lay]) {
    for (i, &(kind, x, y, z, w, h)) in list.iter().enumerate() {
        let r = w * 0.5;
        let c = [x, y];
        let up = |q: &[P2]| -> Vec<P2> { q.iter().map(|p| [p[0] * r, z + p[1] * h]).collect() };
        match kind {
            "wine" | "liquor" | "round" | "oil" => {
                let q: &[P2] = match kind {
                    "wine" => &[
                        [0.95, 0.],
                        [1., 0.02],
                        [1., 0.58],
                        [0.85, 0.66],
                        [0.38, 0.76],
                        [0.36, 0.9],
                    ],
                    "liquor" => &[
                        [0.95, 0.],
                        [1., 0.02],
                        [1., 0.62],
                        [0.8, 0.68],
                        [0.34, 0.72],
                        [0.34, 0.88],
                    ],
                    "round" => &[
                        [0.7, 0.],
                        [1., 0.12],
                        [1., 0.42],
                        [0.6, 0.6],
                        [0.28, 0.68],
                        [0.28, 0.88],
                    ],
                    _ => &[
                        [0.95, 0.],
                        [1., 0.03],
                        [0.92, 0.5],
                        [0.4, 0.72],
                        [0.3, 0.88],
                    ],
                };
                m.lathe("bottle", c, &up(q), 12);
                m.lathe(
                    "foil",
                    c,
                    &up(&[[0.4, 0.88], [0.42, 0.89], [0.42, 0.99], [0.36, 1.]]),
                    10,
                );
                m.lathe(
                    "label",
                    c,
                    &up(&[[1.015, 0.16], [1.03, 0.17], [1.03, 0.42], [1.015, 0.43]]),
                    12,
                );
                if kind == "oil" {
                    bar6(
                        m,
                        "foil",
                        at(x, y, z + h * 0.98),
                        at(x + r * 0.7, y, z + h * 1.1),
                        0.16,
                    );
                }
            }
            "square" => {
                m.soft(
                    "bottle",
                    [x - r, x + r],
                    [y - r * 0.8, y + r * 0.8],
                    [z, z + h * 0.7],
                    r * 0.3,
                );
                m.lathe(
                    "foil",
                    c,
                    &up(&[[0.36, 0.69], [0.36, 0.8], [0.5, 0.81], [0.5, 1.]]),
                    10,
                );
                m.block(
                    "label",
                    [x - r * 0.75, x + r * 0.75],
                    [y + r * 0.7, y + r * 0.84],
                    [z + h * 0.15, z + h * 0.52],
                );
            }
            "jar" => {
                m.lathe(
                    "fill",
                    c,
                    &up(&[[0.88, 0.03], [0.9, 0.05], [0.9, 0.62], [0.7, 0.66]]),
                    12,
                );
                vessel(
                    m,
                    "jar",
                    c,
                    z,
                    &[
                        [r * 0.92, 0.],
                        [r, h * 0.05],
                        [r, h * 0.76],
                        [r * 0.82, h * 0.86],
                    ],
                    r * 0.06,
                );
                m.lathe(
                    "foil",
                    c,
                    &up(&[[0.9, 0.85], [0.92, 0.87], [0.92, 0.98], [0.8, 1.]]),
                    12,
                );
            }
            "canister" => {
                m.lathe(
                    "dish",
                    c,
                    &up(&[[0.94, 0.], [1., 0.04], [1., 0.84], [0.96, 0.86]]),
                    14,
                );
                m.lathe(
                    "board",
                    c,
                    &up(&[
                        [0.98, 0.85],
                        [1.02, 0.87],
                        [1.02, 0.93],
                        [0.3, 0.94],
                        [0.2, 0.96],
                        [0.24, 1.],
                    ]),
                    12,
                );
            }
            "mug" => {
                vessel(
                    m,
                    "dish",
                    c,
                    z,
                    &[[r * 0.86, 0.], [r, h * 0.1], [r, h]],
                    r * 0.1,
                );
                handle(m, "dish", at(x, y, z), r, h, r * 0.7);
            }
            "teacup" => {
                m.lathe(
                    "dish",
                    c,
                    &[
                        [r * 0.8, z],
                        [r * 1.5, z + 0.35],
                        [r * 1.5, z + 0.45],
                        [r * 0.6, z + 0.3],
                    ],
                    14,
                );
                vessel(
                    m,
                    "dish",
                    c,
                    z + 0.3,
                    &[[r * 0.5, 0.], [r * 0.9, h * 0.4], [r, h]],
                    r * 0.1,
                );
                handle(m, "dish", at(x, y, z + 0.3), r * 0.95, h, r * 0.5);
            }
            "bowl" => vessel(
                m,
                "dish",
                c,
                z,
                &[
                    [r * 0.42, 0.],
                    [r * 0.45, h * 0.12],
                    [r * 0.82, h * 0.5],
                    [r, h],
                ],
                (r * 0.07).max(0.12),
            ),
            "woodbowl" => vessel(
                m,
                "board",
                c,
                z,
                &[[r * 0.5, 0.], [r * 0.86, h * 0.4], [r, h]],
                r * 0.1,
            ),
            "bowls" => {
                for k in 0..4 {
                    let f = 1. - k as f64 * 0.05;
                    let z = z + k as f64 * h * 0.2;
                    vessel(
                        m,
                        "dish",
                        c,
                        z,
                        &[[r * 0.42 * f, 0.], [r * 0.8 * f, h * 0.2], [r * f, h * 0.4]],
                        r * 0.05,
                    );
                }
            }
            "plates" => {
                let n = (h / 0.45).round().max(1.) as usize;
                for k in 0..n {
                    let z = z + k as f64 * 0.45;
                    m.lathe(
                        "dish",
                        c,
                        &[
                            [r * 0.6, z],
                            [r * 0.98, z + 0.55],
                            [r, z + 0.62],
                            [r * 0.95, z + 0.66],
                            [r * 0.62, z + 0.2],
                        ],
                        18,
                    );
                }
            }
            "books" => {
                let n = (h / 1.4).round().max(1.) as usize;
                for k in 0..n {
                    let t = h / n as f64;
                    let turn = [0.06, -0.1, 0.16, -0.04][k % 4];
                    let slot = ["cover", "cover2", "cover3"][k % 3];
                    m.place(at(x, y, z + k as f64 * t), turn, |m| {
                        book_flat(m, slot, w * (1. - 0.05 * k as f64), t)
                    });
                }
            }
            "bookrow" => {
                let n = (w / 1.5).round().max(2.) as usize;
                for k in 0..n {
                    let t = w / n as f64;
                    let x0 = x - r + k as f64 * t;
                    let hk = h * [1., 0.88, 0.95, 0.8, 0.92][k % 5];
                    let d = h * [0.68, 0.62, 0.7][k % 3];
                    let slot = ["cover", "cover2", "cover3"][(k * 2) % 3];
                    m.block(slot, [x0 + 0.03, x0 + t - 0.03], [y, y + d], [z, z + hk]);
                    m.block(
                        "pages",
                        [x0 + 0.12, x0 + t - 0.12],
                        [y - 0.04, y + d - 0.15],
                        [z + 0.1, z + hk + 0.03],
                    );
                }
            }
            "leanbook" => m.tilt(at(x, y, z), -0.2, |m| {
                m.block("cover", [-r, r], [0., 1.2], [0., h]);
                m.block(
                    "pages",
                    [-r + 0.1, r + 0.04],
                    [0.12, 1.08],
                    [0.12, h - 0.12],
                );
            }),
            "board" | "boardround" | "boardpaddle" => m.tilt(at(x, y, z), -0.16, |m| {
                let q: Vec<P2> = match kind {
                    "boardround" => circle(0., r, r, 20),
                    "boardpaddle" => {
                        let mut q = rounded(-r, r, 0., h * 0.74, r * 0.3, 2);
                        q.splice(
                            3..3,
                            [
                                [r * 0.24, h * 0.76],
                                [r * 0.2, h * 0.97],
                                [r * 0.08, h],
                                [-r * 0.08, h],
                                [-r * 0.2, h * 0.97],
                                [-r * 0.24, h * 0.76],
                            ],
                        );
                        q
                    }
                    _ => rounded(-r, r, 0., h, r * 0.15, 2),
                };
                m.face("board", &q, i as f64 * 0.02, 0.8);
                if kind == "board" {
                    m.face(
                        "black",
                        &rounded(-r * 0.3, r * 0.3, h * 0.88, h * 0.93, 0.3, 1),
                        0.7,
                        0.83,
                    );
                }
            }),
            "slab" => m.soft(
                "board",
                [x - r, x + r],
                [y - h * 0.5, y + h * 0.5],
                [z, z + 1.],
                0.5,
            ),
            "knives" => m.tilt(at(x, y, z), -0.3, |m| {
                m.block("board", [-r, r], [0., 4.4], [1.2, h * 0.68]);
                for k in 0..5 {
                    let px = lerp(-r * 0.7, r * 0.7, k as f64 / 4.);
                    let py = if k % 2 == 0 { 1.2 } else { 3. };
                    m.block(
                        "black",
                        [px - 0.3, px + 0.3],
                        [py - 0.45, py + 0.45],
                        [h * 0.68, h * 0.94 + (k % 3) as f64 * 0.3],
                    );
                }
            }),
            "crock" => {
                let deep = h * 0.5;
                vessel(
                    m,
                    "dish",
                    c,
                    z,
                    &[[r * 0.9, 0.], [r, deep * 0.1], [r, deep]],
                    r * 0.1,
                );
                for k in 0..6 {
                    let (s, e) = (TAU * k as f64 / 6. + 0.4).sin_cos();
                    let tip = at(
                        x + e * r * 1.3,
                        y + s * r * 1.3,
                        z + h * (0.86 + 0.03 * (k % 4) as f64),
                    );
                    let slot = if k % 2 == 0 { "board" } else { "steel" };
                    bar6(
                        m,
                        slot,
                        at(x + e * r * 0.4, y + s * r * 0.4, z + deep * 0.3),
                        tip,
                        0.18,
                    );
                    match k % 3 {
                        0 => m.pipe(
                            slot,
                            &[
                                at(tip[0], tip[1], tip[2] - 0.3),
                                at(tip[0] + e * 0.2, tip[1] + s * 0.2, tip[2] + 1.),
                                at(tip[0] + e * 0.4, tip[1] + s * 0.4, tip[2] + 2.),
                            ],
                            |i| [0.2, 0.9, 0.35][i],
                            8,
                            false,
                        ),
                        1 => m.block(
                            slot,
                            [tip[0] - 0.9, tip[0] + 0.9],
                            [tip[1] - 0.12, tip[1] + 0.12],
                            [tip[2] - 0.2, tip[2] + 2.4],
                        ),
                        _ => m.ball(slot, at(tip[0], tip[1], tip[2] + 0.6), 0.9),
                    }
                }
            }
            "shaker" => {
                m.lathe("dish", c, &up(&[[0.8, 0.], [1., 0.1], [0.72, 0.74]]), 12);
                m.lathe(
                    "steel",
                    c,
                    &up(&[[0.74, 0.73], [0.76, 0.76], [0.6, 0.94], [0.2, 1.]]),
                    12,
                );
            }
            "grinder" => {
                m.lathe(
                    "board",
                    c,
                    &up(&[
                        [0.95, 0.],
                        [1., 0.03],
                        [0.62, 0.3],
                        [0.8, 0.62],
                        [0.6, 0.68],
                    ]),
                    12,
                );
                m.lathe(
                    "board",
                    c,
                    &up(&[[0.5, 0.67], [0.85, 0.72], [0.9, 0.84], [0.4, 0.93]]),
                    12,
                );
                m.ball("foil", at(x, y, z + h * 0.96), h * 0.04);
            }
            "press" => {
                m.lathe("liquid", c, &up(&[[0.9, 0.04], [0.9, 0.5]]), 12);
                vessel(
                    m,
                    "jar",
                    c,
                    z,
                    &[[r * 0.94, 0.], [r, 0.2], [r, h * 0.78]],
                    r * 0.05,
                );
                m.lathe(
                    "steel",
                    c,
                    &up(&[[1.04, 0.76], [1.04, 0.8], [0.5, 0.86], [0.1, 0.87]]),
                    12,
                );
                bar6(
                    m,
                    "steel",
                    at(x, y, z + h * 0.5),
                    at(x, y, z + h * 0.97),
                    0.12,
                );
                m.ball("black", at(x, y, z + h * 0.97), h * 0.04);
                handle(m, "black", at(x, y, z), r, h * 0.8, r * 0.7);
            }
            "wineglass" | "martini" | "margarita" | "flute" => {
                let q: &[P2] = match kind {
                    "wineglass" => &[
                        [0.8, 0.],
                        [0.82, 0.01],
                        [0.1, 0.04],
                        [0.08, 0.42],
                        [0.7, 0.54],
                        [1., 0.72],
                        [0.82, 1.],
                    ],
                    "martini" => &[
                        [0.66, 0.],
                        [0.68, 0.01],
                        [0.08, 0.04],
                        [0.06, 0.55],
                        [1., 1.],
                    ],
                    "margarita" => &[
                        [0.7, 0.],
                        [0.72, 0.01],
                        [0.09, 0.04],
                        [0.08, 0.5],
                        [0.42, 0.56],
                        [0.46, 0.72],
                        [0.92, 0.82],
                        [1., 1.],
                    ],
                    _ => &[
                        [0.9, 0.],
                        [0.92, 0.01],
                        [0.12, 0.03],
                        [0.1, 0.36],
                        [0.8, 0.5],
                        [0.9, 0.7],
                        [0.78, 1.],
                    ],
                };
                let cup = q.iter().position(|p| p[1] > 0.3).unwrap();
                let mut p = up(q);
                p.extend(
                    q[cup + 1..]
                        .iter()
                        .rev()
                        .map(|p| [(p[0] - 0.06) * r, z + p[1] * h]),
                );
                p.push([0.02, z + (q[cup][1] + 0.04) * h]);
                m.lathe("jar", c, &p, 14);
            }
            "tumbler" => vessel(m, "jar", c, z, &[[r * 0.84, 0.], [r, h]], r * 0.08),
            "drink" => {
                vessel(m, "jar", c, z, &[[r * 0.84, 0.], [r, h]], r * 0.08);
                m.lathe("liquid", c, &up(&[[0.76, 0.1], [0.84, 0.6]]), 12);
            }
            "orange" | "apple" | "lemon" => {
                let slot = match kind {
                    "orange" => "paint-coral",
                    "apple" => "paint-red",
                    _ => "paint-yellow",
                };
                m.lathe(
                    slot,
                    c,
                    &up(&[
                        [0.3, 0.02],
                        [0.9, 0.22],
                        [1., 0.5],
                        [0.8, 0.82],
                        [0.2, 0.98],
                    ]),
                    10,
                );
                bar6(
                    m,
                    "stem",
                    at(x, y, z + h * 0.94),
                    at(x + 0.1, y, z + h * 1.08),
                    0.07,
                );
            }
            "candle" => {
                m.lathe(
                    "wax",
                    c,
                    &up(&[[0.96, 0.], [1., 0.03], [1., 0.95], [0.6, 0.93]]),
                    12,
                );
                bar6(
                    m,
                    "black",
                    at(x, y, z + h * 0.9),
                    at(x, y, z + h * 0.92 + 0.5),
                    0.05,
                );
            }
            "towels" => {
                let n = (h / 1.4).round().max(1.) as usize;
                for k in 0..n {
                    let z = z + h * k as f64 / n as f64;
                    let g = k as f64 * 0.15;
                    pad(
                        m,
                        "fabric",
                        [x - r + g, x + r - g],
                        [y - r * 0.7, y + r * 0.7 - g],
                        [z, z + h / n as f64],
                        0.7,
                    );
                    m.tube(
                        "accent",
                        &[
                            at(
                                x - r + g + 0.2,
                                y + r * 0.7 - g - 0.3,
                                z + h / n as f64 * 0.5,
                            ),
                            at(
                                x + r - g - 0.2,
                                y + r * 0.7 - g - 0.3,
                                z + h / n as f64 * 0.5,
                            ),
                        ],
                        h / n as f64 * 0.42,
                        6,
                    );
                }
            }
            "rolled" => {
                m.tube(
                    "fabric",
                    &[at(x - r, y, z + h * 0.5), at(x + r, y, z + h * 0.5)],
                    h * 0.5,
                    12,
                );
                for s in [-1., 1.] {
                    m.tube(
                        "accent",
                        &[
                            at(x + s * r, y, z + h * 0.5),
                            at(x + s * (r + 0.05), y, z + h * 0.5),
                        ],
                        h * 0.22,
                        8,
                    );
                }
            }
            "basket" => basket(m, c, z, r, h, 5),
            "tray" => {
                let q = |k: f64, z: f64| {
                    lift(
                        &rounded(
                            x - r + k,
                            x + r - k,
                            y - h * 0.5 + k,
                            y + h * 0.5 - k,
                            0.8,
                            1,
                        ),
                        z,
                    )
                };
                m.loft(
                    "board",
                    &[
                        q(0.2, z),
                        q(0., z + 1.1),
                        q(0.35, z + 1.1),
                        q(0.5, z + 0.35),
                    ],
                    false,
                );
            }
            "vase" => vessel(
                m,
                "dish",
                c,
                z,
                &[
                    [r * 0.6, 0.],
                    [r, h * 0.35],
                    [r * 0.8, h * 0.68],
                    [r * 0.4, h * 0.86],
                    [r * 0.52, h],
                ],
                r * 0.08,
            ),
            "sprig" => {
                for k in 0..7 {
                    let a = k as f64 * 2.4;
                    let l = h * (0.7 + 0.3 * ((k * 3) % 5) as f64 / 4.);
                    let tip = at(x + a.cos() * r * 0.6, y + a.sin() * r * 0.6, z + l * 0.8);
                    m.tube("stem", &[at(x, y, z), tip], 0.08, 4);
                    for j in 0..3 {
                        let t = 0.5 + j as f64 * 0.22;
                        let p = at(lerp(x, tip[0], t), lerp(y, tip[1], t), lerp(z, tip[2], t));
                        leaf(
                            m,
                            "plant",
                            p,
                            a + (j as f64 - 1.) * 1.5,
                            0.5,
                            h * 0.26,
                            h * 0.13,
                            OVAL,
                            0.1,
                        );
                    }
                }
            }
            "pump" => {
                m.lathe(
                    "dish",
                    c,
                    &up(&[[0.9, 0.], [1., 0.04], [1., 0.62], [0.5, 0.7], [0.42, 0.74]]),
                    12,
                );
                m.lathe(
                    "steel",
                    c,
                    &up(&[[0.44, 0.73], [0.44, 0.8], [0.16, 0.81], [0.16, 0.95]]),
                    8,
                );
                m.block(
                    "steel",
                    [x - r * 0.3, x + r * 0.3],
                    [y - r * 0.3, y + r * 1.2],
                    [z + h * 0.94, z + h],
                );
            }
            "diffuser" => {
                m.lathe(
                    "bottle",
                    c,
                    &up(&[[0.9, 0.], [1., 0.05], [1., 0.36], [0.4, 0.46], [0.4, 0.52]]),
                    12,
                );
                for k in 0..6 {
                    let (s, e) = (TAU * k as f64 / 6.).sin_cos();
                    m.tube(
                        "board",
                        &[
                            at(x, y, z + h * 0.2),
                            at(x + e * r * 0.9, y + s * r * 0.9, z + h),
                        ],
                        0.07,
                        4,
                    );
                }
            }
            "perfume" => {
                m.soft(
                    "bottle",
                    [x - r, x + r],
                    [y - r * 0.5, y + r * 0.5],
                    [z, z + h * 0.66],
                    r * 0.25,
                );
                m.lathe(
                    "foil",
                    c,
                    &up(&[[0.3, 0.65], [0.3, 0.72], [0.46, 0.73], [0.42, 1.]]),
                    10,
                );
            }
            "stopper" => {
                m.lathe(
                    "bottle",
                    c,
                    &up(&[
                        [0.6, 0.],
                        [1., 0.14],
                        [0.9, 0.36],
                        [0.24, 0.52],
                        [0.26, 0.66],
                    ]),
                    12,
                );
                m.ball("jar", at(x, y, z + h * 0.82), h * 0.16);
            }
            "soap" => pad(
                m,
                "wax",
                [x - r, x + r],
                [y - r * 0.6, y + r * 0.6],
                [z, z + h],
                0.5,
            ),
            "cocktail" => {
                m.lathe(
                    "steel",
                    c,
                    &up(&[
                        [0.78, 0.],
                        [0.8, 0.02],
                        [1., 0.6],
                        [1.02, 0.61],
                        [0.66, 0.8],
                        [0.6, 0.81],
                        [0.56, 0.96],
                        [0.3, 1.],
                    ]),
                    14,
                );
            }
            "bottlecap" => {
                m.lathe(
                    "bottle",
                    c,
                    &up(&[[0.95, 0.], [1., 0.03], [1., 0.8], [0.8, 0.85]]),
                    10,
                );
                m.lathe(
                    "foil",
                    c,
                    &up(&[[0.86, 0.84], [0.88, 0.85], [0.88, 0.98], [0.8, 1.]]),
                    10,
                );
                m.lathe(
                    "label",
                    c,
                    &up(&[[1.02, 0.2], [1.04, 0.21], [1.04, 0.62], [1.02, 0.63]]),
                    10,
                );
            }
            "pan" => {
                vessel(
                    m,
                    "steel",
                    c,
                    z,
                    &[[r * 0.94, 0.], [r, h * 0.12], [r, h]],
                    0.16,
                );
                m.lathe(
                    "steel",
                    c,
                    &[
                        [r + 0.1, z + h],
                        [r + 0.1, z + h + 0.15],
                        [r * 0.4, z + h + 0.7],
                        [0.7, z + h + 0.8],
                    ],
                    16,
                );
                m.lathe(
                    "black",
                    c,
                    &[
                        [0.35, z + h + 0.75],
                        [0.35, z + h + 1.1],
                        [0.9, z + h + 1.3],
                        [0.7, z + h + 1.6],
                    ],
                    10,
                );
                m.pipe(
                    "steel",
                    &[
                        at(x + r - 0.1, y, z + h * 0.75),
                        at(x + r + 7.5, y, z + h * 0.95),
                    ],
                    |i| [0.5, 0.35][i],
                    6,
                    false,
                );
            }
            "box" => m.block(
                "board",
                [x - r, x + r],
                [y - r * 0.7, y + r * 0.7],
                [z, z + h],
            ),
            "loaf" => pad(
                m,
                "fill",
                [x - r, x + r],
                [y - r * 0.45, y + r * 0.45],
                [z, z + h],
                1.6,
            ),
            other => panic!("No counter item {other}"),
        }
    }
}
fn book_flat(m: &mut Mesh, slot: &'static str, w: f64, t: f64) {
    let (a, b) = (w * 0.5, w * 0.36);
    m.block(
        "pages",
        [-a + 0.1, a - 0.15],
        [-b + 0.15, b - 0.15],
        [t * 0.1, t * 0.9],
    );
    m.block(slot, [-a, a], [-b, b], [0., t * 0.12]);
    m.block(slot, [-a, a], [-b, b], [t * 0.88, t]);
    m.block(slot, [-a - 0.1, -a + 0.12], [-b, b], [0., t]);
}
fn basket(m: &mut Mesh, c: P2, z: f64, r: f64, h: f64, rows: usize) {
    let mut q = vec![[r * 0.8, 0.]];
    for i in 0..rows {
        let t = i as f64 / rows as f64;
        let k = lerp(r * 0.82, r, t);
        q.push([k + 0.3, h * (t + 0.3 / rows as f64)]);
        q.push([k, h * (t + 0.95 / rows as f64)]);
    }
    vessel(m, "wicker", c, z, &q, 0.5);
    for s in [-1., 1.] {
        let p = [
            at(c[0] + s * r * 0.98, c[1] - r * 0.3, z + h * 0.92),
            at(c[0] + s * r * 1.02, c[1] - r * 0.3, z + h * 1.18),
            at(c[0] + s * r * 1.02, c[1] + r * 0.3, z + h * 1.18),
            at(c[0] + s * r * 0.98, c[1] + r * 0.3, z + h * 0.92),
        ];
        m.tube("wicker", &curve(&p, 1.), 0.3, 5);
    }
}

type Set = (&'static str, &'static [Fin], &'static [Lay]);
const GLASSY: &[Fin] = &[("bottle", "glass-clear"), ("foil", "metal-brushed")];
const WARM: &[Fin] = &[
    ("cover", "paint-terracotta"),
    ("cover2", "paint-cream"),
    ("cover3", "paint-olive"),
];
const COOL: &[Fin] = &[
    ("cover", "paint-teal"),
    ("cover2", "paint-charcoal"),
    ("cover3", "paint-sky"),
];
const BRIGHT: &[Fin] = &[
    ("cover", "paint-red"),
    ("cover2", "paint-mustard"),
    ("cover3", "paint-navy"),
];
const PLAINC: &[Fin] = &[
    ("cover", "paint-ivory"),
    ("cover2", "paint-taupe"),
    ("cover3", "paint-slate"),
];
/// Category, finishes and arrangement of each counter or shelf set.
const SETS: &[(&str, Set)] = &[
    (
        "Bath Countertop Items 1",
        (
            BATH,
            &[],
            &[
                ("tray", 0., 0., 0., 14., 8.),
                ("pump", -4., 0., 0.4, 3., 7.),
                ("candle", 0.5, 0.6, 0.4, 3., 3.5),
                ("soap", 4.4, 0.5, 0.4, 3.4, 1.1),
            ],
        ),
    ),
    (
        "Bath Countertop Items 2",
        (
            BATH,
            &[("dish", "ceramic-black")],
            &[
                ("vase", -6., 0., 0., 4., 9.),
                ("sprig", -6., 0., 8., 7., 7.),
                ("jar", 0., 0., 0., 4., 6.),
                ("jar", 4.6, 0.5, 0., 3.4, 4.6),
                ("pump", 9., 0., 0., 2.8, 7.4),
            ],
        ),
    ),
    (
        "Bath Scents And Decor",
        (
            BATH,
            &[("bottle", "glass-tinted")],
            &[
                ("diffuser", -3.6, 0., 0., 3., 10.),
                ("candle", 0.4, 0., 0., 3.2, 3.2),
                ("perfume", 4., 0., 0., 2.8, 4.4),
                ("bowl", 0.4, 4., 0., 4.4, 1.6),
            ],
        ),
    ),
    (
        "Bath Soap Dispenser",
        (
            BATH,
            &[("dish", "ceramic-white")],
            &[("pump", 0., 0., 0., 3.2, 7.6)],
        ),
    ),
    (
        "Bath Towels",
        (
            BATH,
            &[("fabric", "fabric-white"), ("accent", "fabric-white")],
            &[("towels", 0., 0., 0., 16., 9.)],
        ),
    ),
    (
        "Small Towels For Countertop",
        (
            BATH,
            &[("fabric", "fabric-linen"), ("accent", "fabric-beige")],
            &[
                ("basket", 0., 0., 0., 9., 4.),
                ("rolled", 0., -2., 1.2, 6., 2.6),
                ("rolled", 0., 1.2, 1.2, 6., 2.6),
                ("rolled", 0., -0.4, 3.5, 6., 2.6),
            ],
        ),
    ),
    (
        "Towels For Countertop",
        (
            BATH,
            &[("fabric", "fabric-gray"), ("accent", "fabric-white")],
            &[
                ("towels", 0., 0., 0., 12., 4.2),
                ("rolled", -2.8, 0., 4.2, 5., 3.2),
                ("rolled", 2.8, 0., 4.2, 5., 3.2),
            ],
        ),
    ),
    (
        "Books-1-Kitchen",
        (KITCHEN, WARM, &[("bookrow", 0., 0., 0., 9., 10.)]),
    ),
    (
        "Books-2-Kitchen",
        (
            KITCHEN,
            COOL,
            &[
                ("books", 0., 0., 0., 11., 4.2),
                ("bowl", 0., 0., 4.2, 6., 2.4),
            ],
        ),
    ),
    (
        "Books-3-Kitchen",
        (
            KITCHEN,
            BRIGHT,
            &[
                ("bookrow", -2., 0., 0., 7.5, 9.4),
                ("books", 7.5, 3., 0., 9., 2.8),
            ],
        ),
    ),
    (
        "Books-4-Kitchen",
        (
            KITCHEN,
            PLAINC,
            &[
                ("bookrow", 0., 0., 0., 13.5, 10.6),
                ("leanbook", 9.6, 0.5, 0., 4., 9.),
            ],
        ),
    ),
    (
        "Rabs Books 2",
        (KITCHEN, WARM, &[("books", 0., 0., 0., 10., 2.8)]),
    ),
    (
        "Rabs Books 3",
        (KITCHEN, COOL, &[("bookrow", 0., 0., 0., 4.5, 9.)]),
    ),
    (
        "Rabs Books 4",
        (KITCHEN, BRIGHT, &[("books", 0., 0., 0., 9.5, 5.6)]),
    ),
    (
        "Rabs Books 5",
        (
            KITCHEN,
            PLAINC,
            &[
                ("bookrow", 0., 0., 0., 7.5, 8.6),
                ("candle", 6., 2.6, 0., 2.6, 5.),
            ],
        ),
    ),
    (
        "Rabs Books 7",
        (
            KITCHEN,
            WARM,
            &[
                ("bookrow", 0., 0., 0., 10.5, 9.8),
                ("books", 0., -5.2, 0., 9., 4.2),
            ],
        ),
    ),
    ("Bowl", (KITCHEN, &[], &[("bowl", 0., 0., 0., 11., 4.6)])),
    (
        "Chopping Block-1",
        (KITCHEN, &[], &[("slab", 0., 0., 0., 16., 11.)]),
    ),
    (
        "Chopping Block-2",
        (
            KITCHEN,
            &[("board", "wood-walnut")],
            &[("slab", 0., 0., 0., 18., 12.), ("loaf", 2., 0., 1., 9., 4.)],
        ),
    ),
    (
        "Chopping Block-2",
        (
            KITCHEN,
            &[("board", "wood-walnut")],
            &[("board", 0., 0., 0., 12., 18.)],
        ),
    ),
    (
        "Chopping Block-3",
        (
            KITCHEN,
            &[("board", "wood-cherry")],
            &[("boardround", 0., 0., 0., 14., 14.)],
        ),
    ),
    (
        "Chopping Block-4",
        (
            KITCHEN,
            &[("board", "wood-oak")],
            &[("boardpaddle", 0., 0., 0., 9., 18.)],
        ),
    ),
    (
        "Chopping Block-5",
        (
            KITCHEN,
            &[("board", "wood-ash")],
            &[
                ("board", -3., 0., 0., 11., 15.),
                ("boardpaddle", 4., 1.2, 0., 7., 13.),
            ],
        ),
    ),
    (
        "Chopping Block-5",
        (
            KITCHEN,
            &[("board", "wood-ash")],
            &[
                ("board", 0., 0., 0., 15., 11.),
                ("boardround", 1., 1.4, 0., 9., 9.),
            ],
        ),
    ),
    (
        "Chopping Block-6",
        (
            KITCHEN,
            &[("board", "wood-teak")],
            &[
                ("slab", 0., 0., 0., 20., 14.),
                ("lemon", -5., 1., 1., 2.6, 2.4),
                ("lemon", -2., -2., 1., 2.6, 2.4),
                ("apple", 3., 0.6, 1., 3.2, 3.),
            ],
        ),
    ),
    (
        "Chopping Block-7",
        (
            KITCHEN,
            &[("board", "wood-pine")],
            &[("boardpaddle", 0., 0., 0., 7., 15.)],
        ),
    ),
    (
        "Chopping Block-7",
        (
            KITCHEN,
            &[("board", "wood-pine")],
            &[
                ("boardpaddle", -4., 0., 0., 7., 15.),
                ("boardpaddle", 4., 0.4, 0., 6., 12.),
            ],
        ),
    ),
    (
        "Chopping Block-8",
        (
            KITCHEN,
            &[("board", "wood-mahogany")],
            &[
                ("boardround", -2., 0., 0., 15., 15.),
                ("board", 4., 1.4, 0., 8., 11.),
                ("boardpaddle", -4., 2.8, 0., 6., 11.),
            ],
        ),
    ),
    (
        "Cocktail Shaker",
        (KITCHEN, &[], &[("cocktail", 0., 0., 0., 3.4, 8.6)]),
    ),
    (
        "Cocktail Shaker",
        (
            KITCHEN,
            &[("steel", "metal-copper")],
            &[
                ("cocktail", 0., 0., 0., 3.8, 10.),
                ("martini", 5.4, 1., 0., 4.4, 6.6),
            ],
        ),
    ),
    (
        "Coffee Cups and Press",
        (
            KITCHEN,
            &[],
            &[
                ("press", -5., 0., 0., 4., 9.),
                ("mug", 1., 0., 0., 3.2, 3.6),
                ("mug", 6.4, 1., 0., 3.2, 3.6),
            ],
        ),
    ),
    (
        "Cooking Ingredients",
        (
            KITCHEN,
            &[("bottle", "fx-bottle")],
            &[
                ("oil", -6., 0., 0., 2.8, 10.),
                ("jar", -2., 0., 0., 3.6, 5.6),
                ("lemon", 1.6, 1.4, 0., 2.6, 2.4),
                ("lemon", 4.2, 1., 0., 2.6, 2.4),
                ("bowl", 8., 0., 0., 5., 2.4),
            ],
        ),
    ),
    (
        "Cooking Jars",
        (
            KITCHEN,
            &[("fill", "paint-terracotta")],
            &[
                ("jar", -5., 0., 0., 4.6, 9.),
                ("jar", 0., 0., 0., 4.2, 7.),
                ("jar", 4.6, 0., 0., 3.8, 5.2),
            ],
        ),
    ),
    (
        "Cooking Utensils and Grinders",
        (
            KITCHEN,
            &[],
            &[
                ("crock", -3.6, 0., 0., 5., 12.),
                ("grinder", 2., 0., 0., 2.4, 8.),
                ("grinder", 5.2, 0.6, 0., 2.4, 6.6),
            ],
        ),
    ),
    (
        "Cutting Boards",
        (
            KITCHEN,
            &[],
            &[
                ("board", -4., 0., 0., 12., 17.),
                ("board", 3., 1.3, 0., 9., 13.),
            ],
        ),
    ),
    (
        "Cutting Boards",
        (
            KITCHEN,
            &[("board", "wood-walnut")],
            &[
                ("boardround", 0., 0., 0., 15., 15.),
                ("boardpaddle", 5., 1.3, 0., 7., 14.),
                ("slab", -2., 6.6, 0., 11., 6.),
            ],
        ),
    ),
    (
        "Dishes-1-Countertop",
        (KITCHEN, &[], &[("plates", 0., 0., 0., 10.5, 2.7)]),
    ),
    (
        "Dishes-2-Countertop",
        (
            KITCHEN,
            &[],
            &[
                ("plates", -5.6, 0., 0., 10.5, 1.8),
                ("bowls", 5., 0., 0., 6.4, 5.),
            ],
        ),
    ),
    (
        "Dishes-2-Countertop",
        (
            KITCHEN,
            &[("dish", "porcelain-biscuit")],
            &[
                ("plates", 0., 0., 0., 11., 2.25),
                ("plates", 0., 0., 2.4, 8., 1.8),
                ("mug", 9.4, 0., 0., 3.4, 3.8),
            ],
        ),
    ),
    (
        "Flour and Sugar-Kitchen",
        (
            KITCHEN,
            &[],
            &[
                ("canister", -3.4, 0., 0., 6., 9.),
                ("canister", 3.6, 0., 0., 5., 7.),
            ],
        ),
    ),
    (
        "Glassware-1",
        (
            KITCHEN,
            &[],
            &[
                ("tumbler", -4.4, -1.5, 0., 3., 5.),
                ("tumbler", 0., -1.5, 0., 3., 5.),
                ("tumbler", 4.4, -1.5, 0., 3., 5.),
                ("tumbler", -2.2, 2.4, 0., 3.2, 3.6),
                ("tumbler", 2.2, 2.4, 0., 3.2, 3.6),
            ],
        ),
    ),
    (
        "Grey Goose and VX",
        (
            KITCHEN,
            &[
                ("bottle", "glass-frosted"),
                ("label", "paint-sky"),
                ("foil", "metal-brushed"),
            ],
            &[
                ("liquor", -2.4, 0., 0., 3.4, 12.6),
                ("square", 2.6, 0., 0., 4., 10.),
            ],
        ),
    ),
    (
        "Grey Stacked Bowls",
        (
            KITCHEN,
            &[("dish", "paint-gray")],
            &[("bowls", 0., 0., 0., 7., 5.4)],
        ),
    ),
    (
        "Grey Stacked Bowls 2",
        (
            KITCHEN,
            &[("dish", "paint-slate")],
            &[
                ("bowls", -3.6, 0., 0., 6.4, 5.),
                ("bowls", 3.6, 0.6, 0., 5., 4.),
            ],
        ),
    ),
    (
        "Heindricks Bottle",
        (
            KITCHEN,
            &[
                ("bottle", "paint-black"),
                ("label", "paint-cream"),
                ("foil", "paint-black"),
            ],
            &[("bottlecap", 0., 0., 0., 3.8, 8.6)],
        ),
    ),
    (
        "Jar of Cooking Utensils",
        (
            KITCHEN,
            &[("dish", "ceramic-black")],
            &[("crock", 0., 0., 0., 5.4, 13.)],
        ),
    ),
    (
        "Knife Block",
        (
            KITCHEN,
            &[("board", "wood-walnut")],
            &[("knives", 0., 0., 0., 5., 10.)],
        ),
    ),
    (
        "Liquor Bottles",
        (
            KITCHEN,
            &[("bottle", "glass-tinted")],
            &[
                ("liquor", -4.4, 0., 0., 3.2, 11.6),
                ("square", 0., 0., 0., 3.6, 9.6),
                ("round", 4.6, 0., 0., 4.4, 9.),
            ],
        ),
    ),
    (
        "Liquor Bottles 3",
        (
            KITCHEN,
            &[("bottle", "light-amber"), ("label", "paint-black")],
            &[
                ("square", -5., 0., 0., 3.8, 9.),
                ("round", 0., 0., 0., 4.6, 9.6),
                ("wine", 4.8, 0., 0., 3., 11.4),
                ("tumbler", 0., 4.4, 0., 3.2, 3.6),
            ],
        ),
    ),
    (
        "Rabs Liquor Bottles 2",
        (
            KITCHEN,
            &[("bottle", "glass-clear"), ("label", "paint-navy")],
            &[
                ("liquor", -2.2, 0., 0., 3.4, 12.),
                ("round", 2.6, 0.4, 0., 4.8, 8.6),
            ],
        ),
    ),
    (
        "Margarita Glass",
        (KITCHEN, &[], &[("margarita", 0., 0., 0., 5., 6.8)]),
    ),
    (
        "Martini Kit",
        (
            KITCHEN,
            GLASSY,
            &[
                ("tray", 0., 0., 0., 16., 10.),
                ("cocktail", -5., -1., 0.4, 3.4, 8.6),
                ("martini", 0., 0., 0.4, 4.4, 6.6),
                ("martini", 5., 0.6, 0.4, 4.4, 6.6),
                ("bowl", -4., 3., 0.4, 2.6, 1.2),
            ],
        ),
    ),
    (
        "Oil Spices And Blocks",
        (
            KITCHEN,
            &[],
            &[
                ("board", -3., -3., 0., 12., 14.),
                ("oil", -6., 0.6, 0., 2.8, 10.),
                ("bottlecap", -1.6, 1., 0., 1.9, 4.4),
                ("bottlecap", 1., 1., 0., 1.9, 4.4),
                ("grinder", 4.4, 0.8, 0., 2.4, 7.),
            ],
        ),
    ),
    (
        "Perfumes-Countertop",
        (
            BATH,
            &[("bottle", "glass-frosted")],
            &[
                ("perfume", -4., 0., 0., 3., 4.6),
                ("stopper", 0., 0.4, 0., 3., 5.4),
                ("perfume", 3.6, 0., 0., 2.4, 5.6),
            ],
        ),
    ),
    (
        "Rabs Norman Coppenhagen Pepper Grinder",
        (
            KITCHEN,
            &[("board", "wood-walnut")],
            &[("grinder", 0., 0., 0., 3.1, 6.6)],
        ),
    ),
    (
        "Rabs Norman Coppenhagen Salt-Pepper Grinder",
        (
            KITCHEN,
            &[("board", "wood-ash")],
            &[
                ("grinder", -2., 0., 0., 3.1, 6.6),
                ("grinder", 2., 0., 0., 3.4, 4.8),
            ],
        ),
    ),
    (
        "Rabs Norman Coppenhagen SaltGrinder",
        (
            KITCHEN,
            &[("board", "paint-white")],
            &[("grinder", 0., 0., 0., 3.4, 4.8)],
        ),
    ),
    (
        "Rabs Oil Container-Canola (Furniture)",
        (
            KITCHEN,
            &[
                ("bottle", "light-amber"),
                ("label", "paint-yellow"),
                ("foil", "paint-yellow"),
            ],
            &[("bottlecap", 0., 0., 0., 4.2, 10.4)],
        ),
    ),
    (
        "Rabs Oil Container-Olive (Furniture)",
        (
            KITCHEN,
            &[
                ("bottle", "fx-bottle"),
                ("label", "paint-olive"),
                ("foil", "metal-black"),
            ],
            &[("oil", 0., 0., 0., 3.2, 11.)],
        ),
    ),
    (
        "Rabs Salt Sampler",
        (
            KITCHEN,
            &[("fill", "paint-blush")],
            &[
                ("tray", 0., 0., 0., 12., 5.),
                ("jar", -4., 0., 0.4, 2.4, 3.),
                ("jar", -1.35, 0., 0.4, 2.4, 3.),
                ("jar", 1.35, 0., 0.4, 2.4, 3.),
                ("jar", 4., 0., 0.4, 2.4, 3.),
            ],
        ),
    ),
    (
        "Rabs Wicker Basket",
        (KITCHEN, &[], &[("basket", 0., 0., 0., 13., 7.)]),
    ),
    (
        "Sand Bowl",
        (
            KITCHEN,
            &[("dish", "stone-sandstone")],
            &[("bowl", 0., 0., 0., 14., 4.)],
        ),
    ),
    (
        "Sand Decorative Plates",
        (
            KITCHEN,
            &[("dish", "stone-sandstone")],
            &[
                ("plates", -6., 0., 0., 12., 0.9),
                ("plates", 5., 1., 0., 8.6, 1.35),
            ],
        ),
    ),
    (
        "Sand Kitchen Utensils",
        (
            KITCHEN,
            &[("dish", "stone-sandstone"), ("steel", "wood-ash")],
            &[("crock", 0., 0., 0., 4.8, 12.)],
        ),
    ),
    (
        "Sand Salt and Pepper Shaker",
        (
            KITCHEN,
            &[("dish", "stone-sandstone")],
            &[
                ("shaker", -1.6, 0., 0., 2.4, 3.6),
                ("shaker", 1.6, 0., 0., 2.4, 3.6),
            ],
        ),
    ),
    (
        "Sand Sauce Pan",
        (
            KITCHEN,
            &[("steel", "stone-sandstone")],
            &[("pan", 0., 0., 0., 7.6, 4.2)],
        ),
    ),
    (
        "Spices-1-Kitchen",
        (
            KITCHEN,
            &[("bottle", "paint-terracotta")],
            &[
                ("bottlecap", -4., 0., 0., 1.9, 4.2),
                ("bottlecap", -1.35, 0., 0., 1.9, 4.2),
                ("bottlecap", 1.35, 0., 0., 1.9, 4.2),
                ("bottlecap", 4., 0., 0., 1.9, 4.2),
            ],
        ),
    ),
    (
        "Spices-2-Kitchen",
        (
            KITCHEN,
            &[("bottle", "paint-olive")],
            &[
                ("box", 0., -1.4, 0., 9., 2.),
                ("bottlecap", -3., -1.4, 2., 1.9, 4.2),
                ("bottlecap", 0., -1.4, 2., 1.9, 4.2),
                ("bottlecap", 3., -1.4, 2., 1.9, 4.2),
                ("bottlecap", -2., 3., 0., 1.9, 4.2),
                ("bottlecap", 1.4, 3., 0., 1.9, 4.2),
            ],
        ),
    ),
    (
        "Stacked Plates and Bowls",
        (
            KITCHEN,
            &[],
            &[
                ("plates", 0., 0., 0., 10.5, 1.8),
                ("bowls", 0., 0., 2., 6.4, 5.),
            ],
        ),
    ),
    (
        "Vase of Oranges",
        (
            KITCHEN,
            &[],
            &[
                ("tumbler", 0., 0., 0., 8., 11.),
                ("orange", -1.8, 0., 0.7, 3., 2.8),
                ("orange", 1.5, 1., 0.7, 3., 2.8),
                ("orange", 0.2, -1.7, 2.4, 3., 2.8),
                ("orange", -1.4, 1.2, 3.7, 3., 2.8),
                ("orange", 1.7, 0.1, 4.6, 3., 2.8),
                ("orange", -0.6, -0.6, 6.5, 3., 2.8),
            ],
        ),
    ),
    (
        "Wicker Baskets-1",
        (
            KITCHEN,
            &[],
            &[
                ("basket", -5., 0., 0., 9., 5.),
                ("basket", 5., 0.5, 0., 7., 4.),
            ],
        ),
    ),
    (
        "Wicker Baskets-2",
        (
            KITCHEN,
            &[("wicker", "wood-walnut")],
            &[
                ("basket", 0., 0., 0., 12., 9.),
                ("towels", 0., 0., 6.6, 7., 2.8),
            ],
        ),
    ),
    (
        "Crate With Items",
        (
            DECOR,
            &[("bottle", "fx-bottle")],
            &[
                ("wine", -4., 0., 0.8, 2.9, 11.4),
                ("jar", 0., 0., 0.8, 3.6, 6.),
                ("round", 4.2, 0., 0.8, 3.8, 8.),
            ],
        ),
    ),
    (
        "Glassware 1",
        (
            DECOR,
            &[],
            &[
                ("wineglass", -4., 0., 0., 3.2, 8.4),
                ("wineglass", 0., 0.4, 0., 3.2, 8.4),
                ("wineglass", 4., 0., 0., 3.2, 8.4),
            ],
        ),
    ),
    (
        "Glassware 2",
        (
            DECOR,
            &[],
            &[
                ("flute", -4.6, 0., 0., 2.4, 9.),
                ("flute", -1.6, 0.4, 0., 2.4, 9.),
                ("martini", 2.4, 0., 0., 4.4, 6.6),
                ("drink", 6.8, 0.4, 0., 3.2, 4.),
            ],
        ),
    ),
    (
        "Laundry Items 1",
        (
            STORAGE,
            &[
                ("fabric", "fabric-white"),
                ("bottle", "paint-blue"),
                ("foil", "paint-white"),
            ],
            &[
                ("basket", -7., 0., 0., 12., 9.),
                ("towels", -7., 0., 6., 8., 4.2),
                ("bottlecap", 3., 0., 0., 5., 10.),
                ("bottlecap", 8.6, 0.6, 0., 3.6, 8.),
            ],
        ),
    ),
    (
        "3 BOOKS STACKED",
        (DECOR, COOL, &[("books", 0., 0., 0., 10., 4.2)]),
    ),
    ("Book 1", (DECOR, WARM, &[("books", 0., 0., 0., 9., 1.2)])),
    ("Book 2", (DECOR, COOL, &[("books", 0., 0., 0., 11., 1.6)])),
    (
        "Book 3",
        (DECOR, BRIGHT, &[("books", 0., 0., 0., 7.5, 0.9)]),
    ),
    (
        "Book 4",
        (DECOR, PLAINC, &[("leanbook", 0., 0., 0., 6., 9.)]),
    ),
    (
        "Book 5",
        (DECOR, BRIGHT, &[("leanbook", 0., 0., 0., 8.5, 11.)]),
    ),
    (
        "Book 6",
        (DECOR, WARM, &[("leanbook", 0., 0., 0., 10., 7.6)]),
    ),
    (
        "Red Wine Glass",
        (KITCHEN, &[], &[("wineglass", 0., 0., 0., 3.8, 9.)]),
    ),
];
/// Shape, bottle, label, foil, height, diameter and label style.
type Wine = (
    usize,
    &'static str,
    &'static str,
    &'static str,
    f64,
    f64,
    usize,
);
const WINES: &[(&str, Wine)] = &[
    (
        "Rabs High Poly White Wine Bottle",
        (
            1,
            "glass-frosted",
            "paint-ivory",
            "metal-gold",
            12.2,
            3.1,
            0,
        ),
    ),
    (
        "Red Wine Bottle",
        (
            0,
            "fx-bottle",
            "paint-ivory",
            "paint-burgundy",
            11.8,
            2.9,
            0,
        ),
    ),
    (
        "Rabs-White Wine Bottle",
        (
            2,
            "glass-tinted",
            "paint-white",
            "metal-brushed",
            13.,
            2.8,
            1,
        ),
    ),
    (
        "Wine Bottle Columbia Valley Syrah",
        (
            1,
            "fx-bottle",
            "paint-burgundy",
            "paint-black",
            11.7,
            3.2,
            1,
        ),
    ),
    (
        "Wine Bottle Cotillion Pinot Noir",
        (1, "fx-bottle", "paint-cream", "paint-plum", 11.6, 3.3, 2),
    ),
    (
        "Wine Bottle Grand Reserve Pinot Noir",
        (1, "fx-bottle", "paint-ivory", "metal-gold", 11.9, 3.4, 3),
    ),
    (
        "Wine Bottle La Ferme Julien",
        (0, "fx-bottle", "paint-mustard", "paint-red", 11.8, 2.95, 1),
    ),
    (
        "Wine Bottle Maison Barboulot",
        (0, "fx-bottle", "paint-ivory", "paint-navy", 12., 2.9, 2),
    ),
    (
        "Wine Bottle Moon Black Pinot Noir",
        (
            1,
            "fx-bottle",
            "paint-black",
            "metal-brushed",
            11.6,
            3.25,
            4,
        ),
    ),
    (
        "Wine Bottle TJ Grenache",
        (1, "fx-bottle", "paint-coral", "paint-red", 11.5, 3.2, 0),
    ),
    (
        "Wine Bottle TJ Platinum Reserve Pinot Noir",
        (
            1,
            "fx-bottle",
            "paint-silver",
            "metal-nickel-polished",
            11.8,
            3.35,
            3,
        ),
    ),
    (
        "Wine Bottle TJ Platinum Reserve Syrah",
        (
            0,
            "fx-bottle",
            "paint-silver",
            "metal-gunmetal",
            12.1,
            3.,
            3,
        ),
    ),
];

fn counter_items(c: &mut Catalog, row: Row, n: usize) -> bool {
    if let Some((cat, fin, list)) = pick(SETS, row.name, n) {
        let mut it = x_item(row, cat)
            .words("X18,countertop,shelf,accessory,tabletop,decor")
            .cost(12. + 14. * list.len() as f64);
        it = it.raised(if *cat == BATH {
            34.
        } else if *cat == STORAGE {
            0.
        } else {
            36.
        });
        put(c, it, fin, "Counter or shelf arrangement", |m| {
            things(m, list);
            if row.name == "Crate With Items" {
                m.block("board", [-7., 7.], [-3.6, 3.6], [0., 0.7]);
                for z in [0.8, 3.2] {
                    for y in [[-4.1, -3.6], [3.6, 4.1]] {
                        m.block("board", [-7., 7.], y, [z, z + 1.9]);
                    }
                    for x in [[-7.5, -7.], [7., 7.5]] {
                        m.block("board", x, [-4.1, 4.1], [z, z + 1.9]);
                    }
                }
            }
        });
        return true;
    }
    if let Some((shape, glass, label, foil, h, w, style)) = pick(WINES, row.name, n).copied() {
        let it = x_item(row, KITCHEN)
            .words("X18,wine,bottle,drink,countertop")
            .cost(20.)
            .raised(36.);
        put(
            c,
            it,
            &[
                ("bottle", glass),
                ("label", label),
                ("foil", foil),
                ("accent", foil),
            ],
            "Unbranded wine bottle; the label is a plain graphic",
            |m| {
                let r = w * 0.5;
                let q: &[P2] = match shape {
                    0 => &[
                        [0.8, 0.02],
                        [0.95, 0.],
                        [1., 0.015],
                        [1., 0.6],
                        [0.92, 0.66],
                        [0.6, 0.715],
                        [0.4, 0.75],
                        [0.37, 0.93],
                        [0.44, 0.935],
                        [0.44, 0.96],
                        [0.36, 0.965],
                    ],
                    1 => &[
                        [0.8, 0.02],
                        [0.95, 0.],
                        [1., 0.015],
                        [1., 0.46],
                        [0.9, 0.56],
                        [0.62, 0.68],
                        [0.42, 0.77],
                        [0.37, 0.93],
                        [0.44, 0.935],
                        [0.44, 0.96],
                        [0.36, 0.965],
                    ],
                    _ => &[
                        [0.8, 0.02],
                        [0.95, 0.],
                        [1., 0.015],
                        [0.98, 0.42],
                        [0.8, 0.56],
                        [0.52, 0.72],
                        [0.38, 0.84],
                        [0.35, 0.94],
                        [0.42, 0.945],
                        [0.42, 0.965],
                        [0.34, 0.97],
                    ],
                };
                let up = |q: &[P2]| -> Vec<P2> { q.iter().map(|p| [p[0] * r, p[1] * h]).collect() };
                m.lathe("bottle", [0., 0.], &up(q), 20);
                m.lathe(
                    "foil",
                    [0., 0.],
                    &up(&[
                        [0.4, 0.8 + 0.04 * (shape == 2) as usize as f64],
                        [0.43, 0.85],
                        [0.41, 0.93],
                        [0.47, 0.935],
                        [0.47, 0.97],
                        [0.4, 0.985],
                    ]),
                    14,
                );
                let band = |m: &mut Mesh, slot: &'static str, z0: f64, z1: f64, g: f64| {
                    m.lathe(
                        slot,
                        [0., 0.],
                        &[
                            [r + g - 0.02, z0 * h],
                            [r + g, z0 * h + 0.02],
                            [r + g, z1 * h - 0.02],
                            [r + g - 0.02, z1 * h],
                        ],
                        20,
                    );
                };
                match style {
                    0 => band(m, "label", 0.12, 0.42, 0.03),
                    1 => {
                        band(m, "label", 0.1, 0.4, 0.03);
                        band(m, "accent", 0.32, 0.35, 0.05);
                    }
                    2 => {
                        band(m, "label", 0.08, 0.28, 0.03);
                        band(m, "label", 0.32, 0.4, 0.03);
                    }
                    3 => {
                        band(m, "label", 0.12, 0.4, 0.03);
                        band(m, "accent", 0.12, 0.14, 0.05);
                        band(m, "accent", 0.38, 0.4, 0.05);
                        m.tube(
                            "accent",
                            &[at(0., r, 0.27 * h), at(0., r + 0.08, 0.27 * h)],
                            0.45,
                            8,
                        );
                    }
                    _ => {
                        band(m, "label", 0.1, 0.42, 0.03);
                        m.tube(
                            "accent",
                            &[at(0., r, 0.28 * h), at(0., r + 0.08, 0.28 * h)],
                            0.6,
                            12,
                        );
                        m.tube(
                            "label",
                            &[at(0.25, r, 0.3 * h), at(0.25, r + 0.12, 0.3 * h)],
                            0.45,
                            12,
                        );
                    }
                }
            },
        );
        return true;
    }
    let kitchen = |cost: f64| {
        x_item(row, KITCHEN)
            .words("X18,kitchen,countertop,appliance,accessory")
            .cost(cost)
            .raised(36.)
    };
    let mixer = |m: &mut Mesh, old: bool| {
        pad(m, "body", [-4.2, 4.2], [0., 13.], [0., 1.6], 2.);
        if old {
            m.lathe(
                "body",
                [0., 3.],
                &[[2.8, 1.5], [2., 3.], [1.5, 7.], [2.4, 9.4]],
                12,
            );
            m.pipe(
                "body",
                &[
                    at(0., 0.2, 10.6),
                    at(0., 2., 11.),
                    at(0., 8., 11.),
                    at(0., 11.6, 10.4),
                ],
                |i| [1.2, 2.5, 2.3, 1.3][i],
                12,
                false,
            );
            for s in [-0.7, 0.7] {
                bar6(m, "steel", at(s, 9., 9.6), at(s, 9., 3.6), 0.14);
                m.lathe(
                    "steel",
                    [s, 9.],
                    &[[0.2, 3.2], [0.7, 4.], [0.6, 5.6], [0.15, 6.4]],
                    6,
                );
            }
            vessel(
                m,
                "dish",
                [0., 9.],
                1.6,
                &[[2., 0.], [3.4, 1.6], [4.3, 5.2]],
                0.25,
            );
        } else {
            pad(m, "body", [-2.1, 2.1], [0.4, 4.4], [1.4, 10.4], 1.6);
            m.pipe(
                "body",
                &[
                    at(0., 0., 12.2),
                    at(0., 2., 12.3),
                    at(0., 9.4, 12.3),
                    at(0., 13., 12.),
                ],
                |i| [1.6, 2.7, 2.6, 1.7][i],
                14,
                false,
            );
            m.tube("steel", &[at(0., 12.8, 12.), at(0., 13.6, 12.)], 1., 12);
            bar6(m, "steel", at(0., 9.4, 10.), at(0., 9.4, 4.4), 0.3);
            m.lathe(
                "steel",
                [0., 9.4],
                &[[0.3, 3.6], [1.7, 4.6], [1.5, 6.4], [0.3, 7.6]],
                8,
            );
            vessel(
                m,
                "steel",
                [0., 9.4],
                1.6,
                &[[2.4, 0.], [2.6, 0.5], [4., 2.4], [4.4, 6.2]],
                0.2,
            );
            handle(m, "steel", at(0., 9.4, 1.8), 4., 5.4, 1.4);
            m.ball("knob", at(2.8, 3.4, 11.6), 0.5);
        }
    };
    match row.name {
        "Breville Barista Express" => put(
            c,
            kitchen(700.),
            &[("body", "metal-stainless")],
            "Espresso machine with grinder hopper, portafilter, gauge and steam wand",
            |m| {
                m.block("body", [-6.3, 6.3], [0., 12.], [0., 2.4]);
                m.block("body", [-6.3, 6.3], [0., 5.4], [2.3, 15.4]);
                pad(m, "body", [-6.3, 6.3], [0., 11.6], [10.6, 15.6], 0.6);
                m.block("black", [-5.6, 5.6], [6., 11.8], [2.3, 2.7]);
                m.lathe(
                    "jar",
                    [-3.3, 4.8],
                    &[[2.1, 15.5], [2.7, 17.], [2.7, 19.]],
                    14,
                );
                m.lathe(
                    "black",
                    [-3.3, 4.8],
                    &[[2.8, 18.9], [2.8, 19.4], [1., 19.6]],
                    14,
                );
                for (x, r) in [(1.4, 1.5), (-3.3, 1.2)] {
                    m.lathe(
                        "steel",
                        [x, 8.4],
                        &[[r, 9.], [r + 0.2, 9.2], [r + 0.2, 10.7]],
                        12,
                    );
                }
                m.pipe(
                    "black",
                    &[at(1.4, 9.6, 9.4), at(1.4, 15., 9.2)],
                    |i| [0.4, 0.55][i],
                    8,
                    false,
                );
                for x in [1., 1.8] {
                    bar6(m, "steel", at(x, 8.4, 9.1), at(x, 8.4, 8.2), 0.18);
                }
                m.tube("dish", &[at(0.2, 11.5, 13.4), at(0.2, 11.9, 13.4)], 1.1, 14);
                for x in [-4.6, -2.8, 3.2, 4.6] {
                    m.tube("steel", &[at(x, 11.5, 13.4), at(x, 12., 13.4)], 0.45, 10);
                }
                m.tube(
                    "steel",
                    &curve(
                        &[at(5.4, 9., 10.8), at(5.6, 11., 9.), at(5.8, 11.4, 4.2)],
                        1.,
                    ),
                    0.2,
                    6,
                );
                m.tube("black", &[at(6.2, 7., 12.8), at(7.2, 7., 12.8)], 0.9, 10);
            },
        ),
        "Mixer 1" => put(
            c,
            kitchen(60.),
            &[("body", "paint-red")],
            "Hand mixer resting on its heel with two beaters",
            |m| {
                m.pipe(
                    "body",
                    &[
                        at(-4., 0., 3.4),
                        at(-2.6, 0., 3.4),
                        at(2.6, 0., 3.6),
                        at(4.4, 0., 3.2),
                    ],
                    |i| [1.4, 1.9, 1.8, 1.2][i],
                    12,
                    false,
                );
                m.tube(
                    "body",
                    &curve(
                        &[
                            at(-3., 0., 4.6),
                            at(-3.2, 0., 7.),
                            at(3., 0., 7.),
                            at(3., 0., 4.8),
                        ],
                        1.2,
                    ),
                    0.6,
                    8,
                );
                m.block("body", [-5., -3.6], [-1.6, 1.6], [0., 3.6]);
                for y in [-0.8, 0.8] {
                    bar6(m, "steel", at(2.6, y, 2.2), at(2.6, y, -3.4), 0.13);
                    for t in [0., FRAC_PI_2] {
                        let e = |z: f64, r: f64| {
                            at(2.6 + r * (t as f64).cos(), y + r * (t as f64).sin(), z)
                        };
                        m.hoop(
                            "steel",
                            &[
                                e(-0.6, 0.05),
                                e(-1.6, 0.7),
                                e(-3., 0.7),
                                e(-3.8, 0.05),
                                e(-3., -0.7),
                                e(-1.6, -0.7),
                            ],
                            0.07,
                            4,
                        );
                    }
                }
            },
        ),
        "Stand Mixer" => put(
            c,
            kitchen(420.),
            &[("body", "paint-red")],
            "Tilt head stand mixer with a steel bowl",
            |m| mixer(m, false),
        ),
        "Vintage Stand Mixer" => put(
            c,
            kitchen(180.),
            &[("body", "paint-mint")],
            "Rounded two beater mixer with a glazed bowl",
            |m| mixer(m, true),
        ),
        "Food Processor" => put(
            c,
            kitchen(190.),
            &[("body", "metal-stainless")],
            "Food processor with a clear bowl, blade and feed tube",
            |m| {
                pad(m, "body", [-4., 4.], [-4., 4.6], [0., 6.], 1.6);
                m.block("black", [-2.4, 2.4], [4.5, 4.75], [1.6, 3.4]);
                vessel(
                    m,
                    "jar",
                    [0., 0.],
                    6.,
                    &[[3.4, 0.], [3.8, 0.5], [4., 6.4]],
                    0.16,
                );
                m.lathe("black", [0., 0.], &[[0.8, 6.1], [0.6, 10.]], 10);
                for s in [-1., 1.] {
                    m.face(
                        "steel",
                        &[[s * 0.5, 6.8], [s * 3.2, 7.4], [s * 0.5, 7.8]],
                        -0.1,
                        0.1,
                    );
                }
                m.lathe("jar", [0., 0.], &[[4.1, 12.4], [4.1, 12.8], [3.6, 13.]], 14);
                vessel(m, "jar", [1.6, 0.], 12.9, &[[1.3, 0.], [1.3, 3.6]], 0.14);
                handle(m, "black", at(0., 0., 6.), 3.9, 6.4, 1.5);
            },
        ),
        "Cookbook On Stand" => put(
            c,
            kitchen(55.),
            &[("cover", "paint-terracotta")],
            "Open cookbook on a folding wood stand",
            |m| {
                m.tilt(at(0., 2., 0.8), -0.32, |m| {
                    m.block("board", [-7., 7.], [0., 0.6], [0., 9.]);
                    m.block("board", [-7., 7.], [0.5, 2.6], [-0.4, 0.2]);
                    m.block("cover", [-8.4, 8.4], [0.6, 0.8], [0.2, 10.4]);
                    for s in [-1., 1.] {
                        let q = [
                            [0., 0.8],
                            [s * 8., 0.8],
                            [s * 8., 1.1],
                            [s * 4., 1.9],
                            [s * 0.4, 1.6],
                        ];
                        m.prism("pages", &q, 0.4, 10.2);
                        for i in 0..5 {
                            let z = 8.6 - i as f64 * 1.5;
                            let x = [s * 2.6, s * 6.4];
                            m.block("black", ord(x), [1.35, 2.], [z, z + 0.12]);
                        }
                    }
                });
                m.tilt(at(0., -2.4, 0.), 0.25, |m| {
                    m.block("board", [-0.9, 0.9], [0., 0.6], [0., 7.])
                });
            },
        ),
        "K-6246 Riverby® Hardwood Cutting Board" => put(
            c,
            kitchen(95.),
            &[("board", "wood-maple")],
            "Sink cutting board with a juice groove, grip slots and rubber feet",
            |m| {
                let q =
                    |i: f64, z: f64| lift(&rounded(-8.5 + i, 8.5 - i, -7. + i, 7. - i, 1.2, 2), z);
                m.loft(
                    "board",
                    &[
                        q(0.1, 0.4),
                        q(0., 0.6),
                        q(0., 1.4),
                        q(0.9, 1.4),
                        q(1.1, 1.2),
                        q(1.4, 1.2),
                        q(1.6, 1.4),
                    ],
                    false,
                );
                for x in [-7., 7.] {
                    for y in [-5.6, 5.6] {
                        m.lathe("rubber", [x, y], &[[0.5, 0.], [0.6, 0.45]], 8);
                    }
                }
                m.block("black", [-2., 2.], [-6.8, -6.], [1.36, 1.43]);
            },
        ),
        "Plate On Wall" => put(
            c,
            x_item(row, "Decor/Wall Decor")
                .words("X18,plate,wall decor,ceramic")
                .wall(60.)
                .cost(45.),
            &[("accent", "paint-blue")],
            "Decorated plate on a wire wall hanger",
            |m| {
                let ring = |r: f64, y: f64| -> Vec<P3> {
                    circle(0., 6., r, 24)
                        .iter()
                        .map(|p| at(p[0], y, p[1]))
                        .collect()
                };
                m.loft(
                    "dish",
                    &[
                        ring(3.4, 0.2),
                        ring(5.8, 0.9),
                        ring(6., 1.1),
                        ring(5.8, 1.15),
                        ring(3.6, 0.5),
                    ],
                    false,
                );
                m.loft(
                    "accent",
                    &[
                        ring(5.3, 0.8),
                        ring(5.3, 1.12),
                        ring(4.9, 1.02),
                        ring(4.9, 0.7),
                    ],
                    true,
                );
                for i in 0..8 {
                    let (s, k) = (TAU * i as f64 / 8.).sin_cos();
                    m.tube(
                        "accent",
                        &[
                            at(k * 1.9, 0.45, 6. + s * 1.9),
                            at(k * 1.9, 0.58, 6. + s * 1.9),
                        ],
                        0.55,
                        6,
                    );
                }
                for (x, z) in [(-4.2, 1.5), (4.2, 1.5), (-4.2, 10.5), (4.2, 10.5)] {
                    bar6(
                        m,
                        "metal",
                        at(x * 0.6, 0.1, 6. + (z - 6.) * 0.6),
                        at(x, 1.2, z),
                        0.08,
                    );
                }
            },
        ),
        _ => return false,
    }
    true
}

// Leaves, pots and potted plants

const SPEAR: &[P2] = &[[0., 0.], [0.35, 0.5], [1., 0.], [0.35, -0.5]];
const OVAL: &[P2] = &[
    [0., 0.],
    [0.2, 0.34],
    [0.55, 0.5],
    [0.85, 0.3],
    [1., 0.],
    [0.85, -0.3],
    [0.55, -0.5],
    [0.2, -0.34],
];
const FIDDLE: &[P2] = &[
    [0., 0.],
    [0.16, 0.26],
    [0.36, 0.24],
    [0.62, 0.48],
    [0.88, 0.42],
    [1., 0.],
    [0.88, -0.42],
    [0.62, -0.48],
    [0.36, -0.24],
    [0.16, -0.26],
];
const HEART: &[P2] = &[
    [0.1, 0.],
    [0., 0.26],
    [0.2, 0.5],
    [0.55, 0.38],
    [1., 0.],
    [0.55, -0.38],
    [0.2, -0.5],
    [0., -0.26],
];
const SPLIT: &[P2] = &[
    [0.1, 0.],
    [0., 0.24],
    [0.14, 0.48],
    [0.3, 0.2],
    [0.38, 0.5],
    [0.54, 0.18],
    [0.64, 0.42],
    [0.76, 0.14],
    [1., 0.],
    [0.76, -0.14],
    [0.64, -0.42],
    [0.54, -0.18],
    [0.38, -0.5],
    [0.3, -0.2],
    [0.14, -0.48],
    [0., -0.24],
];
/// One leaf as a thin closed solid. The outline is star shaped about its
/// middle; droop bends the tip down by a share of the length.
#[allow(clippy::too_many_arguments)]
fn leaf(
    m: &mut Mesh,
    slot: &'static str,
    o: P3,
    turn: f64,
    rise: f64,
    len: f64,
    wide: f64,
    q: &[P2],
    droop: f64,
) {
    let ((s, c), (u, k)) = (turn.sin_cos(), rise.sin_cos());
    let along = [c * k, s * k, u];
    let side = [-s, c, 0.];
    let up = cross(along, side);
    let spot = |p: P2, h: f64| {
        let mut v: P3 = std::array::from_fn(|i| {
            o[i] + along[i] * p[0] * len + side[i] * p[1] * wide + up[i] * h
        });
        v[2] -= droop * len * p[0] * p[0];
        v
    };
    let mut pts: Vec<P3> = q.iter().map(|p| spot(*p, 0.)).collect();
    let n = pts.len();
    let t = (len * 0.03).max(0.04);
    pts.push(spot([0.45, 0.], t));
    pts.push(spot([0.45, 0.], -t));
    let mut f = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        f.push([i, j, n]);
        f.push([j, i, n + 1]);
    }
    m.solid(slot, &pts, &f);
}

#[derive(Clone, Copy, PartialEq)]
enum Pot {
    Tapered,
    Bowl,
    Square,
    Tall,
    TallSquare,
    Urn,
    Ribbed,
    Chevron,
    Studded,
    Dimpled,
    Stand,
    Faceted,
    Vase,
    Glass,
    Drum,
    Risers,
    RibbedSquare,
    Slab,
    Calla,
    Classic,
    None,
}
/// Draws a pot and returns the height and radius of the soil.
fn pot(m: &mut Mesh, kind: Pot, w: f64, h: f64, soil: bool) -> P2 {
    let r = w * 0.5;
    let c = [0., 0.];
    let up = |q: &[P2]| -> Vec<P2> { q.iter().map(|p| [p[0] * r, p[1] * h]).collect() };
    let mut mouth = [h * 0.9, r * 0.86];
    let square = |m: &mut Mesh, foot: f64, z0: f64| {
        let q = |k: f64, z: f64| lift(&rounded(-r * k, r * k, -r * k, r * k, 0.6, 1), z);
        m.loft(
            "pot",
            &[q(foot, z0), q(1., h), q(0.88, h), q(0.86, lerp(z0, h, 0.7))],
            false,
        );
    };
    match kind {
        Pot::Tapered => vessel(
            m,
            "pot",
            c,
            0.,
            &up(&[[0.68, 0.], [0.7, 0.03], [1., 1.]]),
            r * 0.08,
        ),
        Pot::Classic => vessel(
            m,
            "pot",
            c,
            0.,
            &up(&[[0.62, 0.], [0.86, 0.78], [1., 0.79], [1., 1.]]),
            r * 0.12,
        ),
        Pot::Bowl => vessel(
            m,
            "pot",
            c,
            0.,
            &up(&[[0.4, 0.], [0.45, 0.06], [0.9, 0.45], [1., 0.8], [0.96, 1.]]),
            r * 0.08,
        ),
        Pot::Drum => vessel(
            m,
            "pot",
            c,
            0.,
            &up(&[[0.96, 0.], [1., 0.03], [1., 1.]]),
            r * 0.08,
        ),
        Pot::Tall => vessel(
            m,
            "pot",
            c,
            0.,
            &up(&[[0.62, 0.], [0.64, 0.02], [1., 1.]]),
            r * 0.1,
        ),
        Pot::Urn => vessel(
            m,
            "pot",
            c,
            0.,
            &up(&[
                [0.5, 0.],
                [0.52, 0.05],
                [0.3, 0.14],
                [0.8, 0.42],
                [1., 0.68],
                [0.8, 0.9],
                [0.9, 1.],
            ]),
            r * 0.1,
        ),
        Pot::Vase => {
            vessel(
                m,
                "pot",
                c,
                0.,
                &up(&[
                    [0.55, 0.],
                    [0.9, 0.2],
                    [1., 0.42],
                    [0.7, 0.72],
                    [0.42, 0.88],
                    [0.5, 1.],
                ]),
                r * 0.07,
            );
            mouth = [h * 0.93, r * 0.38];
        }
        Pot::Glass => {
            vessel(
                m,
                "glass",
                c,
                0.,
                &up(&[[0.8, 0.], [0.84, 0.03], [1., 1.]]),
                r * 0.07,
            );
            m.lathe("water", c, &up(&[[0.72, 0.05], [0.86, 0.6]]), 14);
            return [h * 0.3, r * 0.4];
        }
        Pot::Calla => {
            let n = 20;
            let ring = |k: f64, z: f64, flare: f64| -> Vec<P3> {
                (0..n)
                    .map(|i| {
                        let (s, e) = (TAU * i as f64 / n as f64).sin_cos();
                        let k = r * k * (1. + flare * 0.18 * (1. + s) * 0.5);
                        at(k * e, k * s, h * (z + flare * 0.16 * (s - 1.) * 0.5))
                    })
                    .collect()
            };
            m.loft(
                "pot",
                &[
                    ring(0.4, 0., 0.),
                    ring(0.46, 0.05, 0.),
                    ring(0.6, 0.45, 0.),
                    ring(0.85, 1., 1.),
                    ring(0.76, 0.99, 1.),
                    ring(0.5, 0.6, 0.),
                ],
                false,
            );
            mouth = [h * 0.62, r * 0.48];
        }
        Pot::Square => square(m, 0.76, 0.),
        Pot::TallSquare => square(m, 0.7, 0.),
        Pot::Slab => {
            square(m, 1., 0.);
            for s in [-1., 1.] {
                m.block(
                    "frame",
                    [-r - 0.3, r + 0.3],
                    [s * r - 0.3, s * r + 0.3],
                    [h * 0.3, h * 0.36],
                );
            }
        }
        Pot::Risers | Pot::Dimpled | Pot::RibbedSquare => {
            square(m, 1., h * 0.12);
            for x in [-r * 0.7, r * 0.7] {
                m.block(
                    "frame",
                    [x - r * 0.14, x + r * 0.14],
                    [-r * 0.85, r * 0.85],
                    [0., h * 0.125],
                );
            }
            for side in 0..4 {
                m.place([0.; 3], FRAC_PI_2 * side as f64, |m| {
                    if kind == Pot::Dimpled {
                        for i in 0..4 {
                            for j in 0..4 {
                                stud(
                                    m,
                                    "accent",
                                    at(
                                        lerp(-r * 0.75, r * 0.75, i as f64 / 3.),
                                        r - 0.05,
                                        lerp(h * 0.24, h * 0.88, j as f64 / 3.),
                                    ),
                                    r * 0.13,
                                );
                            }
                        }
                    } else if kind == Pot::RibbedSquare {
                        for i in 0..8 {
                            let x = lerp(-r * 0.88, r * 0.88, i as f64 / 7.);
                            m.prism(
                                "pot",
                                &[
                                    [x - r * 0.08, r - 0.1],
                                    [x + r * 0.08, r - 0.1],
                                    [x, r + 0.5],
                                ],
                                h * 0.14,
                                h * 0.97,
                            );
                        }
                    }
                });
            }
        }
        Pot::Ribbed | Pot::Chevron => {
            vessel(
                m,
                "pot",
                c,
                0.,
                &up(&[[0.7, 0.], [0.72, 0.03], [0.96, 1.]]),
                r * 0.08,
            );
            for i in 0..16 {
                let (s, k) = (TAU * i as f64 / 16.).sin_cos();
                let p = |f: f64, z: f64, t: f64| at(r * f * k - s * t, r * f * s + k * t, h * z);
                if kind == Pot::Ribbed {
                    m.tube("pot", &[p(0.71, 0.03, 0.), p(0.95, 0.95, 0.)], r * 0.06, 5);
                } else {
                    let t = r * 0.18 * if i % 2 == 0 { 1. } else { -1. };
                    for z in [0.3, 0.5, 0.7] {
                        let f = 0.74 + 0.24 * z;
                        bar6(
                            m,
                            "accent",
                            p(f, z - 0.05, -t),
                            p(f + 0.02, z + 0.05, t),
                            0.18,
                        );
                    }
                }
            }
        }
        Pot::Studded => {
            vessel(
                m,
                "pot",
                c,
                0.,
                &up(&[[0.8, 0.], [0.98, 0.3], [1., 0.6], [0.86, 1.]]),
                r * 0.09,
            );
            for j in 0..3 {
                for i in 0..12 {
                    let a = TAU * (i as f64 + 0.5 * (j % 2) as f64) / 12.;
                    let f = [0.95, 1., 0.97][j];
                    m.place([0.; 3], a, |m| {
                        stud(
                            m,
                            "accent",
                            at(0., r * f - 0.05, h * (0.28 + 0.2 * j as f64)),
                            r * 0.1,
                        )
                    });
                }
            }
        }
        Pot::Faceted => {
            let ring = |k: f64, t: f64, z: f64| -> Vec<P3> {
                (0..8)
                    .map(|i| (TAU * (i as f64 + t) / 8.).sin_cos())
                    .map(|(s, c)| at(r * k * c, r * k * s, z * h))
                    .collect()
            };
            m.loft(
                "pot",
                &[
                    ring(0.55, 0., 0.),
                    ring(1., 0.5, 0.45),
                    ring(0.8, 1., 1.),
                    ring(0.7, 1., 1.),
                    ring(0.8, 0.5, 0.55),
                ],
                false,
            );
            mouth = [h * 0.86, r * 0.72];
        }
        Pot::Stand => {
            let b = h * 0.42;
            let q = [[0.6, 0.], [0.94, 0.12], [1., 0.5], [1., 1.]]
                .map(|p: P2| [p[0] * r * 0.92, p[1] * (h - b)]);
            vessel(m, "pot", c, b, &q, r * 0.08);
            for i in 0..4 {
                let (s, k) = (FRAC_PI_2 * (i as f64 + 0.5)).sin_cos();
                bar6(
                    m,
                    "frame",
                    at(k * r, s * r, 0.),
                    at(k * r * 0.98, s * r * 0.98, b + (h - b) * 0.5),
                    r * 0.07,
                );
            }
            for (k, l) in [(1., FRAC_PI_4), (-1., -FRAC_PI_4)] {
                let (s, e) = (l as f64).sin_cos();
                bar6(
                    m,
                    "frame",
                    at(-e * r, -s * r, b - r * 0.02 * k),
                    at(e * r, s * r, b - r * 0.02 * k),
                    r * 0.06,
                );
            }
            mouth[1] = r * 0.8;
        }
        Pot::None => return [0., r],
    }
    if soil {
        let e = mouth[1];
        if matches!(
            kind,
            Pot::Square
                | Pot::TallSquare
                | Pot::Slab
                | Pot::Risers
                | Pot::Dimpled
                | Pot::RibbedSquare
        ) {
            m.block("soil", [-e, e], [-e, e], [mouth[0] - h * 0.12, mouth[0]]);
        } else {
            m.lathe(
                "soil",
                c,
                &[
                    [e * 0.96, mouth[0] - h * 0.1],
                    [e, mouth[0]],
                    [e * 0.4, mouth[0] + e * 0.06],
                ],
                14,
            );
        }
    }
    mouth
}

#[derive(Clone, Copy, PartialEq)]
enum Green {
    None,
    Fiddle,
    Fern,
    Monstera,
    FanPalm,
    Dollar,
    Snake,
    Yucca,
    Aroid,
    Mixed,
}
/// Foliage above a planting point, about h tall and w wide.
fn greens(m: &mut Mesh, kind: Green, o: P3, w: f64, h: f64, seed: usize) {
    let p = "plant";
    let v = |i: usize| vary(seed * 131 + i);
    match kind {
        Green::None => (),
        Green::Fiddle => {
            let trunk = [
                o,
                at(o[0] + 0.6, o[1], o[2] + h * 0.45),
                at(o[0] - 0.3, o[1] + 0.5, o[2] + h * 0.86),
            ];
            m.pipe(
                "stem",
                &trunk,
                |i| [w * 0.03, w * 0.024, w * 0.014][i],
                6,
                false,
            );
            for i in 0..18 {
                let t = 0.36 + 0.6 * i as f64 / 17.;
                let l = w * 0.46 * (1.1 - 0.4 * t);
                let turn = i as f64 * 2.4 + v(i) * 0.4;
                leaf(
                    m,
                    p,
                    at(o[0], o[1], o[2] + h * t * 0.9),
                    turn,
                    0.35 + t * 0.5,
                    l,
                    l * 0.66,
                    FIDDLE,
                    0.16,
                );
            }
        }
        Green::Fern => {
            for i in 0..14 {
                let turn = i as f64 * 2.4;
                let rise = 0.5 + 0.6 * v(i);
                let l = w * 0.55;
                let at_t = |t: f64| {
                    at(
                        o[0] + turn.cos() * rise.cos() * l * t,
                        o[1] + turn.sin() * rise.cos() * l * t,
                        o[2] + rise.sin() * l * t * 1.5 - l * 0.8 * t * t,
                    )
                };
                m.tube(
                    p,
                    &[o, at_t(0.35), at_t(0.7), at_t(1.)],
                    w * 0.004 + 0.05,
                    3,
                );
                for j in 1..6 {
                    let t = j as f64 / 6.;
                    for s in [-1., 1.] {
                        leaf(
                            m,
                            p,
                            at_t(t),
                            turn + s * 1.25,
                            0.1,
                            l * 0.3 * (1.1 - t),
                            l * 0.09,
                            SPEAR,
                            0.2,
                        );
                    }
                }
            }
        }
        Green::Monstera | Green::Aroid | Green::Mixed => {
            let n = if kind == Green::Mixed { 12 } else { 14 };
            for i in 0..n {
                let turn = i as f64 * 2.4;
                let t = i as f64 / (n - 1) as f64;
                let reach = w * 0.26 * (1.1 - 0.5 * t);
                let tip = at(
                    o[0] + turn.cos() * reach,
                    o[1] + turn.sin() * reach,
                    o[2] + h * (0.34 + 0.52 * t),
                );
                let mid = at(
                    lerp(o[0], tip[0], 0.35),
                    lerp(o[1], tip[1], 0.35),
                    lerp(o[2], tip[2], 0.6),
                );
                m.tube(p, &[o, mid, tip], (w * 0.007).max(0.07), 4);
                let l = w * 0.34 * (0.85 + 0.3 * v(i));
                let (q, k) = match kind {
                    Green::Monstera => (SPLIT, 0.95),
                    Green::Aroid => (HEART, 0.62),
                    _ if i % 2 == 0 => (HEART, 0.8),
                    _ => (SPEAR, 0.28),
                };
                leaf(
                    m,
                    p,
                    tip,
                    turn,
                    0.25 - 0.3 * v(i + 40) + t * 0.4,
                    l,
                    l * k,
                    q,
                    0.3,
                );
            }
        }
        Green::FanPalm => {
            for i in 0..9 {
                let turn = i as f64 * 2.4;
                let t = i as f64 / 8.;
                let r = w * 0.24 * (1.1 - 0.4 * t);
                let tip = at(
                    o[0] + turn.cos() * r,
                    o[1] + turn.sin() * r,
                    o[2] + h * (0.4 + 0.42 * t),
                );
                m.tube(p, &[o, tip], (w * 0.008).max(0.08), 4);
                for j in 0..9 {
                    let k = (j as f64 / 8. - 0.5) * 3.6;
                    leaf(
                        m,
                        p,
                        tip,
                        turn + k,
                        0.35,
                        w * 0.27 * (1. - 0.1 * k.abs()),
                        w * 0.045,
                        SPEAR,
                        0.25,
                    );
                }
            }
        }
        Green::Dollar => {
            for i in 0..11 {
                let turn = i as f64 * 2.4;
                let r = w * (0.2 + 0.22 * v(i));
                let l = h * (0.65 + 0.35 * v(i + 20));
                let q = [
                    o,
                    at(
                        o[0] + turn.cos() * r * 0.35,
                        o[1] + turn.sin() * r * 0.35,
                        o[2] + l * 0.55,
                    ),
                    at(o[0] + turn.cos() * r, o[1] + turn.sin() * r, o[2] + l),
                ];
                m.tube("stem", &q, 0.1, 4);
                for j in 0..6 {
                    let t = 0.3 + 0.7 * j as f64 / 5.;
                    let (a, b, t) = if t < 0.5 {
                        (q[0], q[1], t * 2.)
                    } else {
                        (q[1], q[2], t * 2. - 1.)
                    };
                    let p0 = std::array::from_fn(|k| lerp(a[k], b[k], t));
                    leaf(
                        m,
                        p,
                        p0,
                        turn + j as f64 * PI + 0.7,
                        0.3,
                        w * 0.11,
                        w * 0.11,
                        OVAL,
                        0.,
                    );
                }
            }
        }
        Green::Snake => {
            for i in 0..13 {
                let turn = i as f64 * 2.4;
                let r = w * 0.2 * ((i as f64 + 0.3) / 13.).sqrt();
                let q = at(o[0] + turn.cos() * r, o[1] + turn.sin() * r, o[2] - 0.2);
                let l = h * (0.62 + 0.38 * v(i));
                let lean = 0.06 + 0.16 * r / (w * 0.2);
                let blade = |t: f64, k: f64| {
                    let c = at(
                        q[0] + turn.cos() * lean * l * t,
                        q[1] + turn.sin() * lean * l * t,
                        q[2] + l * t,
                    );
                    let (s, e) = (turn + 1.2 + t * 0.8).sin_cos();
                    let b = w * 0.075 * k;
                    vec![
                        at(c[0] - e * b, c[1] - s * b, c[2]),
                        at(c[0] + s * b * 0.25, c[1] - e * b * 0.25, c[2]),
                        at(c[0] + e * b, c[1] + s * b, c[2]),
                        at(c[0] - s * b * 0.25, c[1] + e * b * 0.25, c[2]),
                    ]
                };
                m.loft(
                    p,
                    &[
                        blade(0., 0.6),
                        blade(0.4, 1.),
                        blade(0.8, 0.8),
                        blade(1., 0.06),
                    ],
                    false,
                );
            }
        }
        Green::Yucca => {
            for (k, l) in [(-0.14, 0.5), (0.12, 0.72)] {
                let x = o[0] + w * k;
                let top = o[2] + h * l;
                m.pipe(
                    "stem",
                    &[at(x, o[1], o[2] - 0.2), at(x, o[1], top)],
                    |i| [w * 0.045, w * 0.035][i],
                    7,
                    false,
                );
                for i in 0..20 {
                    let t = i as f64 / 19.;
                    let len = w * 0.36;
                    leaf(
                        m,
                        p,
                        at(x, o[1], top - h * 0.05 + h * 0.05 * t),
                        i as f64 * 2.4,
                        -0.1 + 1.45 * t,
                        len,
                        len * 0.12,
                        SPEAR,
                        0.18,
                    );
                }
            }
        }
    }
}

type Planter = (Pot, f64, f64, Green, f64, f64, &'static str, &'static str);
/// Pot, width, height, foliage, its spread and height, and two finishes.
const POTTED: &[(&str, Planter)] = &[
    (
        "Concretti Calla Plant Pot",
        (
            Pot::Calla,
            14.,
            15.,
            Green::None,
            0.,
            0.,
            "concrete",
            "concrete",
        ),
    ),
    (
        "Ebene Vase",
        (
            Pot::Vase,
            9.,
            16.,
            Green::None,
            0.,
            0.,
            "wood-ebony",
            "metal-brass",
        ),
    ),
    (
        "Large Plant Potter",
        (
            Pot::Urn,
            22.,
            24.,
            Green::None,
            0.,
            0.,
            "paint-charcoal",
            "metal-black",
        ),
    ),
    (
        "Large Plant Potter In White",
        (
            Pot::Urn,
            22.,
            24.,
            Green::None,
            0.,
            0.,
            "ceramic-white",
            "metal-black",
        ),
    ),
    (
        "Pot With Dirt",
        (
            Pot::Classic,
            12.,
            11.,
            Green::None,
            0.,
            0.,
            "tile-terracotta",
            "metal-black",
        ),
    ),
    (
        "Rabs Bronze Pot",
        (
            Pot::Bowl,
            15.,
            12.,
            Green::None,
            0.,
            0.,
            "metal-bronze",
            "metal-brass",
        ),
    ),
    (
        "Rabs Clay Pot Planter",
        (
            Pot::Tapered,
            13.,
            12.,
            Green::None,
            0.,
            0.,
            "tile-terracotta",
            "metal-brass",
        ),
    ),
    (
        "Rabs Clay Pot Planter-Bronze Chevron",
        (
            Pot::Chevron,
            13.,
            12.,
            Green::None,
            0.,
            0.,
            "tile-terracotta",
            "metal-bronze",
        ),
    ),
    (
        "Rabs Clay Pot Planter-Ribbed",
        (
            Pot::Ribbed,
            13.,
            12.,
            Green::None,
            0.,
            0.,
            "tile-terracotta",
            "metal-brass",
        ),
    ),
    (
        "Rabs Clay Pot Planter-Studded Gold",
        (
            Pot::Studded,
            13.,
            12.,
            Green::None,
            0.,
            0.,
            "ceramic-white",
            "metal-gold",
        ),
    ),
    (
        "Rabs Clay Pot Planter-Studded Gold",
        (
            Pot::Studded,
            18.,
            15.,
            Green::None,
            0.,
            0.,
            "ceramic-black",
            "metal-gold",
        ),
    ),
    (
        "Rabs Large Square Planter On Risers-Dimpled",
        (
            Pot::Dimpled,
            20.,
            20.,
            Green::None,
            0.,
            0.,
            "concrete",
            "concrete-polished",
        ),
    ),
    (
        "Rabs Large Square Planter On Risers-Quartz",
        (
            Pot::Risers,
            20.,
            20.,
            Green::None,
            0.,
            0.,
            "counter-quartz-gray",
            "metal-black",
        ),
    ),
    (
        "Rabs Large Square Planter On Risers-Ribbed Concrete",
        (
            Pot::RibbedSquare,
            20.,
            20.,
            Green::None,
            0.,
            0.,
            "concrete",
            "metal-black",
        ),
    ),
    (
        "Rabs Large Square Planter On Risers-White",
        (
            Pot::Risers,
            20.,
            20.,
            Green::None,
            0.,
            0.,
            "paint-white",
            "wood-oak",
        ),
    ),
    (
        "Rabs Planter Pot Terra Cotta Vera Model",
        (
            Pot::Classic,
            16.,
            14.5,
            Green::None,
            0.,
            0.,
            "tile-terracotta",
            "metal-black",
        ),
    ),
    (
        "Rabs Planter With Stand",
        (
            Pot::Stand,
            14.,
            20.,
            Green::None,
            0.,
            0.,
            "ceramic-white",
            "wood-walnut",
        ),
    ),
    (
        "Rabs Planter With Stand-Mustard and Gold",
        (
            Pot::Stand,
            14.,
            20.,
            Green::None,
            0.,
            0.,
            "paint-mustard",
            "metal-gold",
        ),
    ),
    (
        "Rabs Planter With Stand-Wood and Copper",
        (
            Pot::Stand,
            14.,
            20.,
            Green::None,
            0.,
            0.,
            "wood-walnut",
            "metal-copper",
        ),
    ),
    (
        "Rabs Square parametric Planter",
        (
            Pot::Square,
            16.,
            16.,
            Green::None,
            0.,
            0.,
            "concrete",
            "metal-black",
        ),
    ),
    (
        "Plant Base Short",
        (
            Pot::Drum,
            14.,
            6.,
            Green::None,
            0.,
            0.,
            "wood-oak",
            "metal-black",
        ),
    ),
    (
        "Fiddle Leaf Fig in Low Pot",
        (
            Pot::Bowl,
            16.,
            9.,
            Green::Fiddle,
            34.,
            52.,
            "ceramic-white",
            "metal-black",
        ),
    ),
    (
        "Small Fern in Tall Stand",
        (
            Pot::Stand,
            11.,
            30.,
            Green::Fern,
            24.,
            12.,
            "ceramic-white",
            "metal-black",
        ),
    ),
    (
        "Araceae In Shaped Bronze Planter",
        (
            Pot::Urn,
            15.,
            16.,
            Green::Aroid,
            34.,
            30.,
            "metal-bronze",
            "metal-black",
        ),
    ),
    (
        "Araceae In Square Stone Planter",
        (
            Pot::Square,
            15.,
            15.,
            Green::Aroid,
            36.,
            32.,
            "stone-limestone",
            "metal-black",
        ),
    ),
    (
        "Fiddle Leaf Fig Plant in Base",
        (
            Pot::Tapered,
            16.,
            15.,
            Green::Fiddle,
            38.,
            62.,
            "paint-charcoal",
            "metal-black",
        ),
    ),
    (
        "Monstera in Shaped Bronze Planter",
        (
            Pot::Faceted,
            16.,
            15.,
            Green::Monstera,
            40.,
            34.,
            "metal-bronze",
            "metal-black",
        ),
    ),
    (
        "Monstera in Tall Vase",
        (
            Pot::Vase,
            10.,
            22.,
            Green::Monstera,
            30.,
            24.,
            "ceramic-black",
            "metal-black",
        ),
    ),
    (
        "Rabs Double Monstera In Elevated Pot With Water Glass",
        (
            Pot::Stand,
            16.,
            22.,
            Green::Monstera,
            44.,
            36.,
            "ceramic-white",
            "wood-walnut",
        ),
    ),
    (
        "Rabs Fan Palm In Elevated Base",
        (
            Pot::Stand,
            15.,
            20.,
            Green::FanPalm,
            42.,
            44.,
            "paint-greige",
            "wood-oak",
        ),
    ),
    (
        "Rabs Monstera In Pot V1",
        (
            Pot::Classic,
            13.,
            12.,
            Green::Monstera,
            32.,
            26.,
            "tile-terracotta",
            "metal-black",
        ),
    ),
    (
        "Rabs Monstera In Pot V2",
        (
            Pot::Ribbed,
            15.,
            13.,
            Green::Monstera,
            38.,
            32.,
            "ceramic-white",
            "metal-black",
        ),
    ),
    (
        "Rabs Potted Monstera",
        (
            Pot::Drum,
            14.,
            13.,
            Green::Monstera,
            36.,
            30.,
            "concrete",
            "metal-black",
        ),
    ),
    (
        "Rabs Potted Plants V1",
        (
            Pot::Tapered,
            11.,
            10.,
            Green::Mixed,
            26.,
            20.,
            "ceramic-white",
            "metal-black",
        ),
    ),
    (
        "Rabs Reeded Glass Of Water",
        (
            Pot::Glass,
            3.2,
            5.4,
            Green::None,
            0.,
            0.,
            "glass-clear",
            "metal-black",
        ),
    ),
    (
        "Rabs Silver Dollar In Elevated Base",
        (
            Pot::Stand,
            13.,
            19.,
            Green::Dollar,
            28.,
            26.,
            "concrete",
            "metal-black",
        ),
    ),
    (
        "Rabs Silver Dollar In Vase",
        (
            Pot::Vase,
            8.,
            13.,
            Green::Dollar,
            22.,
            20.,
            "ceramic-white",
            "metal-black",
        ),
    ),
    (
        "Rabs Snake Plant In Tall Pot",
        (
            Pot::Tall,
            13.,
            22.,
            Green::Snake,
            22.,
            30.,
            "ceramic-white",
            "metal-black",
        ),
    ),
    (
        "Rabs Snake Plant in Tall Square Planter",
        (
            Pot::TallSquare,
            12.,
            24.,
            Green::Snake,
            22.,
            28.,
            "paint-charcoal",
            "metal-black",
        ),
    ),
    (
        "Rabs Yucca In Elevated Base With Water Glass",
        (
            Pot::Stand,
            15.,
            19.,
            Green::Yucca,
            36.,
            42.,
            "paint-white",
            "wood-walnut",
        ),
    ),
    (
        "Rabs Yucca In Tall Planter",
        (
            Pot::Tall,
            14.,
            24.,
            Green::Yucca,
            38.,
            46.,
            "concrete",
            "metal-black",
        ),
    ),
];
fn potted(c: &mut Catalog, row: Row, n: usize) -> bool {
    if let Some((kind, w, h, green, spread, tall, body, metal)) = pick(POTTED, row.name, n).copied()
    {
        let small = h < 7. && kind == Pot::Glass;
        let mut it = x_item(row, if green == Green::None { DECOR } else { PLANTS })
            .words("X18,planter,pot,houseplant,potted plant,decor")
            .cost(30. + w * h * 0.25 + spread * 2.)
            .island();
        if small {
            it = it.raised(30.);
        }
        let fin = [
            ("pot", body),
            ("frame", metal),
            ("accent", metal),
            ("water", "water"),
            (
                "plant",
                match green {
                    Green::Dollar => "foliage-blue",
                    Green::Snake | Green::Fiddle => "foliage-dark",
                    _ => "foliage-green",
                },
            ),
        ];
        let text = if green == Green::None {
            "Planter with a shaped shell"
        } else {
            "Potted indoor plant with modeled leaves; growth is simplified"
        };
        put(c, it, &fin, text, |m| {
            let top = if kind == Pot::Drum && green == Green::None {
                m.lathe(
                    "pot",
                    [0., 0.],
                    &[[6.4, 0.], [7., 0.4], [7., 5.2], [6.4, 6.]],
                    24,
                );
                m.lathe(
                    "frame",
                    [0., 0.],
                    &[[7.02, 0.5], [7.12, 0.55], [7.12, 1.2], [7.02, 1.25]],
                    24,
                );
                [0.; 2]
            } else {
                pot(
                    m,
                    kind,
                    w,
                    h,
                    kind != Pot::Vase && (green != Green::None || row.name.contains("Dirt")),
                )
            };
            if kind == Pot::Glass {
                for i in 0..14 {
                    m.place([0.; 3], TAU * i as f64 / 14., |m| {
                        m.tube("glass", &[at(0., 1.34, 0.2), at(0., 1.58, 5.2)], 0.12, 4);
                    });
                }
            }
            greens(
                m,
                green,
                at(0., 0., top[0]),
                spread,
                tall,
                row.name.len() + n,
            );
            if row.name.contains("Double") {
                greens(m, green, at(3., 2., top[0]), spread * 0.8, tall * 0.7, 91);
            }
            if row.name.contains("Water Glass") {
                m.place(at(w * 0.5 + 5., 4., 0.), 0., |m| {
                    pot(m, Pot::Glass, 3.2, 5.4, false);
                });
            }
            if row.name.contains("V1") && green == Green::Mixed {
                m.place(at(13., 5., 0.), 0., |m| {
                    let t = pot(m, Pot::Classic, 7., 7., true);
                    greens(m, Green::Snake, at(0., 0., t[0]), 12., 13., 7);
                });
                m.place(at(-10., 7., 0.), 0., |m| {
                    let t = pot(m, Pot::Bowl, 7., 5., true);
                    greens(m, Green::Dollar, at(0., 0., t[0]), 12., 9., 8);
                });
            }
        });
        return true;
    }
    let back = if row.name.ends_with("Green") {
        "paint-green"
    } else {
        "paint-coral"
    };
    match row.name {
        "Rabs Acrylic Stool With Plants"
        | "Rabs Acrylic Stool With Color Backed Base"
        | "Rabs Acrylic Stool With Color Backed Base-Green" => {
            let plants = row.name.ends_with("Plants");
            let it = x_item(row, if plants { PLANTS } else { DECOR })
                .words("X18,acrylic,stool,plant stand,side table")
                .cost(180.)
                .island();
            put(
                c,
                it,
                &[
                    ("frame", "acrylic-clear"),
                    ("top", "acrylic-clear"),
                    ("body", back),
                    ("pot", "ceramic-white"),
                ],
                "Clear waterfall stool used as a plant stand",
                |m| {
                    table(
                        m,
                        &Table {
                            w: 16.,
                            d: 12.,
                            h: 18.,
                            t: 0.7,
                            top: Top::Rect(0.1),
                            under: Under::None,
                            ..T
                        },
                    );
                    for s in [-1., 1.] {
                        let x = [s * 7.3, s * 8.];
                        m.block("frame", ord(x), [0., 12.], [0., 17.4]);
                    }
                    if plants {
                        for (x, w, h, kind) in
                            [(-4., 5.6, 5., Green::Dollar), (3.6, 6.4, 6., Green::Aroid)]
                        {
                            m.place(at(x, 6., 18.), 0., |m| {
                                let t = pot(m, Pot::Tapered, w, h, true);
                                greens(m, kind, at(0., 0., t[0]), 13., 11., 5);
                            });
                        }
                    } else {
                        // Painted sheet behind the clear legs.
                        for s in [-1., 1.] {
                            let x = [s * 7.05, s * 7.28];
                            m.block("body", ord(x), [0.1, 11.9], [0.1, 17.2]);
                        }
                        m.block("body", [-7., 7.], [0.1, 0.4], [0.1, 6.]);
                        if row.name.ends_with("Green") {
                            m.block("body", [-7., 7.], [0.1, 11.9], [5.8, 6.1]);
                        }
                    }
                },
            );
            true
        }
        _ => false,
    }
}

// Clothing and shoes

/// Garment on a hanger, seen edge on along a closet rod. The kind sets the
/// cut and x is the position along the rod, which sits 40 inches up.
fn garment(m: &mut Mesh, kind: char, slot: &'static str, x: f64) {
    let hook = curve(
        &[
            at(x, 10., 37.4),
            at(x, 10., 39.),
            at(x, 11.1, 40.2),
            at(x, 10., 41.2),
            at(x, 9., 40.4),
        ],
        0.7,
    );
    m.tube("metal", &hook, 0.1, 4);
    let t = if kind == 'c' || kind == 'k' { 1.1 } else { 0.7 };
    let span = [x - t, x + t];
    if kind == 'p' || kind == 's' {
        m.tube(
            "hanger",
            &[
                at(x, 10., 37.5),
                at(x, 17.5, 35.),
                at(x, 2.5, 35.),
                at(x, 10., 37.4),
            ],
            0.22,
            4,
        );
        let q: &[P2] = if kind == 'p' {
            &[[4., 35.6], [16., 35.6], [15.6, 10.], [4.4, 10.]]
        } else {
            &[
                [5., 35.2],
                [15., 35.2],
                [18.5, 14.],
                [14., 13.2],
                [10., 14.],
                [6., 13.2],
                [1.5, 14.],
            ]
        };
        return m.run(slot, q, span[0], span[1]);
    }
    m.tube(
        "hanger",
        &[at(x, 1.8, 34.4), at(x, 10., 37.4), at(x, 18.2, 34.4)],
        0.32,
        5,
    );
    // Hem height, waist and hem half width, and sleeve length.
    let (hem, waist, wide, sleeve): (f64, f64, f64, f64) = match kind {
        'c' => (-6., 8.6, 9.8, 22.),
        'j' => (8., 8.4, 9., 22.),
        'd' => (-8., 5.6, 10., 5.),
        'k' => (12., 8.8, 8.6, 19.),
        't' => (12., 8.2, 8.4, 8.),
        _ => (7., 8., 8.6, 21.),
    };
    let mid = lerp(hem, 35., 0.45);
    let q = [
        [10. - wide, hem],
        [10. - waist, mid],
        [1.6, 34.8],
        [7.4, 37.2],
        [10., 36.2],
        [12.6, 37.2],
        [18.4, 34.8],
        [10. + waist, mid],
        [10. + wide, hem],
        [10., hem - 0.5],
    ];
    m.run(slot, &q, span[0], span[1]);
    for s in [-1., 1.] {
        let y = 10. + s * 8.2;
        let end = 34. - sleeve;
        m.pipe(
            slot,
            &[
                at(x, y - s * 1.2, 34.2),
                at(x, y + s * 1.1, 33. - sleeve * 0.45),
                at(x, y + s * 0.7, end),
            ],
            |i| t * [1.5, 1.25, 0.95][i],
            6,
            false,
        );
    }
    if matches!(kind, 'c' | 'j' | 'h') {
        for i in 0..4 {
            let z = lerp(hem + 4., 31., i as f64 / 3.);
            m.tube(
                "knob",
                &[at(x - t - 0.08, 10., z), at(x - t + 0.1, 10., z)],
                0.32,
                6,
            );
        }
    }
}
/// Rod sets: garment kinds in order, each with a color.
const RODS: &[(&str, &[(char, &str)])] = &[
    (
        "Hanging-1",
        &[
            ('h', "fabric-white"),
            ('h', "fabric-blue"),
            ('h', "fabric-white"),
            ('h', "fabric-chambray"),
        ],
    ),
    (
        "Hanging-2",
        &[
            ('j', "fabric-charcoal"),
            ('j', "fabric-navy"),
            ('j', "fabric-tweed"),
        ],
    ),
    (
        "Hanging-3",
        &[
            ('d', "velvet-rose"),
            ('d', "fabric-navy"),
            ('d', "fabric-green"),
        ],
    ),
    (
        "Hanging-4",
        &[
            ('p', "fabric-charcoal"),
            ('p', "fabric-beige"),
            ('p', "fabric-navy"),
            ('p', "fabric-gray"),
            ('p', "fabric-blue"),
        ],
    ),
    (
        "Hanging-5",
        &[
            ('t', "fabric-red"),
            ('t', "fabric-white"),
            ('t', "fabric-gray"),
            ('t', "fabric-teal"),
            ('t', "fabric-navy"),
        ],
    ),
    (
        "Hanging-6",
        &[('c', "fabric-tweed"), ('c', "fabric-charcoal")],
    ),
    (
        "Hanging-7",
        &[
            ('s', "fabric-blush"),
            ('s', "fabric-charcoal"),
            ('s', "fabric-mustard"),
            ('s', "fabric-teal"),
        ],
    ),
    (
        "Hanging-8",
        &[
            ('k', "fabric-cream"),
            ('k', "fabric-green"),
            ('k', "fabric-mustard"),
            ('k', "fabric-gray"),
        ],
    ),
    (
        "Hanging-9",
        &[
            ('h', "fabric-blue"),
            ('h', "fabric-white"),
            ('p', "fabric-charcoal"),
            ('p', "fabric-beige"),
        ],
    ),
    (
        "Hanging-10",
        &[
            ('j', "fabric-gray"),
            ('h', "fabric-white"),
            ('p', "fabric-gray"),
            ('j', "fabric-navy"),
            ('h', "fabric-chambray"),
            ('p', "fabric-navy"),
        ],
    ),
    (
        "Hanging-11",
        &[
            ('d', "fabric-red"),
            ('s', "fabric-navy"),
            ('t', "fabric-white"),
            ('d', "velvet-blue"),
        ],
    ),
    (
        "Hanging-12",
        &[
            ('h', "fabric-white"),
            ('h', "fabric-blush"),
            ('h', "fabric-chambray"),
            ('h', "fabric-blue"),
            ('h', "fabric-linen"),
            ('h', "fabric-gray"),
            ('h', "fabric-white"),
            ('h', "fabric-green"),
        ],
    ),
    (
        "Hanging-13",
        &[
            ('c', "leather-black"),
            ('j', "leather-brown"),
            ('k', "fabric-charcoal"),
        ],
    ),
    (
        "Hanging-14",
        &[
            ('t', "fabric-mustard"),
            ('k', "fabric-teal"),
            ('t', "fabric-blush"),
            ('k', "fabric-red"),
            ('t', "fabric-green"),
            ('k', "fabric-navy"),
        ],
    ),
    (
        "Hanging-15",
        &[
            ('d', "fabric-linen"),
            ('d', "fabric-blush"),
            ('d', "velvet-green"),
            ('d', "fabric-charcoal"),
            ('c', "fabric-beige"),
            ('d', "fabric-teal"),
        ],
    ),
    ("Dress Shirt on Hanger", &[('h', "fabric-white")]),
    ("Rabs Coat", &[('c', "fabric-charcoal")]),
];
fn shoe(m: &mut Mesh, kind: usize, mirror: f64) {
    // Half widths along a foot of 11.5 inches: heel, arch, ball and toe.
    let toe = [0.3, 1.1, 1.5, 0.7][kind];
    let outline = |g: f64| -> Vec<P2> {
        let side = [
            [0.6, 0.],
            [1.35, 0.6],
            [1.4, 3.],
            [1.3, 5.6],
            [1.9, 8.4],
            [1.6, 10.4],
            [toe, 11.6],
        ];
        let k = |p: &P2, s: f64| [s * (p[0] + g) + mirror * 0.25 * (p[1] / 6.).sin(), p[1]];
        side.iter()
            .map(|p| k(p, 1.))
            .chain(side.iter().rev().map(|p| k(p, -1.)))
            .collect()
    };
    let sole = [0.35, 0.4, 0.45, 1.][kind];
    m.prism("sole", &outline(0.14), 0., sole);
    if kind < 2 {
        m.block(
            "sole",
            [-1.3 + mirror * 0.1, 1.3 + mirror * 0.1],
            [0.1, 3.],
            [-0.7, 0.1],
        );
    }
    // Upper: a stack of outlines, high at the heel and low at the toe.
    let open = [5.4, 5., 4.6, 5.][kind];
    let level = |t: f64, g: f64| -> Vec<P3> {
        outline(g)
            .iter()
            .map(|p| {
                let y = p[1];
                let top = if kind == 2 {
                    if y < 4. {
                        0.8
                    } else {
                        2.4 - ((y - 5.5) / 6.).powi(2) * 1.4
                    }
                } else if y < open {
                    [2.6, 2.7, 2., 3.4][kind]
                } else {
                    let v = (y - open) / (11.6 - open);
                    lerp([2.7, 3., 2.3, 3.4][kind], 1.1, v.powf(0.8))
                };
                at(
                    p[0] * (1. - 0.3 * t * t),
                    y,
                    sole + (top - sole).max(0.2) * t,
                )
            })
            .collect()
    };
    m.loft(
        "shoe",
        &[level(0., 0.), level(0.55, 0.05), level(1., -0.2)],
        false,
    );
    let lip = [2.55, 2.65, 0.85, 3.35][kind];
    m.block(
        "black",
        [-0.8 + mirror * 0.1, 0.8 + mirror * 0.1],
        [0.8, open - 0.7],
        [lip - 0.3, lip + 0.09],
    );
    match kind {
        0 => m.block("shoe", [-1.5, 1.7], [5.6, 6.4], [2., 2.75]),
        1 => (0..4).for_each(|i| {
            let y = 5.2 + i as f64 * 0.65;
            let z = 2.98 - i as f64 * 0.2;
            m.block("black", [-0.55, 0.75], [y, y + 0.18], [z - 0.6, z]);
        }),
        2 => m.tube(
            "fabric",
            &[at(-1.7, 4.2, 1.6), at(0., 4., 2.7), at(1.7, 4.2, 1.6)],
            0.5,
            6,
        ),
        _ => {
            for i in 0..5 {
                let y = 5. + i as f64 * 0.75;
                let z = 3.45 - i as f64 * 0.27;
                m.block("fabric", [-0.8, 0.9], [y, y + 0.24], [z - 0.7, z]);
            }
            for s in [-1., 1.] {
                m.run(
                    "accent",
                    &[[3., 1.1], [6.4, 1.1], [4.6, 2.3], [3.8, 2.3]],
                    s * 1.42 - 0.14,
                    s * 1.42 + 0.14,
                );
            }
        }
    }
}
fn clothing(c: &mut Catalog, row: Row) -> bool {
    if let Some(list) = pick(RODS, row.name, 0) {
        let it = x_item(row, "Decor/Clothing")
            .words("X18,clothes,closet,hanging,garment,wardrobe")
            .cost(35. * list.len() as f64)
            .wall(28.);
        put(
            c,
            it,
            &[],
            "Clothing on hangers for a closet rod; the hanger hook sets the rod position",
            |m| {
                for (i, (kind, color)) in list.iter().enumerate() {
                    let x = (i as f64 - (list.len() - 1) as f64 * 0.5) * 2.7;
                    if row.name.starts_with("Dress") || row.name.ends_with("Coat") {
                        // Single garments face the room instead of the rod end.
                        m.place(at(10., 2., 0.), FRAC_PI_2, |m| garment(m, *kind, color, 0.));
                    } else {
                        garment(m, *kind, color, x);
                    }
                }
            },
        );
        return true;
    }
    let (kind, upper) = match row.name {
        "Loafers" => (0, "leather-brown"),
        "Men's Shoes" => (1, "leather-black"),
        "Slippers" => (2, "fabric-gray"),
        "Sneakers" => (3, "fabric-white"),
        _ => return false,
    };
    let it = x_item(row, "Decor/Clothing")
        .words("X18,shoes,footwear,closet")
        .cost(80.)
        .island();
    let sole = if kind == 3 {
        "plastic-white"
    } else {
        "rubber-black"
    };
    put(
        c,
        it,
        &[
            ("shoe", upper),
            ("sole", sole),
            ("fabric", "fabric-cream"),
            ("accent", "paint-navy"),
        ],
        "Pair of shoes, twelve inches long",
        |m| {
            for s in [-1., 1.] {
                m.place(at(s * 2.7, 0., 0.7), -s * 0.05, |m| shoe(m, kind, s));
            }
        },
    );
    true
}

// People and pets

struct Person {
    h: f64,
    /// Shoulder and hip half widths, relative to a height of 70 inches.
    build: P2,
    pose: usize,
    hair: usize,
    skirt: bool,
    fin: &'static [Fin],
}
fn limb(m: &mut Mesh, slot: &'static str, path: &[P3], r: &[f64]) {
    m.pipe(slot, path, |i| r[i], 8, false);
}
/// Simplified standing or seated figure, facing the room.
fn person(m: &mut Mesh, p: &Person) {
    let k = p.h / 70.;
    m.within(
        Frame {
            m: [[k, 0., 0.], [0., k, 0.], [0., 0., k]],
            o: [0.; 3],
        },
        |m| {
            let [sh, hip] = p.build;
            let seated = p.pose == 3;
            let z = if seated { -17. } else { 0. };
            let oval = |a: f64, b: f64, y: f64, h: f64| {
                lift(
                    &circle(0., 0., 1., 12)
                        .iter()
                        .map(|q| [q[0] * a, y + q[1] * b])
                        .collect::<Vec<_>>(),
                    h + z,
                )
            };
            m.loft(
                "shirt",
                &[
                    oval(hip, 4.6, 0., 35.),
                    oval(hip * 0.84, 4., 0.2, 42.),
                    oval(sh * 0.88, 4.7, 0.3, 50.),
                    oval(sh, 4., 0., 56.),
                    oval(sh * 0.55, 3., -0.3, 58.8),
                ],
                false,
            );
            m.lathe("skin", [0., 0.], &[[2.2, 57.6 + z], [2., 61. + z]], 10);
            m.loft(
                "skin",
                &[
                    oval(1.4, 1.7, 0.9, 60.),
                    oval(2.5, 3., 0.5, 61.6),
                    oval(3., 3.7, 0.2, 65.),
                    oval(2.8, 3.5, 0., 67.8),
                    oval(1.2, 1.6, -0.2, 69.6),
                ],
                false,
            );
            m.pipe(
                "skin",
                &[at(0., 3.4, 65.6 + z), at(0., 4.5, 64. + z)],
                |i| [0.25, 0.5][i],
                5,
                false,
            );
            match p.hair {
                1 => m.loft(
                    "hair",
                    &[
                        oval(3.1, 3.2, -0.9, 65.),
                        oval(3.3, 3.9, -0.4, 67.2),
                        oval(2.4, 3., -0.4, 69.6),
                        oval(0.6, 0.8, -0.4, 70.),
                    ],
                    false,
                ),
                2 => m.loft(
                    "hair",
                    &[
                        oval(3.4, 1.5, -3.2, 54.),
                        oval(4., 2.2, -2.6, 60.),
                        oval(3.7, 3.4, -1.2, 66.),
                        oval(3., 3.6, -0.5, 69.),
                        oval(0.8, 1., -0.4, 70.2),
                    ],
                    false,
                ),
                3 => {
                    m.loft(
                        "hair",
                        &[
                            oval(3.1, 3.2, -0.9, 65.),
                            oval(3.3, 3.9, -0.4, 67.2),
                            oval(1.2, 1.5, -0.4, 70.),
                        ],
                        false,
                    );
                    m.ball("hair", at(0., -2.6, 69.4 + z), 1.9);
                }
                _ => (),
            }
            for s in [-1., 1.] {
                let shoulder = at(s * (sh - 0.6), 0., 55.6 + z);
                let (elbow, hand) = match p.pose {
                    1 if s > 0. => (at(s * (sh + 4.), 1., 47.), at(s * (hip + 1.), 3.4, 40.)),
                    2 => (at(s * (sh + 2.4), 0.6, 45.), at(s * (sh * 0.5), 8., 46.)),
                    3 => (at(s * (sh + 1.4), 2.4, 45.6 + z), at(s * 4.6, 12., 39. + z)),
                    4 if s < 0. => (at(s * (sh + 3.4), 1.6, 57.), at(s * (sh + 5.4), 3., 67.)),
                    _ => (at(s * (sh + 1.6), 0., 45.), at(s * (sh + 1.8), 2., 35.4)),
                };
                limb(m, "shirt", &[shoulder, elbow], &[2.1, 1.5]);
                limb(m, "skin", &[elbow, hand], &[1.4, 0.95]);
                m.ball("skin", hand, 1.5);
                let x = s * hip * 0.52;
                let (knee, ankle) = if seated {
                    (at(x * 1.1, 17., 19.6), at(x * 1.1, 18.4, 3.))
                } else {
                    (at(x * 1.05, 0.6, 19.), at(x * 1.1, -0.4, 3.))
                };
                let top = at(x, if seated { 0. } else { 0. }, 36.4 + z);
                if p.skirt {
                    limb(m, "skin", &[top, knee, ankle], &[2.6, 1.9, 1.2]);
                } else {
                    limb(m, "pants", &[top, knee, ankle], &[3.4, 2.5, 1.9]);
                }
                let y = ankle[1];
                pad(
                    m,
                    "shoe",
                    [ankle[0] - 1.7, ankle[0] + 1.7],
                    [y - 2.4, y + 7.6],
                    [0., 3.],
                    1.6,
                );
            }
            if p.skirt {
                if seated {
                    pad(
                        m,
                        "pants",
                        [-hip - 0.6, hip + 0.6],
                        [-4., 17.],
                        [16.4, 22.4],
                        3.,
                    );
                } else {
                    m.loft(
                        "pants",
                        &[
                            oval(hip + 2.6, 6.8, 0., 20.),
                            oval(hip + 0.6, 5., 0., 34.),
                            oval(hip * 0.9, 4.4, 0., 39.),
                        ],
                        false,
                    );
                }
            }
        },
    );
}
fn figures(c: &mut Catalog, row: Row) -> bool {
    let it = x_item(row, "Decor/People and Pets")
        .words("X18,person,people,figure,scale figure,entourage")
        .cost(0.)
        .island();
    let p = match row.name {
        "3d Man-1" => Person {
            h: 70.,
            build: [8.4, 6.2],
            pose: 0,
            hair: 0,
            skirt: false,
            fin: &[
                ("skin", "paint-light-gray"),
                ("shirt", "paint-light-gray"),
                ("pants", "paint-light-gray"),
                ("shoe", "paint-light-gray"),
            ],
        },
        "Ant B" => Person {
            h: 72.,
            build: [9., 6.6],
            pose: 4,
            hair: 1,
            skirt: false,
            fin: &[
                ("shirt", "fabric-red"),
                ("pants", "fabric-navy"),
                ("skin", "paint-taupe"),
            ],
        },
        "FeCharpe Woman-Rab" => Person {
            h: 66.,
            build: [7., 6.6],
            pose: 1,
            hair: 2,
            skirt: true,
            fin: &[
                ("shirt", "fabric-cream"),
                ("pants", "velvet-green"),
                ("blanket", "fabric-mustard"),
            ],
        },
        "Kevin Transue" => Person {
            h: 71.,
            build: [8.8, 6.6],
            pose: 2,
            hair: 1,
            skirt: false,
            fin: &[("shirt", "fabric-chambray"), ("pants", "fabric-charcoal")],
        },
        "Rabs Make Human" => Person {
            h: 68.,
            build: [7.8, 6.4],
            pose: 0,
            hair: 3,
            skirt: false,
            fin: &[
                ("shirt", "fabric-teal"),
                ("pants", "fabric-gray"),
                ("shoe", "fabric-white"),
            ],
        },
        "Sitting Woman" => Person {
            h: 66.,
            build: [7., 6.6],
            pose: 3,
            hair: 2,
            skirt: true,
            fin: &[
                ("shirt", "fabric-white"),
                ("pants", "fabric-navy"),
                ("hair", "paint-black"),
            ],
        },
        "Kevin Transue Bot" => {
            put(
                c,
                it,
                &[
                    ("body", "metal-white"),
                    ("accent", "metal-gunmetal"),
                    ("screen", "furn-tv-screen"),
                ],
                "Generic boxy robot, not a likeness",
                |m| {
                    pad(m, "body", [-9., 9.], [-5., 5.], [30., 52.], 2.);
                    pad(m, "body", [-6., 6.], [-5., 5.], [55., 66.], 2.4);
                    m.block("screen", [-4.6, 4.6], [4.8, 5.3], [57.6, 63.4]);
                    for x in [-2., 2.] {
                        m.tube("light", &[at(x, 5.2, 60.8), at(x, 5.6, 60.8)], 0.9, 10);
                    }
                    m.lathe("accent", [0., 0.], &[[2.4, 51.8], [2.4, 55.2]], 10);
                    bar6(m, "accent", at(4., 0., 65.8), at(4., 0., 70.), 0.2);
                    m.ball("accent", at(4., 0., 70.4), 0.8);
                    m.block("accent", [-5., 5.], [4.8, 5.4], [40., 47.]);
                    for s in [-1., 1.] {
                        m.ball("accent", at(s * 10.4, 0., 49.), 2.3);
                        limb(
                            m,
                            "body",
                            &[at(s * 11., 0., 48.), at(s * 12.4, 1., 39.)],
                            &[1.7, 1.5],
                        );
                        m.ball("accent", at(s * 12.4, 1., 38.4), 1.7);
                        limb(
                            m,
                            "body",
                            &[at(s * 12.4, 1.4, 38.), at(s * 12., 7., 31.)],
                            &[1.5, 1.4],
                        );
                        for t in [-0.8, 0.8] {
                            m.block(
                                "accent",
                                [s * 12. + t - 0.3, s * 12. + t + 0.3],
                                [6.6, 9.4],
                                [28.6, 31.],
                            );
                        }
                        limb(
                            m,
                            "accent",
                            &[
                                at(s * 4.4, 0., 30.4),
                                at(s * 4.8, 0.8, 17.),
                                at(s * 5., 0., 4.),
                            ],
                            &[1.8, 1.5, 1.6],
                        );
                        pad(
                            m,
                            "body",
                            [s * 5. - 2.8, s * 5. + 2.8],
                            [-3.6, 6.],
                            [0., 4.6],
                            1.4,
                        );
                    }
                },
            );
            return true;
        }
        "Rabs Miska Dog" => {
            put(
                c,
                it.words("X18,dog,pet,animal"),
                &[
                    ("fur", "paint-chocolate"),
                    ("skin", "paint-black"),
                    ("accent", "fabric-red"),
                ],
                "Medium sized standing dog, simplified",
                |m| {
                    m.pipe(
                        "fur",
                        &[
                            at(-13., 0., 17.),
                            at(-9., 0., 17.4),
                            at(0., 0., 16.4),
                            at(8., 0., 16.8),
                            at(12., 0., 18.6),
                        ],
                        |i| [2.4, 4.4, 4.2, 5.2, 3.2][i],
                        12,
                        false,
                    );
                    m.pipe(
                        "fur",
                        &[at(9.6, 0., 18.6), at(14.6, 0., 25.)],
                        |i| [3.6, 2.6][i],
                        10,
                        false,
                    );
                    m.pipe(
                        "fur",
                        &[
                            at(12., 0., 26.6),
                            at(14.6, 0., 27.2),
                            at(17.6, 0., 26.6),
                            at(18.6, 0., 25.8),
                            at(22., 0., 25.),
                        ],
                        |i| [1.6, 3., 2.7, 1.7, 1.2][i],
                        10,
                        false,
                    );
                    m.ball("skin", at(22.2, 0., 25.4), 0.75);
                    m.tube("accent", &[at(11.9, 0., 21.6), at(12.7, 0., 22.7)], 3.4, 12);
                    for s in [-1., 1.] {
                        leaf(
                            m,
                            "fur",
                            at(14., s * 2.2, 28.6),
                            s * 1.9,
                            -0.5,
                            4.6,
                            2.8,
                            OVAL,
                            0.5,
                        );
                        m.ball("skin", at(18., s * 1.7, 27.6), 0.4);
                        limb(
                            m,
                            "fur",
                            &[
                                at(8.8, s * 2.6, 15.),
                                at(8.2, s * 2.8, 8.),
                                at(8.8, s * 2.8, 1.),
                            ],
                            &[2.2, 1.3, 1.],
                        );
                        limb(
                            m,
                            "fur",
                            &[
                                at(-9.6, s * 2.4, 16.),
                                at(-7.8, s * 2.8, 9.4),
                                at(-11., s * 2.8, 5.6),
                                at(-10.4, s * 2.8, 1.),
                            ],
                            &[3., 1.7, 1.1, 1.],
                        );
                        for x in [9.6, -9.6] {
                            pad(
                                m,
                                "fur",
                                [x - 1.9, x + 1.9],
                                [s * 2.8 - 1.3, s * 2.8 + 1.3],
                                [0., 1.7],
                                0.9,
                            );
                        }
                    }
                    m.pipe(
                        "fur",
                        &[at(-12.6, 0., 18.6), at(-17., 0., 22.), at(-19., 0., 27.)],
                        |i| [1.2, 1., 0.3][i],
                        7,
                        false,
                    );
                },
            );
            return true;
        }
        _ => return false,
    };
    put(
        c,
        it,
        p.fin,
        "Generic scale figure in simple clothing, not a likeness of any person",
        |m| {
            person(m, &p);
            if row.name.starts_with("FeCharpe") {
                // Scarf around the neck with two hanging ends.
                m.hoop(
                    "blanket",
                    &loop_path(&circle(0., 0.2, 3.1, 12), 55.4),
                    1.3,
                    6,
                );
                for (x, l) in [(-1.6, 14.), (1.4, 18.)] {
                    m.block("blanket", [x - 1.4, x + 1.4], [4.2, 5.], [55.4 - l, 55.4]);
                }
            }
            if row.name == "Sitting Woman" {
                m.block("board", [-8.4, 8.4], [-6., 9.], [14.4, 15.9]);
                for x in [-7., 7.] {
                    m.block("board", [x - 0.9, x + 0.9], [-5., 8.], [0., 14.5]);
                }
            }
        },
    );
    true
}

// Electronics, lamps, curtains and everything else

fn screen(m: &mut Mesh, w: f64, h: f64, z: f64, y: f64, bow: f64) {
    let a = w * 0.5;
    let arc = |t0: f64, i: f64| -> Vec<P2> {
        let edge = |d: f64| {
            (0..=10).map(move |k| {
                let u = k as f64 / 5. - 1.;
                [u * (a - i), y + bow * u * u + d]
            })
        };
        edge(t0)
            .chain(edge(t0 + if i > 0. { 0.5 } else { 1.4 }).rev())
            .collect()
    };
    if bow == 0. {
        m.block("black", [-a, a], [y, y + 1.6], [z, z + h]);
        m.block(
            "screen",
            [-a + 0.35, a - 0.35],
            [y + 1.5, y + 1.66],
            [z + 0.7, z + h - 0.35],
        );
    } else {
        m.prism("black", &arc(0., 0.), z, z + h);
        m.prism("screen", &arc(0.96, 0.4), z + 0.6, z + h - 0.4);
    }
}
fn speaker(m: &mut Mesh, x: P2, y: P2, z: P2, cones: &[P2]) {
    pad(m, "body", x, y, z, 0.6);
    let c = (x[0] + x[1]) * 0.5;
    for p in cones {
        let ring = |r: f64, d: f64| -> Vec<P3> {
            circle(c, p[0], r, 16)
                .iter()
                .map(|q| at(q[0], y[1] + d, q[1]))
                .collect()
        };
        m.loft(
            "black",
            &[
                ring(p[1], -0.1),
                ring(p[1], 0.3),
                ring(p[1] * 0.86, 0.3),
                ring(p[1] * 0.3, 0.06),
                ring(p[1] * 0.25, 0.2),
            ],
            false,
        );
    }
}
fn turntable(m: &mut Mesh, lid: bool) {
    pad(m, "body", [-8.8, 8.8], [0., 14.], [0.8, 4.4], 0.6);
    for x in [-7.4, 7.4] {
        for y in [1.6, 12.4] {
            m.lathe("black", [x, y], &[[0.9, 0.], [0.8, 0.9]], 10);
        }
    }
    m.lathe("steel", [-1.6, 7.], &[[6.2, 4.3], [6.2, 5.1]], 24);
    m.lathe(
        "black",
        [-1.6, 7.],
        &[[5.9, 5.], [5.9, 5.25], [0.3, 5.25]],
        24,
    );
    m.lathe("label", [-1.6, 7.], &[[1.9, 5.2], [1.9, 5.32]], 14);
    m.lathe(
        "steel",
        [6.6, 2.8],
        &[[1.3, 4.3], [1.3, 5.6], [0.7, 5.8], [0.7, 6.4]],
        12,
    );
    m.tube(
        "steel",
        &curve(
            &[at(6.6, 1.2, 6.2), at(6.6, 8.6, 6.1), at(3., 10.6, 5.7)],
            1.5,
        ),
        0.2,
        6,
    );
    m.block("black", [2.4, 3.6], [10.2, 11.4], [5.35, 5.9]);
    m.lathe("knob", [7.2, 12.4], &[[0.6, 4.3], [0.6, 4.9]], 10);
    if lid {
        m.tilt(at(0., 0.2, 5.2), -0.35, |m| {
            let q = |i: f64, y: f64| -> Vec<P3> {
                rect(-8.6 + i, 8.6 - i, i, 13.4 - i)
                    .iter()
                    .map(|p| at(p[0], y, p[1]))
                    .collect()
            };
            m.loft(
                "glass",
                &[q(0., 2.6), q(0., 0.), q(0.3, 0.2), q(0.3, 2.6)],
                false,
            );
        });
    }
}
fn tower_pc(m: &mut Mesh, clear: bool) {
    let (w, d, h) = if clear {
        (9.4, 19., 20.)
    } else {
        (7.2, 16., 15.4)
    };
    m.block("body", [-w * 0.5, w * 0.5], [0., d], [0.7, h]);
    for y in [2., d - 2.] {
        m.block(
            "black",
            [-w * 0.5 - 0.3, w * 0.5 + 0.3],
            [y - 1., y + 1.],
            [0., 0.8],
        );
    }
    m.block(
        "black",
        [-w * 0.46, w * 0.46],
        [d - 0.1, d + 0.4],
        [1.4, h - 0.8],
    );
    let n = if clear { 3 } else { 1 };
    for i in 0..n {
        let z = lerp(4.4, h - 4.4, if n == 1 { 0.2 } else { i as f64 / 2. });
        let ring = |r: f64, y: f64| -> Vec<P3> {
            circle(0., z, r, 16)
                .iter()
                .map(|p| at(p[0], y, p[1]))
                .collect()
        };
        let r = w * 0.36;
        m.loft(
            "light",
            &[
                ring(r, d + 0.3),
                ring(r, d + 0.6),
                ring(r * 0.88, d + 0.6),
                ring(r * 0.88, d + 0.3),
            ],
            true,
        );
        for j in 0..5 {
            let (s, k) = (TAU * j as f64 / 5.).sin_cos();
            bar6(
                m,
                "steel",
                at(0., d + 0.45, z),
                at(k * r * 0.85, d + 0.45, z + s * r * 0.85),
                0.28,
            );
        }
    }
    if clear {
        m.block(
            "glass",
            [w * 0.5, w * 0.5 + 0.2],
            [0.6, d - 0.6],
            [1.4, h - 0.8],
        );
    } else {
        m.block(
            "steel",
            [-w * 0.4, w * 0.4],
            [d + 0.3, d + 0.5],
            [h - 3.4, h - 1.8],
        );
    }
    m.tube(
        "steel",
        &[at(w * 0.3, d + 0.3, h - 0.9), at(w * 0.3, d + 0.7, h - 0.9)],
        0.35,
        8,
    );
}
fn shade(m: &mut Mesh, c: P2, z: f64, r0: f64, r1: f64, h: f64) {
    let ring = |r: f64, z: f64| lift(&circle(c[0], c[1], r, 20), z);
    m.loft(
        "shade",
        &[
            ring(r0, z),
            ring(r1, z + h),
            ring(r1 - 0.12, z + h),
            ring(r0 - 0.12, z),
        ],
        true,
    );
    m.ball(
        "light",
        at(c[0], c[1], z + h * 0.45),
        (r0.min(r1) * 0.4).min(1.4),
    );
}
fn foam(m: &mut Mesh, wedges: bool) {
    m.block("foam", [-12., 12.], [0., 0.8], [0., 24.]);
    for i in 0..8 {
        let z = i as f64 * 3.;
        if wedges {
            m.run(
                "foam",
                &[[0.7, z], [2.4, z + 1.5], [0.7, z + 3.]],
                -12.,
                12.,
            );
        } else {
            for j in 0..8 {
                let x = -10.5 + j as f64 * 3.;
                let q = [
                    at(x - 1.5, 0.75, z),
                    at(x + 1.5, 0.75, z),
                    at(x + 1.5, 0.75, z + 3.),
                    at(x - 1.5, 0.75, z + 3.),
                    at(x, 2.8, z + 1.5),
                ];
                m.solid(
                    "foam",
                    &q,
                    &[
                        [0, 1, 4],
                        [1, 2, 4],
                        [2, 3, 4],
                        [3, 0, 4],
                        [0, 2, 1],
                        [0, 3, 2],
                    ],
                );
            }
        }
    }
}
fn easel(m: &mut Mesh, h: f64) {
    for s in [-1., 1.] {
        bar6(m, "frame", at(s * 13., 22., 0.6), at(s * 2., 9., h), 0.75);
    }
    bar6(m, "frame", at(0., 0., 0.6), at(0., 8.6, h - 2.), 0.75);
    m.block("frame", [-12., 12.], [16., 19.6], [25., 26.2]);
    m.tilt(at(0., 17.6, 26.), -0.225, |m| {
        m.block("frame", [-1., 1.], [-0.9, 0.1], [0., h - 30.])
    });
}

fn objects(c: &mut Catalog, row: Row, n: usize) -> bool {
    let tech = |cost: f64| {
        x_item(row, TECH)
            .words("X18,electronics,computer,audio,video")
            .cost(cost)
    };
    let desk = |cost: f64| tech(cost).raised(30.);
    let small = |cost: f64| {
        x_item(row, DECOR)
            .words("X18,decor,accessory,tabletop")
            .cost(cost)
            .raised(30.)
    };
    let lamp = |cost: f64, p: P3| {
        x_item(row, "Decor/Lamps")
            .words("X18,lamp,light,floor lamp,table lamp")
            .cost(cost)
            .lamp(800., p)
    };
    let drape = |cost: f64| {
        x_item(row, "Decor/Window Treatments")
            .words("X18,curtain,drapery,rod,window")
            .cost(cost)
    };
    let dark: &[Fin] = &[("body", "plastic-black")];
    match row.name {
        "LG curved Monitor" => put(
            c,
            desk(650.),
            dark,
            "Curved 34 inch monitor on a crescent stand",
            |m| {
                screen(m, 32., 14.4, 5.4, 3., 2.4);
                m.block("body", [-1.6, 1.6], [1.6, 3.4], [0.5, 13.]);
                m.prism(
                    "body",
                    &strip([0., 1.], 8.4, 10., 0.35, PI - 0.35, 12),
                    0.,
                    0.6,
                );
                m.block("body", [-1.4, 1.4], [1.6, 10.], [0., 0.7]);
            },
        ),
        "Wide Screen Curved Monitor" => put(
            c,
            desk(1100.),
            dark,
            "Super wide 49 inch curved monitor on a V stand",
            |m| {
                screen(m, 47., 14.6, 5., 3., 5.);
                m.block("body", [-2.4, 2.4], [1., 3.4], [0.4, 14.]);
                for s in [-1., 1.] {
                    m.pipe(
                        "body",
                        &[at(0., 2., 0.7), at(s * 11., 12., 0.6)],
                        |i| [0.9, 0.5][i],
                        6,
                        false,
                    );
                }
            },
        ),
        "LG monitor Base" => put(
            c,
            desk(80.),
            dark,
            "Monitor stand with a crescent foot and mounting plate",
            |m| {
                m.prism(
                    "body",
                    &strip([0., 0.], 8.4, 10., 0.35, PI - 0.35, 14),
                    0.,
                    0.6,
                );
                m.block("body", [-1.4, 1.4], [0.4, 9.], [0., 0.7]);
                pad(m, "body", [-1.6, 1.6], [0., 1.8], [0.5, 13.], 0.6);
                m.block("steel", [-2.2, 2.2], [1.7, 2.3], [8.4, 12.8]);
                for x in [-1.6, 1.6] {
                    for z in [9., 12.2] {
                        m.tube("black", &[at(x, 2.2, z), at(x, 2.5, z)], 0.25, 6);
                    }
                }
            },
        ),
        "Flat Screen 1" => put(
            c,
            tech(900.).ceiling(),
            dark,
            "Drop down 55 inch screen on a telescoping ceiling mount",
            |m| {
                screen(m, 48.6, 28., 0., 2., 0.);
                m.block("steel", [-8., 8.], [1., 2.1], [8., 20.]);
                m.block("steel", [-1.4, 1.4], [-1.2, 1.2], [12., 38.]);
                m.block("body", [-2., 2.], [-1.8, 1.8], [30., 47.]);
                pad(m, "body", [-7., 7.], [-5., 5.], [46.6, 48.], 0.5);
            },
        ),
        "Flat Screen 1-On-Netflix" => put(
            c,
            tech(900.).wall(38.),
            dark,
            "Wall mounted 65 inch screen showing a generic row of titles",
            |m| {
                screen(m, 57., 32.6, 0., 0.5, 0.);
                m.block("steel", [-9., 9.], [0., 0.6], [8., 24.]);
                m.block("paint-burgundy", [-27., 27.], [2.1, 2.24], [15.6, 31.]);
                m.block("paint-white", [-24., -9.], [2.2, 2.32], [22., 24.]);
                m.block("paint-white", [-24., -17.], [2.2, 2.32], [18., 19.8]);
                for i in 0..5 {
                    let slot = [
                        "paint-teal",
                        "paint-mustard",
                        "paint-slate",
                        "paint-coral",
                        "paint-plum",
                    ][i];
                    let x = -26.6 + i as f64 * 10.8;
                    m.block(slot, [x, x + 10.], [2.1, 2.26], [7.4, 13.6]);
                    m.block(
                        [
                            "paint-coral",
                            "paint-navy",
                            "paint-sage",
                            "paint-blue",
                            "paint-butter",
                        ][i],
                        [x, x + 10.],
                        [2.1, 2.26],
                        [1., 6.4],
                    );
                }
            },
        ),
        "Cooler+Master+Ups+100+(G-machine)" => put(
            c,
            tech(1600.).island(),
            dark,
            "Large computer case with three front fans and a clear side",
            |m| {
                tower_pc(m, true);
                for s in [-1., 1.] {
                    m.tube(
                        "steel",
                        &curve(
                            &[
                                at(s * 3.6, 2., 19.8),
                                at(s * 3.6, 3., 22.),
                                at(s * 3.6, 16., 22.),
                                at(s * 3.6, 17., 19.8),
                            ],
                            1.4,
                        ),
                        0.45,
                        6,
                    );
                }
            },
        ),
        "Computer Tower" => put(
            c,
            tech(700.).island(),
            dark,
            "Compact computer tower with one fan and a drive bay",
            |m| tower_pc(m, false),
        ),
        "Corsair Gaming Mouse" => put(
            c,
            desk(70.),
            dark,
            "Contoured mouse with a wheel, side buttons and light strip",
            |m| {
                let ring = |k: f64, z: f64| -> Vec<P3> {
                    circle(0., 0., 1., 16)
                        .iter()
                        .map(|p| {
                            at(
                                p[0] * 1.35 * k * (1. - 0.12 * p[1]),
                                2.4 + p[1] * 2.4 * k,
                                z * (1. - 0.3 * p[1]),
                            )
                        })
                        .collect()
                };
                m.loft(
                    "body",
                    &[
                        ring(0.94, 0.05),
                        ring(1., 0.3),
                        ring(0.96, 0.8),
                        ring(0.72, 1.3),
                        ring(0.3, 1.5),
                    ],
                    false,
                );
                m.tube("rubber", &[at(-0.16, 3.9, 1.), at(0.16, 3.9, 1.)], 0.42, 12);
                m.block("steel", [-1.42, -1.2], [1.9, 2.7], [0.6, 0.85]);
                m.block("light", [-0.4, 0.4], [0.5, 1.1], [1.1, 1.56]);
            },
        ),
        "jarvis control" => put(
            c,
            small(60.),
            dark,
            "Desk height controller with a display, arrows and four presets",
            |m| {
                pad(m, "body", [-2.6, 2.6], [0., 1.8], [0., 1.], 0.4);
                m.tilt(at(0., 1.7, 0.5), 0.3, |m| {
                    m.block("body", [-2.5, 2.5], [-0.3, 0.4], [-0.6, 0.6]);
                    m.block("screen", [-0.7, 0.7], [0.3, 0.46], [-0.35, 0.35]);
                    for i in 0..4 {
                        let x = [-2.1, -1.4, 1.2, 1.9][i];
                        m.tube("steel", &[at(x, 0.35, 0.), at(x, 0.52, 0.)], 0.24, 8);
                    }
                });
            },
        ),
        "Sound+Foam" | "Rabs Sound Foam" => {
            let wedges = row.name.starts_with("Sound");
            put(
                c,
                x_item(row, OFFICE)
                    .words("X18,acoustic,sound foam,studio,wall panel")
                    .wall(48.)
                    .cost(25.),
                &[],
                "Two foot acoustic wall panel",
                |m| foam(m, wedges),
            )
        }
        "Mic on Stand" => put(
            c,
            tech(150.).island(),
            dark,
            "Microphone on a round base with a boom arm",
            |m| {
                m.lathe("body", [0., 0.], &[[5., 0.], [5., 0.6], [0.7, 1.2]], 18);
                bar6(m, "steel", at(0., 0., 1.), at(0., 0., 50.), 0.42);
                m.tube("body", &[at(0., 0., 30.), at(0., 0., 34.)], 0.75, 8);
                bar6(m, "steel", at(0., -10., 47.), at(0., 18., 56.), 0.32);
                m.ball("body", at(0., 0., 50.2), 1.1);
                m.pipe(
                    "body",
                    &[at(0., 17., 55.7), at(0., 23., 57.6)],
                    |i| [0.55, 0.85][i],
                    10,
                    false,
                );
                m.ball("steel", at(0., 24., 57.9), 1.2);
                m.tube(
                    "black",
                    &curve(
                        &[
                            at(0., 17., 55.4),
                            at(0., 12., 50.),
                            at(0., 0.8, 28.),
                            at(0., 1.2, 1.4),
                        ],
                        4.,
                    ),
                    0.12,
                    4,
                );
            },
        ),
        "Record Player" | "Rabs Record Player" => {
            let rab = row.name.starts_with("Rabs");
            let fin = [
                ("body", if rab { "wood-walnut" } else { "plastic-black" }),
                ("label", if rab { "paint-red" } else { "paint-mustard" }),
            ];
            put(
                c,
                desk(300.),
                &fin,
                "Turntable with a platter, tone arm and record",
                |m| turntable(m, rab),
            )
        }
        "Rabs Skyline Tower Speakers" => put(
            c,
            tech(900.).island(),
            &[("body", "wood-walnut")],
            "Pair of floor standing speakers with stepped cabinets",
            |m| {
                for s in [-1., 1.] {
                    m.place(at(s * 24., 0., 0.), 0., |m| {
                        pad(m, "black", [-5.6, 5.6], [-0.4, 13.6], [0., 1.2], 0.5);
                        speaker(
                            m,
                            [-4.6, 4.6],
                            [0., 13.],
                            [1.2, 30.],
                            &[[7., 3.6], [16., 3.6], [25., 3.6]],
                        );
                        speaker(
                            m,
                            [-3.8, 3.8],
                            [0., 11.],
                            [30., 42.],
                            &[[34., 2.6], [39.4, 1.2]],
                        );
                    });
                }
            },
        ),
        "Rabs SX-1980" => put(
            c,
            desk(1200.),
            &[("body", "wood-walnut"), ("light", "light-amber")],
            "Vintage style stereo receiver in a wood case with a lit tuning dial",
            |m| {
                m.block("body", [-11., -10.2], [0., 18.], [0.6, 8.4]);
                m.block("body", [10.2, 11.], [0., 18.], [0.6, 8.4]);
                m.block("body", [-11., 11.], [0., 18.], [8.3, 9.1]);
                m.block("black", [-10.3, 10.3], [0.3, 17.4], [0.6, 8.35]);
                m.block("steel", [-10.2, 10.2], [17.3, 17.8], [0.7, 8.2]);
                m.block("light", [-9.6, 5.4], [17.7, 17.9], [5.2, 7.7]);
                m.tube("steel", &[at(7.7, 17.7, 6.4), at(7.7, 19., 6.4)], 1.3, 18);
                m.tube("steel", &[at(7.7, 17.7, 2.8), at(7.7, 18.9, 2.8)], 1., 16);
                for i in 0..7 {
                    let x = -9. + i as f64 * 2.1;
                    m.tube(
                        "steel",
                        &[at(x, 17.7, 3.6), at(x, 18.5, 3.6)],
                        if i % 3 == 0 { 0.65 } else { 0.45 },
                        10,
                    );
                    m.block("steel", [x - 0.14, x + 0.14], [17.7, 18.5], [1.3, 2.1]);
                }
                for x in [-9., 9.] {
                    for y in [1.5, 16.] {
                        m.lathe("rubber", [x, y], &[[0.8, 0.], [0.8, 0.7]], 8);
                    }
                }
            },
        ),
        "Rabs Desktop Speaker" => put(
            c,
            desk(120.),
            &[("body", "wood-oak")],
            "Two way bookshelf speaker with a bass port",
            |m| {
                speaker(
                    m,
                    [-3.4, 3.4],
                    [0., 8.],
                    [0., 10.8],
                    &[[4., 2.5], [8.4, 1.1]],
                );
                m.tube("steel", &[at(2.4, 7.9, 1.), at(2.4, 8.3, 1.)], 0.3, 8);
            },
        ),
        "Soundbar JBL" => put(
            c,
            desk(300.),
            dark,
            "Unbranded soundbar with a slotted grille",
            |m| {
                m.soft("body", [-19., 19.], [0., 3.4], [0.2, 2.4], 1.2);
                for i in 0..24 {
                    let x = -17.2 + i as f64 * 1.5;
                    m.block("steel", [x - 0.4, x + 0.4], [3.3, 3.5], [0.6, 2.]);
                }
                for x in [-14., 14.] {
                    m.block("rubber", [x - 2., x + 2.], [0.6, 2.8], [0., 0.25]);
                }
            },
        ),
        "VR Pulley 2" => put(
            c,
            x_item(row, TECH)
                .words("X18,pulley,cable,vr,ceiling")
                .ceiling()
                .cost(18.),
            dark,
            "Retractable cable pulley with a ceiling hook and a hanging loop",
            |m| {
                m.lathe("body", [0., 0.], &[[1., 5.6], [1., 6.]], 12);
                bar6(m, "steel", at(0., 0., 4.6), at(0., 0., 5.7), 0.15);
                m.tube("body", &[at(-0.6, 0., 3.4), at(0.6, 0., 3.4)], 1.4, 18);
                for s in [-1., 1.] {
                    m.tube(
                        "steel",
                        &[at(s * 0.55, 0., 3.4), at(s * 0.8, 0., 3.4)],
                        0.8,
                        12,
                    );
                }
                bar6(m, "black", at(0., 1.2, 3.2), at(0., 1.2, 1.2), 0.08);
                let ring: Vec<P3> = circle(1.2, 0.7, 0.55, 12)
                    .iter()
                    .map(|p| at(0., p[0], p[1]))
                    .collect();
                m.hoop("body", &ring, 0.14, 6);
            },
        ),
        // Fireplace leftovers in the archived furniture folders.
        "Rabs Lexington Mantle" => put(
            c,
            x_item(row, "Fireplaces/Mantels and Surrounds")
                .words("X18,mantel,fireplace,surround")
                .cost(900.),
            &[],
            "Mantel with fluted legs, dentils and a stepped shelf for a 36 in opening",
            |m| {
                mantel(m, 2, 36., 30.);
                for s in [-1., 1.] {
                    m.block(
                        "mantel",
                        [s * 27.7 - 1.6, s * 27.7 + 1.6],
                        [1.8, 3.4],
                        [38.6, 43.4],
                    );
                }
                m.loft(
                    "mantel",
                    &[(7., 1.8), (6., 3.2)].map(|(r, y)| {
                        circle(0., 0., 1., 20)
                            .iter()
                            .map(|p| at(p[0] * r, y, 41. + p[1] * r * 0.32))
                            .collect()
                    }),
                    false,
                );
            },
        ),
        "Rabs Fireplace Assy-1" => put(
            c,
            x_item(row, "Fireplaces/Traditional and Masonry")
                .words("X18,fireplace,firebox,hearth,mantel")
                .cost(2400.),
            &[],
            "Mantel, facing, firebox, hearth and unlit logs for a 36 in opening",
            |m| {
                m.place(at(0., 18., 2.), 0., |m| {
                    mantel(m, 0, 36., 30.);
                    facing(m, 36., 30.);
                });
                m.block("hearth", [-32., 32.], [18., 36.], [0., 2.]);
                m.block("firebox", [-18.5, 18.5], [0., 18.2], [0.5, 2.]);
                m.block("firebox", [-14., 14.], [0., 1.5], [1.9, 32.5]);
                for s in [-1., 1.] {
                    let mut q = vec![
                        [s * 18., 18.1],
                        [s * 19.5, 18.1],
                        [s * 15.5, 0.],
                        [s * 14., 0.],
                    ];
                    if s > 0. {
                        q.reverse();
                    }
                    m.prism("firebox", &q, 1.9, 32.5);
                }
                m.block("firebox", [-19.5, 19.5], [0., 18.1], [32.4, 34.]);
                grate(m, at(0., 9., 2.), 20., 10., 3.);
                logs(m, at(0., 9., 5.2), 20., 10., 41);
            },
        ),
        "Fireplace Logs on Base-Rab" => put(
            c,
            x_item(row, "Fireplaces/Hearths and Accessories")
                .words("X18,logs,fireplace,grate,embers")
                .cost(140.),
            &[],
            "Log set on an ember bed and iron grate",
            |m| {
                m.block("hearth", [-13., 13.], [-7., 7.], [0., 0.8]);
                grate(m, at(0., 0., 0.8), 22., 10., 3.2);
                embers(m, at(0., 0., 0.82), 22., 11.);
                logs(m, at(0., 0., 4.2), 22., 11., 17);
            },
        ),
        "Rabs Towel" => {
            let it = x_item(row, BATH)
                .words("X18,towel,bath,laundry,textile")
                .cost(25.);
            if n == 0 {
                put(
                    c,
                    it.wall(36.),
                    &[("fabric", "fabric-white"), ("accent", "fabric-gray")],
                    "Bath towel folded over a 24 in wall bar",
                    |m| {
                        bar(m, 12., 3., 26., 0);
                        bracket(m, -11.6, 26., 3., 0);
                        bracket(m, 11.6, 26., 3., 0);
                        towel(m, [-8., 8.], 3., 26., 25.);
                    },
                )
            } else {
                put(
                    c,
                    it,
                    &[("fabric", "fabric-blue"), ("accent", "fabric-white")],
                    "Loose stack of three folded laundry towels",
                    |m| things(m, &[("towels", 0., 0., 0., 15., 5.4)]),
                )
            }
        }
        "Rabs Towel on Hook" => put(
            c,
            x_item(row, BATH)
                .words("X18,towel,hook,bath,laundry")
                .cost(35.)
                .wall(36.),
            &[("fabric", "fabric-linen")],
            "Towel gathered on a single wall hook",
            |m| {
                m.disc("metal", at(0., 0., 30.), at(0., 0.4, 30.), 1.3);
                m.tube(
                    "metal",
                    &curve(
                        &[at(0., 0.3, 30.), at(0., 2.6, 29.6), at(0., 3., 31.4)],
                        0.8,
                    ),
                    0.35,
                    6,
                );
                let ring = |a: f64, b: f64, y: f64, z: f64, w: f64| -> Vec<P3> {
                    (0..20)
                        .map(|i| {
                            let t = TAU * i as f64 / 20.;
                            let f = 1. + w * if i % 2 == 0 { 1. } else { -1. };
                            at(a * f * t.cos(), y + b * f * t.sin(), z)
                        })
                        .collect()
                };
                m.loft(
                    "fabric",
                    &[
                        ring(6.6, 1.5, 2.2, 0., 0.12),
                        ring(5.6, 1.6, 2.2, 12., 0.14),
                        ring(3.2, 1.6, 2.4, 24., 0.12),
                        ring(1.2, 1.1, 2.5, 30., 0.05),
                        ring(0.5, 0.5, 2.6, 31., 0.),
                    ],
                    false,
                );
            },
        ),
        "Rabs Single Gang Electrical Box As Fixture" => put(
            c,
            x_item(row, "Electrical/Devices")
                .words("X18,electrical box,single gang,rough in,junction")
                .cost(5.)
                .wall(12.),
            &[("body", "paint-blue")],
            "Single gang box with nail tabs, cable knockouts and device screws",
            |m| {
                let q = |i: f64, y: f64| -> Vec<P3> {
                    rect(-1.12 + i, 1.12 - i, i, 3.75 - i)
                        .iter()
                        .map(|p| at(p[0], y, p[1]))
                        .collect()
                };
                m.loft(
                    "body",
                    &[q(0., 0.), q(0., 2.75), q(0.1, 2.75), q(0.1, 0.12)],
                    false,
                );
                for z in [0.5, 3.25] {
                    m.block("body", [-1.5, -1.1], [0.8, 1.5], [z - 0.3, z + 0.3]);
                    bar6(m, "steel", at(-1.3, 1.1, z), at(1.7, 1.1, z), 0.06);
                }
                for z in [0.2, 3.55] {
                    m.tube("steel", &[at(0., 2.3, z), at(0., 2.8, z)], 0.12, 6);
                }
                for x in [-0.5, 0.5] {
                    m.block("black", [x - 0.3, x + 0.3], [0.4, 0.9], [3.7, 3.8]);
                }
            },
        ),
        "Furnishings (Interior)" => put(
            c,
            x_item(row, LIVING)
                .words("X18,furniture set,living room,sofa,table,rug")
                .cost(3200.)
                .island(),
            &[
                ("fabric", "fabric-gray"),
                ("rug", "fabric-cream"),
                ("top", "wood-oak"),
                ("frame", "wood-oak"),
                ("pillow", "fabric-mustard"),
            ],
            "Room starter group: sofa, chair, coffee table and rug",
            |m| {
                m.place(at(0., 14., 0.), 0., |m| {
                    pad(m, "rug", [-54., 54.], [0., 72.], [0., 0.4], 0.3)
                });
                m.place(at(0., 0., 0.4), 0., |m| {
                    sofa(
                        m,
                        &Sofa {
                            w: 80.,
                            n: 2,
                            back: Back::Cushions(2),
                            pillows: 2,
                            ..S
                        },
                    )
                });
                m.place(at(-6., 50., 0.4), 0., |m| {
                    table(
                        m,
                        &Table {
                            w: 42.,
                            d: 22.,
                            ..T
                        },
                    )
                });
                m.place(at(52., 56., 0.4), 1.9, |m| {
                    chair(
                        m,
                        &Chair {
                            rest: Rest::Barrel,
                            ..L
                        },
                    )
                });
            },
        ),
        "Concrete Ledge" => put(
            c,
            x_item(row, "Building Materials")
                .words("X18,concrete,ledge,foundation,brick ledge")
                .cost(260.),
            &[],
            "Eight foot stepped foundation ledge with a chamfered top",
            |m| {
                m.run(
                    "concrete",
                    &[
                        [0., 0.],
                        [13., 0.],
                        [13., 11.2],
                        [12.2, 12.],
                        [8., 12.],
                        [8., 24.],
                        [0., 24.],
                    ],
                    -48.,
                    48.,
                );
            },
        ),
        "DUNDO Floor Lamp" => put(
            c,
            lamp(120., at(0., 0., 57.)).island(),
            &[("metal", "metal-black"), ("shade", "furn-lampshade")],
            "Floor lamp with a drum shade on a slim round base",
            |m| {
                m.lathe("metal", [0., 0.], &[[5.6, 0.], [5.6, 0.7], [0.5, 1.2]], 20);
                bar6(m, "metal", at(0., 0., 1.), at(0., 0., 56.), 0.42);
                shade(m, [0., 0.], 51., 8., 8., 11.);
            },
        ),
        "HORUP Floor Lamp" => put(
            c,
            lamp(150., at(0., 14., 58.)).island(),
            &[("metal", "metal-brushed"), ("shade", "metal-white")],
            "Arched reading lamp with a metal cone shade",
            |m| {
                m.lathe("metal", [0., 0.], &[[5.2, 0.], [5.2, 0.9], [0.5, 1.3]], 20);
                m.tube(
                    "metal",
                    &curve(
                        &[
                            at(0., 0., 1.),
                            at(0., 0., 66.),
                            at(0., 14., 66.),
                            at(0., 14., 62.),
                        ],
                        9.,
                    ),
                    0.42,
                    8,
                );
                shade(m, [0., 14.], 56., 4.6, 1.4, 6.);
            },
        ),
        "KNAPPA Table Lamp" => put(
            c,
            lamp(60., at(0., 0., 8.)).raised(30.),
            &[("shade", "light-diffuser")],
            "Flower shaped lamp with layered petals",
            |m| {
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[3., 0.], [3., 0.4], [0.4, 0.8], [0.4, 5.]],
                    14,
                );
                m.ball("light", at(0., 0., 8.), 1.8);
                for (j, count) in [10, 9, 7].into_iter().enumerate() {
                    for i in 0..count {
                        let a = TAU * (i as f64 + 0.5 * j as f64) / count as f64;
                        leaf(
                            m,
                            "shade",
                            at(a.cos() * 1.2, a.sin() * 1.2, 4.4 + j as f64 * 1.8),
                            a,
                            0.35 + j as f64 * 0.42,
                            6.4 - j as f64 * 0.6,
                            4.,
                            OVAL,
                            -0.25,
                        );
                    }
                }
            },
        ),
        "ORGEL Floor Lamp" | "ORGEL Table Lamp" => {
            let floor = row.name.contains("Floor");
            let h = if floor { 46. } else { 16. };
            let it = lamp(if floor { 70. } else { 30. }, at(0., 0., h * 0.6));
            let it = if floor { it.island() } else { it.raised(30.) };
            put(
                c,
                it,
                &[("metal", "metal-brushed"), ("paper", "furn-lampshade")],
                "Square paper lantern in a slim wire frame",
                |m| {
                    let r = if floor { 5.5 } else { 4. };
                    m.block("metal", [-r - 0.3, r + 0.3], [-r - 0.3, r + 0.3], [0., 0.5]);
                    let foot = if floor { 5. } else { 1.6 };
                    for x in [-r, r] {
                        for y in [-r, r] {
                            m.block(
                                "metal",
                                [x - 0.18, x + 0.18],
                                [y - 0.18, y + 0.18],
                                [0.4, h],
                            );
                        }
                    }
                    let folds = if floor { 10 } else { 4 };
                    let q = |k: f64, z: f64| lift(&rect(-r * k, r * k, -r * k, r * k), z);
                    let mut rings = Vec::new();
                    for i in 0..=folds {
                        let z = lerp(foot, h - 0.4, i as f64 / folds as f64);
                        rings.push(q(0.93, z));
                        if i < folds {
                            rings.push(q(0.86, z + (h - 0.4 - foot) * 0.5 / folds as f64));
                        }
                    }
                    m.loft("paper", &rings, false);
                },
            )
        }
        "ESSPRESSIVO Desk Lamp" => put(
            c,
            lamp(45., at(0., 11., 14.)).raised(30.),
            &[("metal", "metal-chrome"), ("shade", "metal-black")],
            "Jointed desk lamp with a cone shade",
            |m| {
                m.lathe("metal", [0., 0.], &[[3.4, 0.], [3.4, 0.8], [0.7, 1.4]], 18);
                for x in [-0.5, 0.5] {
                    bar6(m, "metal", at(x, 0., 1.2), at(x, -4.4, 11.), 0.18);
                    bar6(m, "metal", at(x, -4.4, 11.), at(x, 7., 18.), 0.18);
                }
                for p in [at(0., -4.4, 11.), at(0., 7., 18.)] {
                    m.tube(
                        "shade",
                        &[at(-0.9, p[1], p[2]), at(0.9, p[1], p[2])],
                        0.6,
                        10,
                    );
                }
                m.tilt(at(0., 7.6, 18.), 0.5, |m| {
                    shade(m, [0., 1.], -5.6, 3., 1., 5.2)
                });
            },
        ),
        "Rabs Curtan Rod Half" => put(
            c,
            drape(40.).wall(84.),
            &[("metal", "metal-brass")],
            "Half length rod with one finial, one bracket and an open joining end",
            |m| {
                m.rod("metal", at(-24., 3.4, 2.), at(23.4, 3.4, 2.), 0.5);
                m.tube("accent", &[at(23.3, 3.4, 2.), at(26., 3.4, 2.)], 0.38, 10);
                m.ball("metal", at(-25., 3.4, 2.), 1.4);
                bracket(m, -19., 2., 3.4, 0);
                ring_set(m, -16., 20., 7);
            },
        ),
        "Rabs Curtain Rod Wrought Iron" => put(
            c,
            drape(95.).wall(84.),
            &[("metal", "metal-iron")],
            "Seven foot iron rod with scroll finials and twisted brackets",
            |m| {
                m.rod("metal", at(-40., 3.6, 4.), at(40., 3.6, 4.), 0.55);
                for s in [-1., 1.] {
                    let scroll: Vec<P3> = (0..=14)
                        .map(|i| {
                            let t = i as f64 / 14.;
                            let a = -FRAC_PI_2 + t * TAU * 1.4;
                            let r = 2.8 * (1. - 0.72 * t);
                            at(s * (40. + r * a.cos() * 1.0), 3.6, 6.8 + r * a.sin())
                        })
                        .collect();
                    m.tube("metal", &scroll, 0.36, 6);
                    m.block(
                        "metal",
                        [s * 34. - 0.9, s * 34. + 0.9],
                        [0., 0.35],
                        [0., 7.],
                    );
                    m.tube(
                        "metal",
                        &curve(
                            &[
                                at(s * 34., 0.3, 1.),
                                at(s * 34., 2.4, 0.8),
                                at(s * 34., 3.6, 3.5),
                            ],
                            1.2,
                        ),
                        0.32,
                        6,
                    );
                }
                ring_set(m, -30., 30., 10);
            },
        ),
        "Tied Curtain 1" => put(
            c,
            drape(110.).wall(0.),
            &[("curtain", "fabric-linen"), ("accent", "fabric-beige")],
            "Single 84 in panel drawn in by a tie back",
            |m| {
                let n = 14;
                let ring = |a: f64, b: f64, depth: f64, z: f64| -> Vec<P3> {
                    let edge = |s: f64| {
                        (0..=n * 2).map(move |i| {
                            let u = i as f64 / (n * 2) as f64;
                            at(
                                lerp(a, b, u),
                                3. + depth * (i as f64 * FRAC_PI_2).sin() + s * 0.12,
                                z,
                            )
                        })
                    };
                    edge(-1.)
                        .chain(edge(1.).collect::<Vec<_>>().into_iter().rev())
                        .collect()
                };
                m.loft(
                    "curtain",
                    &[
                        ring(-13., 9., 1.2, 0.),
                        ring(-13., 0., 1.2, 22.),
                        ring(-13., -6., 1.2, 34.),
                        ring(-13., 4., 1.1, 48.),
                        ring(-13., 19., 0.9, 68.),
                        ring(-13., 24., 0.7, 84.),
                    ],
                    false,
                );
                m.hoop("accent", &curve_ring(-9.6, 3., 4.4, 2., 34.), 0.7, 6);
                m.rod("metal", at(-16., 3., 85.), at(27., 3., 85.), 0.5);
                for x in [-16.6, 27.6] {
                    m.ball("metal", at(x, 3., 85.), 1.1);
                }
            },
        ),
        "Easel 2" => put(
            c,
            small(90.).raised(0.).island(),
            &[("frame", "wood-maple")],
            "Three leg studio easel, empty",
            |m| easel(m, 66.),
        ),
        "Rabs Easel With Art" => put(
            c,
            small(160.).raised(0.).island(),
            &[("frame", "wood-walnut"), ("canvas", "paint-ivory")],
            "Three leg easel holding a canvas with a new abstract study",
            |m| {
                easel(m, 64.);
                m.tilt(at(0., 17.6, 26.2), -0.225, |m| {
                picture(m, 24., 30., Frm::Canvas, "r 50 18 100 36 sage d 38 58 20 24 terra d 64 48 14 18 mustard k 20 86 78 78 navy");
            });
            },
        ),
        "Grand Piano" => put(
            c,
            x_item(row, LIVING)
                .words("X18,piano,grand piano,music,instrument")
                .cost(24000.)
                .island(),
            &[
                ("body", "furn-piano-black"),
                ("frame", "furn-piano-black"),
                ("fabric", "leather-black"),
            ],
            "Six foot grand with a propped lid, keyboard, lyre and bench",
            |m| {
                // The keyboard faces the room and the curved tail runs to the wall.
                let q: Vec<P2> = vec![
                    [-29., 60.],
                    [-29., 6.],
                    [-26., 1.5],
                    [-20., 0.],
                    [-12., 2.],
                    [-5., 9.],
                    [2., 19.],
                    [12., 28.],
                    [23., 33.],
                    [29., 40.],
                    [29., 60.],
                ];
                m.prism("body", &q, 26., 38.);
                let lid: Vec<P2> = q
                    .iter()
                    .map(|p| [p[0] * 0.99 + 29., p[1].min(48.)])
                    .collect();
                // Hinge on the straight side, open toward the curve.
                let (s, k) = 0.62f64.sin_cos();
                m.within(
                    Frame {
                        m: [[k, 0., -s], [0., 1., 0.], [s, 0., k]],
                        o: at(-29., 0., 38.4),
                    },
                    |m| m.prism("body", &lid, 0., 0.9),
                );
                bar6(m, "body", at(16., 38., 38.), at(13., 38., 68.), 0.4);
                m.block("knob", [-26., 20.], [34., 46.], [37.9, 38.15]);
                m.block("body", [-29., 29.], [59.5, 67.], [25., 28.]);
                for x in [[-29., -25.], [25., 29.]] {
                    m.block("body", x, [59.5, 67.], [27.9, 32.]);
                }
                m.block("dish", [-25., 25.], [60.4, 66.4], [27.9, 29.]);
                for i in 0..35 {
                    if matches!(i % 7, 2 | 6) {
                        continue;
                    }
                    let x = lerp(-24.2, 24.2, (i as f64 + 1.) / 36.);
                    m.block("black", [x - 0.28, x + 0.28], [60.4, 64.2], [28.9, 29.5]);
                }
                for (x, y) in [(-24., 54.), (24., 54.), (-20., 8.)] {
                    m.lathe(
                        "body",
                        [x, y],
                        &[[1., 2.2], [1.6, 6.], [2.8, 20.], [3., 26.1]],
                        8,
                    );
                    m.lathe("knob", [x, y], &[[0.9, 0.], [1.2, 1.], [0.8, 2.3]], 10);
                }
                m.block("body", [-3., 3.], [50., 52.], [3., 26.1]);
                for x in [-1.8, 0., 1.8] {
                    m.pipe(
                        "knob",
                        &[at(x, 51., 2.6), at(x, 56., 2.)],
                        |i| [0.35, 0.6][i],
                        6,
                        false,
                    );
                }
                m.place(at(0., 74., 0.), 0., |m| {
                    pad(m, "fabric", [-15., 15.], [0., 13.], [17., 20.], 1.);
                    legs(m, Leg::Taper, [-15., 15.], [0., 13.], 17.2);
                });
            },
        ),
        "Rabs Cat Tree" => put(
            c,
            small(130.).raised(0.).island(),
            &[("fabric", "carpet-beige"), ("wicker", "wood-ash")],
            "Three level cat tree with a hut, perches and scratching posts",
            |m| {
                pad(m, "fabric", [-14., 14.], [0., 20.], [0., 2.], 1.);
                for (x, y, z0, z1) in [(-9., 5., 2., 58.), (9., 5., 2., 38.), (6., 15., 2., 22.)] {
                    m.lathe("wicker", [x, y], &[[1.9, z0 - 0.1], [1.9, z1]], 12);
                    for i in 0..5 {
                        let z = lerp(z0 + 2., z1 - 2., i as f64 / 4.);
                        m.lathe(
                            "wicker",
                            [x, y],
                            &[[1.9, z - 0.3], [2.15, z], [1.9, z + 0.3]],
                            12,
                        );
                    }
                }
                pad(m, "fabric", [-14., 13.], [0., 19.], [22., 24.], 1.);
                pad(m, "fabric", [-13., 1.], [2., 16.], [24., 36.], 2.);
                m.tube(
                    "black",
                    &[at(-6., 15.6, 29.6), at(-6., 16.1, 29.6)],
                    3.6,
                    16,
                );
                pad(m, "fabric", [0., 14.], [0., 12.], [38., 40.], 1.);
                m.lathe(
                    "fabric",
                    [-9., 6.],
                    &[[7., 57.8], [8.4, 58.6], [8.4, 61.4], [7., 61.8], [6., 59.6]],
                    16,
                );
                bar6(m, "wicker", at(10., 11.4, 38.2), at(10., 11.4, 31.), 0.1);
                m.ball("accent", at(10., 11.4, 30.2), 1.1);
            },
        ),
        "RABS PIZZA" => put(
            c,
            small(18.).raised(36.),
            &[
                ("fill", "paint-butter"),
                ("crust", "wood-oak"),
                ("sauce", "paint-red"),
            ],
            "Fourteen inch pizza on a wood peel with one slice pulled out",
            |m| {
                m.lathe(
                    "board",
                    [0., 0.],
                    &[[8., 0.], [8.2, 0.2], [8.2, 0.6], [8., 0.7]],
                    24,
                );
                m.block("board", [-1.2, 1.2], [8., 15.], [0.05, 0.65]);
                let mut slice = |m: &mut Mesh, a0: f64, a1: f64, o: P2, n: usize| {
                    let arc = |r: f64| {
                        (0..=n)
                            .map(move |i| (lerp(a0, a1, i as f64 / n as f64), r))
                            .map(move |(a, r)| [o[0] + r * a.cos(), o[1] + r * a.sin()])
                    };
                    let wedge = |r: f64| -> Vec<P2> { std::iter::once(o).chain(arc(r)).collect() };
                    m.prism("crust", &wedge(6.7), 0.7, 0.95);
                    m.prism("sauce", &wedge(6.2), 0.9, 1.05);
                    m.prism("fill", &wedge(5.9), 1., 1.15);
                    m.prism("crust", &strip(o, 6.1, 7., a0, a1, n), 0.75, 1.4);
                };
                slice(m, 0.4 + TAU / 8., 0.4 + TAU, [0., 0.], 21);
                slice(m, 0.4, 0.4 + TAU / 8., [1.6, 1.3], 3);
                for i in 0..14 {
                    let a = 0.4 + TAU / 8. + 0.3 + (TAU * 7. / 8. - 0.6) * i as f64 / 13.;
                    let r = [4.8, 2.6, 3.9][i % 3];
                    m.lathe(
                        "sauce",
                        [r * a.cos(), r * a.sin()],
                        &[[0.72, 1.1], [0.72, 1.24], [0.5, 1.28]],
                        10,
                    );
                }
            },
        ),
        "Magazines" => put(
            c,
            small(20.),
            &[
                ("cover", "paint-coral"),
                ("cover2", "paint-aqua"),
                ("cover3", "paint-mustard"),
            ],
            "Fanned pile of five magazines",
            |m| {
                for i in 0..5 {
                    let z = i as f64 * 0.24;
                    let slot = ["cover", "cover2", "cover3"][i % 3];
                    m.place(at(0., 0., z), -0.36 + i as f64 * 0.19, |m| {
                        m.block("pages", [-4.1, 4.15], [-5.3, 5.3], [0.03, 0.21]);
                        m.block(slot, [-4.2, 4.2], [-5.4, 5.4], [0.2, 0.24]);
                        m.block("paint-white", [-3.4, 3.4], [-4.8, -3.4], [0.23, 0.27]);
                    });
                }
            },
        ),
        "Candlestick" => put(
            c,
            small(35.),
            &[("metal", "metal-brass")],
            "Turned metal candlestick with a taper candle",
            |m| {
                turned(
                    m,
                    "metal",
                    [0., 0.],
                    &[
                        [2.2, 0.],
                        [2.3, 0.3],
                        [1., 0.8],
                        [0.5, 1.4],
                        [0.9, 2.6],
                        [0.4, 3.6],
                        [0.45, 7.],
                        [1.2, 7.6],
                        [1.2, 7.8],
                        [0.6, 8.6],
                    ],
                );
                m.pipe(
                    "wax",
                    &[at(0., 0., 8.2), at(0., 0., 17.)],
                    |i| [0.42, 0.28][i],
                    10,
                    false,
                );
                bar6(m, "black", at(0., 0., 16.9), at(0., 0., 17.5), 0.05);
            },
        ),
        "Tealight in Holder" => put(
            c,
            small(12.),
            &[("jar", "glass-frosted")],
            "Tealight in a small frosted cup",
            |m| {
                vessel(
                    m,
                    "jar",
                    [0., 0.],
                    0.,
                    &[[1.2, 0.], [1.4, 0.2], [1.6, 2.4]],
                    0.16,
                );
                m.lathe("steel", [0., 0.], &[[0.76, 0.18], [0.78, 0.75]], 14);
                m.lathe("wax", [0., 0.], &[[0.7, 0.7], [0.7, 0.8]], 14);
                bar6(m, "black", at(0., 0., 0.78), at(0., 0., 1.1), 0.04);
            },
        ),
        "Clock Small" => put(
            c,
            small(30.),
            &[("frame", "metal-brass"), ("dish", "paint-ivory")],
            "Round desk clock with hour marks, two hands and bell feet",
            |m| {
                let ring = |r: f64, y: f64| -> Vec<P3> {
                    circle(0., 2.7, r, 24)
                        .iter()
                        .map(|p| at(p[0], y, p[1]))
                        .collect()
                };
                m.loft(
                    "frame",
                    &[
                        ring(2.1, -0.8),
                        ring(2.3, -0.6),
                        ring(2.3, 0.7),
                        ring(2.1, 0.8),
                        ring(2., 0.6),
                        ring(2., -0.6),
                    ],
                    true,
                );
                m.loft("dish", &[ring(2.05, -0.65), ring(2.05, 0.45)], false);
                for i in 0..12 {
                    let (s, k) = (TAU * i as f64 / 12.).sin_cos();
                    m.tube(
                        "black",
                        &[
                            at(k * 1.6, 0.4, 2.7 + s * 1.6),
                            at(k * 1.6, 0.52, 2.7 + s * 1.6),
                        ],
                        if i % 3 == 0 { 0.13 } else { 0.07 },
                        6,
                    );
                }
                bar6(m, "black", at(0., 0.55, 2.7), at(-0.7, 0.55, 3.4), 0.07);
                bar6(m, "black", at(0., 0.6, 2.7), at(0.9, 0.6, 3.7), 0.05);
                for x in [-1.3, 1.3] {
                    bar6(m, "frame", at(x, 0., 1.), at(x * 1.25, 0., 0.05), 0.2);
                }
            },
        ),
        "Apothecary Jar Breadsticks" => put(
            c,
            small(40.),
            &[("stick", "paint-butter")],
            "Footed glass jar with a domed lid, filled with breadsticks",
            |m| {
                turned(
                    m,
                    "jar",
                    [0., 0.],
                    &[[2., 0.], [2.1, 0.2], [0.6, 0.8], [0.6, 1.4], [2., 2.]],
                );
                vessel(
                    m,
                    "jar",
                    [0., 0.],
                    1.9,
                    &[[1.9, 0.], [2.3, 0.6], [2.3, 9.4]],
                    0.14,
                );
                turned(
                    m,
                    "jar",
                    [0., 0.],
                    &[
                        [2.4, 11.3],
                        [2.4, 11.6],
                        [1.6, 12.6],
                        [0.3, 13.],
                        [0.6, 13.6],
                        [0.3, 14.1],
                    ],
                );
                for i in 0..11 {
                    let a = i as f64 * 2.4;
                    let r = 1.55 * ((i as f64 + 0.4) / 11.).sqrt();
                    let (x, y) = (r * a.cos(), r * a.sin());
                    m.pipe(
                        "stick",
                        &[
                            at(x, y, 2.2),
                            at(x * 1.1, y * 1.1, 6.),
                            at(x * 1.15, y * 1.15, 9.6 + (i % 4) as f64 * 0.35),
                        ],
                        |i| [0.26, 0.34, 0.24][i],
                        6,
                        false,
                    );
                }
            },
        ),
        "Box 4\"" | "Box 6\"" | "Box 7\"" => {
            let (w, d, h, fin) = match row.name {
                "Box 4\"" => (4., 4., 3., "wood-walnut"),
                "Box 6\"" => (6., 4.5, 3.4, "leather-cognac"),
                _ => (7., 5., 4., "wood-ebony"),
            };
            put(
                c,
                small(6. * w),
                &[("body", fin), ("knob", "metal-brass")],
                "Lidded keepsake box named by its width",
                |m| {
                    let a = w * 0.5;
                    m.block("body", [-a, a], [0., d], [0., h * 0.66]);
                    m.block(
                        "knob",
                        [-a - 0.02, a + 0.02],
                        [-0.02, d + 0.02],
                        [h * 0.64, h * 0.69],
                    );
                    m.soft("body", [-a, a], [0., d], [h * 0.68, h], 0.3);
                    match w as usize {
                        4 => m.ball("knob", at(0., d * 0.5, h + 0.3), 0.45),
                        6 => {
                            m.block(
                                "knob",
                                [-0.5, 0.5],
                                [d - 0.05, d + 0.15],
                                [h * 0.5, h * 0.84],
                            );
                            for s in [-1., 1.] {
                                m.block(
                                    "knob",
                                    [s * a * 0.7 - 0.15, s * a * 0.7 + 0.15],
                                    [-0.03, d + 0.03],
                                    [0.05, h + 0.02],
                                );
                            }
                        }
                        _ => {
                            for s in [-1., 1.] {
                                m.tube(
                                    "knob",
                                    &curve(
                                        &[
                                            at(s * a, d * 0.32, h * 0.4),
                                            at(s * (a + 0.7), d * 0.32, h * 0.34),
                                            at(s * (a + 0.7), d * 0.68, h * 0.34),
                                            at(s * a, d * 0.68, h * 0.4),
                                        ],
                                        0.4,
                                    ),
                                    0.13,
                                    5,
                                );
                            }
                            m.block(
                                "dish",
                                [-a * 0.7, a * 0.7],
                                [d * 0.2, d * 0.8],
                                [h - 0.05, h + 0.06],
                            );
                        }
                    }
                },
            )
        }
        "TEEPEE" => put(
            c,
            x_item(row, BEDROOM)
                .words("X18,teepee,play tent,kids,playroom")
                .cost(120.)
                .island(),
            &[("fabric", "fabric-cream"), ("frame", "wood-pine")],
            "Kids play tent with five poles and an open front",
            |m| {
                let c = [0., 24.];
                let corner = |i: usize, k: f64, z: f64| {
                    let (s, e) = (FRAC_PI_2 + TAU * (i as f64 + 0.5) / 5.).sin_cos();
                    at(c[0] + 24. * k * e, c[1] + 24. * k * s, z)
                };
                for i in 0..5 {
                    bar6(m, "frame", corner(i, 1., 0.5), corner(i, -0.2, 74.), 0.65);
                }
                // The panel between the last and first poles stays open.
                for i in 0..4 {
                    sheet(m, "fabric", 1, 1, |u, v| {
                        let (p, q) = (
                            corner(i, 0.985 - 0.78 * v, 1. + 60. * v),
                            corner(i + 1, 0.985 - 0.78 * v, 1. + 60. * v),
                        );
                        let o: P3 = std::array::from_fn(|k| lerp(p[k], q[k], u));
                        let i = at(
                            c[0] + (o[0] - c[0]) * 0.96,
                            c[1] + (o[1] - c[1]) * 0.96,
                            o[2],
                        );
                        (o, i)
                    });
                }
                for (a, b) in [(4, 0.3), (0, -0.3)] {
                    // Flaps folded back beside the opening.
                    let (p, r) = (corner(a, 0.98, 1.), corner(a, 0.3, 54.));
                    let q = at(p[0] + b * 18., p[1] + 1.5, 1.);
                    let back = |v: P3| at(v[0], v[1] - 0.5, v[2]);
                    m.solid(
                        "fabric",
                        &[p, q, r, back(p), back(q), back(r)],
                        &[
                            [0, 1, 2],
                            [3, 5, 4],
                            [0, 3, 4],
                            [0, 4, 1],
                            [1, 4, 5],
                            [1, 5, 2],
                            [2, 5, 3],
                            [2, 3, 0],
                        ],
                    );
                }
                m.hoop("accent", &loop_path(&circle(0., 24., 3.4, 10), 62.), 0.6, 5);
            },
        ),
        "Rabs Bookend" => put(
            c,
            small(28.),
            &[("frame", "metal-black")],
            "Pair of L shaped bookends with a cut out arch",
            |m| {
                for s in [-1., 1.] {
                    m.block("frame", ord([s * 5., s * 9.6]), [0., 5.], [0., 0.12]);
                    let mut q = vec![[0., 0.], [1.2, 0.], [1.2, 3.4]];
                    q.extend((1..6).map(|i| {
                        let (v, k) = (PI - PI * i as f64 / 6.).sin_cos();
                        [2.5 + 1.3 * k, 3.4 + 1.3 * v]
                    }));
                    q.extend([
                        [3.8, 3.4],
                        [3.8, 0.],
                        [5., 0.],
                        [5., 5.4],
                        [3.6, 6.8],
                        [1.4, 6.8],
                        [0., 5.4],
                    ]);
                    let x = [s * 5., s * 5.2];
                    let [x0, x1] = ord(x);
                    m.run("frame", &q, x0, x1);
                }
            },
        ),
        _ => return false,
    }
    true
}
fn ring_set(m: &mut Mesh, a: f64, b: f64, n: usize) {
    for i in 0..n {
        let x = lerp(a, b, i as f64 / (n - 1) as f64);
        let y = if a < -20. { 3.6 } else { 3.4 };
        let z = if a < -20. { 4. } else { 2. };
        let ring: Vec<P3> = circle(y, z - 0.35, 1., 10)
            .iter()
            .map(|p| at(x, p[0], p[1]))
            .collect();
        m.hoop("metal", &ring, 0.12, 4);
    }
}
fn curve_ring(x: f64, y: f64, a: f64, b: f64, z: f64) -> Vec<P3> {
    circle(0., 0., 1., 14)
        .iter()
        .map(|p| at(x + p[0] * a, y + p[1] * b, z))
        .collect()
}
