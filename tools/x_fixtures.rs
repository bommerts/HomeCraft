//! Indexed fixtures: plumbing, appliances, fireplaces, connectors, registers,
//! potted plants and the small parts used to build other models.
//!
//! These are original dimensional studies. Sizes come from the public name
//! where it states them, and are typical for the product type otherwise. They
//! are not manufacturer drawings: check a data sheet before ordering or
//! framing. Entries marked as sinks show their recess, but do not cut a host
//! wall, cabinet or counter.
use super::*;

const VALVES: &str = "Plumbing/Bath/Shower and Tub Parts";
const KITCHEN: &str = "Plumbing/Kitchen";
const COOKING: &str = "Appliances/Kitchen";
const LAUNDRY: &str = "Appliances/Laundry";
const HVAC: &str = "Mechanical/HVAC";
const PIPES: &str = "Mechanical/Plumbing";
const FRAMING: &str = "Structure/Connectors";
const PARTS_3D: &str = "Structure/Building Details";
const POTTED: &str = "Decor/Plants";

/// Finishes for part names that the shared table does not have.
const EXTRA: &[(&str, &str)] = &[
    ("steel", "metal-stainless"),
    ("galv", "metal-galvanized"),
    ("hole", "rubber-black"),
    ("case", "plastic-white"),
    ("window", "glass-tinted"),
    ("display", "fx-display"),
    ("tile", "tile-gray-24"),
    ("pot", "ceramic-white"),
    ("soil", "dirt"),
    ("leaf", "foliage-green"),
    ("stem", "bark-brown"),
    ("foam", "rigid-foam"),
    ("board", "drywall"),
    ("stud", "lumber-spf"),
    ("upholstery", "fabric-gray"),
    ("leather", "leather-cognac"),
    ("skin", "paint-peach"),
    ("hair", "wood-walnut"),
    ("shirt", "fabric-blue"),
    ("pants", "fabric-charcoal"),
    ("shoe", "leather-black"),
    ("cover", "fabric-beige"),
    ("pages", "furn-book-pages"),
    ("picture", "furn-art-landscape"),
    ("blind", "fabric-linen"),
    ("bulb", "light-bulb"),
    ("bottle", "fx-bottle"),
    ("copper", "metal-copper"),
    ("hot", "paint-red"),
    ("cold", "paint-blue"),
    ("bloom", "flower-red"),
    ("plywood", "osb"),
];

/// Adds one model with the finishes it really uses.
fn put(c: &mut Catalog<'_>, mut it: Item, draw: impl Fn(&mut Mesh)) {
    let mut m = Mesh::new();
    draw(&mut m);
    it.finishes.retain(|f| m.slots.contains(&f.0));
    for f in EXTRA {
        if m.slots.contains(&f.0) && !it.finishes.iter().any(|old| old.0 == f.0) {
            it.finishes.push(*f);
        }
    }
    if it.category.starts_with("Appliances") {
        it.kind = "Appliance";
        it.layer = "fixtures";
    } else if it.category.starts_with("Mechanical") {
        it.layer = "fixtures";
    }
    c.add(it, |m| draw(m));
}

pub(super) fn add(c: &mut Catalog<'_>, row: Row) {
    let f = row.folder;
    if f.contains("SIMPSON") {
        connector(c, row);
    } else if f.contains("Potted Plants") {
        potted(c, row);
    } else if f.starts_with("Fireplace") {
        hearth(c, row);
    } else if f.starts_with("MEP") || f.contains("/MM SYMBOLS") || f.contains("/MM UTILITY") {
        services(c, row);
    } else if f.starts_with("Bath") || row.name.starts_with("K-8189") {
        bath(c, row);
    } else if f.contains("Hoods Folder") {
        hoods(c, row);
    } else if f.contains("Sinks-Kitchen")
        || f.contains("Sinks with Faucet")
        || f.contains("Faucets-Kitchen")
    {
        kitchen_sinks(c, row);
    } else if f.starts_with("Kitchen") {
        kitchen(c, row);
    } else if f.contains("aundry") {
        laundry(c, row);
    } else {
        parts(c, row);
    }
}
fn unknown(row: Row) -> ! {
    panic!("No fixture design for {} in {}", row.name, row.folder)
}

// Shared shapes

/// Small fastener or hole, with few faces.
fn dot6(m: &mut Mesh, slot: &'static str, a: P3, b: P3, r: f64) {
    m.tube(slot, &[a, b], r, 6);
}
/// Disc with only as many sides as its size needs.
fn coin(m: &mut Mesh, slot: &'static str, a: P3, b: P3, r: f64) {
    let n = if r < 1.5 {
        10
    } else if r < 2.5 {
        14
    } else {
        20
    };
    m.tube(slot, &[a, b], r, n);
}
/// Square rail with four mitred looking bars. A closed pipe needs more points
/// than this to keep its section from folding at the corners.
fn rail(m: &mut Mesh, slot: &'static str, x: P2, y: P2, z: f64, r: f64) {
    for y in y {
        m.tube(slot, &[at(x[0] - r, y, z), at(x[1] + r, y, z)], r, 6);
    }
    for x in x {
        m.tube(slot, &[at(x, y[0], z), at(x, y[1], z)], r, 6);
    }
}
fn scaled(m: &mut Mesh, s: P3, draw: impl FnOnce(&mut Mesh)) {
    let f = Frame {
        m: [[s[0], 0., 0.], [0., s[1], 0.], [0., 0., s[2]]],
        o: [0.; 3],
    };
    m.within(f, draw);
}
/// Horizontal or upright bar handle in front of a panel at `y`.
fn pull(m: &mut Mesh, a: P2, b: P2, y: f64) {
    let r = 0.32;
    m.rod(
        "accent",
        at(a[0], y + 1.5, a[1]),
        at(b[0], y + 1.5, b[1]),
        r,
    );
    for t in [0.08, 0.92] {
        let (x, z) = (lerp(a[0], b[0], t), lerp(a[1], b[1], t));
        dot6(m, "accent", at(x, y - 0.05, z), at(x, y + 1.5, z), r * 0.8);
    }
}
fn frame(m: &mut Mesh, slot: &'static str, x: P2, z: P2, w: f64, y: P2) {
    let q = |k: f64| rect(x[0] + k, x[1] - k, z[0] + k, z[1] - k);
    m.border(slot, &q(0.), &q(w), y[0], y[1]);
}
fn knobs(m: &mut Mesh, n: usize, half: f64, y: f64, z: f64) {
    for i in 0..n {
        let x = if n > 1 {
            lerp(-half, half, i as f64 / (n - 1) as f64)
        } else {
            0.
        };
        m.tube("accent", &[at(x, y - 0.05, z), at(x, y + 1.1, z)], 0.8, 10);
    }
}
/// Open bowl: an outer box or oval, a rim and a rounded well.
fn bowl(m: &mut Mesh, slot: &'static str, x: P2, y: P2, z: P2, wall: f64, e: P2) {
    let c = [(x[0] + x[1]) * 0.5, (y[0] + y[1]) * 0.5];
    let (a, b) = ((x[1] - x[0]) * 0.5, (y[1] - y[0]) * 0.5);
    let q = rays(a, b, if e[1] < 12. { 3 } else { 2 });
    let r = |k: f64, e: f64, h: f64| lift(&oval(&q, c, a - k, b - k, e), h);
    let least = a.min(b);
    let h = z[1] - z[0];
    m.loft(
        slot,
        &[
            r(least * 0.06, e[0], z[0]),
            r(0., e[0], z[0] + h * 0.2),
            r(0., e[0], z[1]),
            r(wall, e[1], z[1]),
            r(wall + 0.15, e[1], z[1] - h * 0.12),
            r(wall + least * 0.12, e[1], z[0] + h * 0.22),
            r(wall + least * 0.3, e[1], z[0] + h * 0.1),
        ],
        false,
    );
    let d = z[0] + h * 0.1;
    coin(
        m,
        "metal",
        at(c[0], c[1], d - 0.04),
        at(c[0], c[1], d + 0.12),
        (least * 0.25).min(1.7),
    );
    m.mark(
        &oval(&rays(a, b, 3), c, a - wall, b - wall, e[1]),
        true,
        false,
    );
}
fn legs(m: &mut Mesh, slot: &'static str, x: f64, y: P2, h: f64, r: f64, splay: f64) {
    for k in [-1., 1.] {
        for (y, s) in [(y[0], -1.), (y[1], 1.)] {
            m.tube(
                slot,
                &[at(k * (x + splay), y + s * splay, 0.), at(k * x, y, h)],
                r,
                8,
            );
        }
    }
}
/// Flexible hose or cord through a few points.
fn hose(m: &mut Mesh, slot: &'static str, q: &[P3], r: f64) {
    m.tube(slot, &bend(q, 3.), r, 6);
}
/// One oval chain link standing in the x/z plane.
fn link(m: &mut Mesh, c: P3, w: f64, h: f64, r: f64, side: bool, n: usize) {
    let (a, b) = (w * 0.5 - r, h * 0.5 - r);
    let q: Vec<P3> = (0..n)
        .map(|i| {
            let (s, k) = (TAU * i as f64 / n as f64).sin_cos();
            let x = a * k;
            let z = a * s + (b - a) * if s.abs() < 1e-9 { 0. } else { s.signum() };
            if side {
                at(c[0], c[1] + x, c[2] + z)
            } else {
                at(c[0] + x, c[1], c[2] + z)
            }
        })
        .collect();
    m.hoop("metal", &q, r, if n > 8 { 6 } else { 4 });
}
fn chain(m: &mut Mesh, a: P3, b: P3, n: usize, sag: f64) {
    for i in 0..n {
        let t = (i as f64 + 0.5) / n as f64;
        let z = lerp(a[2], b[2], t) - sag * 4. * t * (1. - t);
        let c = at(lerp(a[0], b[0], t), lerp(a[1], b[1], t), z);
        if sag == 0. {
            link(m, c, 1.2, 2.2, 0.14, i % 2 == 1, 8);
        } else {
            // Links of a swag follow the slope of the curve.
            let d = unit(at(b[0] - a[0], 0., b[2] - a[2] - sag * 4. * (1. - 2. * t)));
            let f = Frame {
                m: [[-d[2], 0., d[0]], [0., 1., 0.], [d[0], 0., d[2]]],
                o: c,
            };
            m.within(f, |m| link(m, [0.; 3], 1.2, 2.2, 0.14, i % 2 == 1, 8));
        }
    }
}

// Bath

/// Tub with a square rim. Kind: 0 rim only, 1 alcove apron, 2 beveled apron
/// with air jets.
fn tub(m: &mut Mesh, w: f64, d: f64, h: f64, e: f64, kind: usize) {
    let (a, b) = (w * 0.5, d * 0.5);
    let y0 = if kind == 0 { -b } else { -b + 0.4 };
    box_tub(
        m,
        "tub",
        [-a, a],
        [y0 - 0.4, b - 0.4],
        h,
        ([0., 0.], [a - 3.6, b - 3.2], e),
        0.,
    );
    if kind > 0 {
        apron(m, w, b - 0.4, h, if kind == 1 { 3 } else { 1 });
    }
    if kind == 2 {
        for i in 0..6 {
            for s in [-1., 1.] {
                let x = lerp(-a + 14., a - 14., i as f64 / 5.);
                let y = s * (b - 5.2);
                dot6(
                    m,
                    "metal",
                    at(x, y, h * 0.5),
                    at(x, y - s * 1.4, h * 0.5),
                    0.6,
                );
            }
        }
        coin(
            m,
            "metal",
            at(a - 6., -b + 1.8, h - 0.1),
            at(a - 6., -b + 1.8, h + 0.3),
            0.8,
        );
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Plate {
    Round(f64),
    Square(f64),
    Tall(f64, f64),
    Stepped(f64, f64),
}
/// Valve trim on a wall. Each handle is a height and a style.
fn trim(m: &mut Mesh, plate: Plate, handles: &[(f64, usize)]) {
    let y = match plate {
        Plate::Round(r) => {
            coin(m, "metal", at(0., 0., 0.), at(0., 0.3, 0.), r);
            coin(m, "metal", at(0., 0.25, 0.), at(0., 0.5, 0.), r * 0.82);
            0.5
        }
        Plate::Square(r) => {
            m.face("metal", &rounded(-r, r, -r, r, r * 0.25, 4), 0., 0.35);
            0.35
        }
        Plate::Tall(w, h) => {
            m.face(
                "metal",
                &rounded(-w * 0.5, w * 0.5, -h * 0.5, h * 0.5, w * 0.12, 4),
                0.,
                0.35,
            );
            0.35
        }
        Plate::Stepped(w, h) => {
            for (i, k) in [0., 0.35, 0.8].into_iter().enumerate() {
                let q = oval(&rays(w, h, 5), [0., 0.], w * 0.5 - k, h * 0.5 - k, 2.6);
                m.face("metal", &q, i as f64 * 0.2, 0.25 + i as f64 * 0.2);
            }
            0.65
        }
    };
    for &(z, style) in handles {
        let hub = if style == 1 { 0.65 } else { 1. };
        m.tube("metal", &[at(0., y - 0.1, z), at(0., y + 1.7, z)], hub, 14);
        match style {
            // Plain lever.
            0 => m.tube(
                "metal",
                &[at(0., y + 1.4, z), at(1.2, y + 1.8, z - 2.9)],
                0.32,
                8,
            ),
            // Cross handle.
            1 => {
                for (u, v) in [(1., 0.), (0., 1.)] {
                    let p = |s: f64| at(s * u * 1.6, y + 1.8, z + s * v * 1.6);
                    m.tube("metal", &[p(-1.), p(1.)], 0.27, 8);
                }
            }
            // Ribbed drum with a slim pin.
            2 => {
                for i in 0..10 {
                    let (s, k) = (TAU * i as f64 / 10.).sin_cos();
                    let p = |y: f64| at(k * 1.02, y, z + s * 1.02);
                    dot6(m, "accent", p(y + 0.2), p(y + 1.6), 0.12);
                }
                m.tube(
                    "metal",
                    &[at(0., y + 1.2, z), at(0., y + 1.5, z + 2.8)],
                    0.2,
                    8,
                );
            }
            // Sculpted lever with a changing section.
            3 => {
                let q = bend(
                    &[
                        at(0., y + 1.3, z),
                        at(0.8, y + 2.2, z),
                        at(3.3, y + 1.9, z - 0.7),
                    ],
                    1.,
                );
                let n = q.len() as f64;
                m.pipe("metal", &q, |i| 0.55 - 0.25 * i as f64 / n, 8, false);
            }
            // Straight horizontal bar.
            _ => {
                m.tube(
                    "metal",
                    &[at(-0.6, y + 1.4, z), at(3.2, y + 1.4, z)],
                    0.26,
                    8,
                );
            }
        }
    }
}
fn niche(m: &mut Mesh, w: f64, h: f64, shelves: &[f64]) {
    frame(
        m,
        "tile",
        [-w * 0.5 - 1., w * 0.5 + 1.],
        [0., h + 2.],
        1.,
        [-3.6, 0.3],
    );
    m.block(
        "tile",
        [-w * 0.5 - 1., w * 0.5 + 1.],
        [-4., -3.5],
        [0., h + 2.],
    );
    for t in shelves {
        let z = 1. + h * t;
        m.block(
            "surround",
            [-w * 0.5, w * 0.5],
            [-3.5, 0.1],
            [z - 0.3, z + 0.3],
        );
    }
}
/// Linear floor drain with a chosen grate.
fn strip_drain(m: &mut Mesh, l: f64, w: f64, grate: usize) {
    let (a, b) = (l * 0.5, w * 0.5);
    let q = |k: f64, z: f64| lift(&rect(-a + k, a - k, -b + k, b - k), z);
    m.loft(
        "steel",
        &[q(0., 0.), q(0., 0.7), q(0.2, 0.7), q(0.2, 0.)],
        true,
    );
    m.block("hole", [-a + 0.2, a - 0.2], [-b + 0.2, b - 0.2], [0., 0.3]);
    let inner = [-a + 0.35, a - 0.35];
    match grate {
        // Long slots, cross bars, tile insert, square holes and one plain cover.
        0 => {
            for i in 0..3 {
                let y = lerp(-b + 0.6, b - 0.6, i as f64 / 2.);
                m.block("steel", inner, [y - 0.22, y + 0.22], [0.25, 0.65]);
            }
        }
        1 => {
            for x in spread(inner[0], inner[1] - 0.6, 1.5) {
                m.block("steel", [x, x + 0.6], [-b + 0.25, b - 0.25], [0.25, 0.65]);
            }
        }
        2 => m.block("tile", inner, [-b + 0.5, b - 0.5], [0.25, 0.68]),
        3 => {
            m.block("steel", inner, [-b + 0.35, b - 0.35], [0.25, 0.6]);
            for x in spread(inner[0] + 0.8, inner[1] - 0.8, 1.6) {
                for y in [-b * 0.4, b * 0.4] {
                    m.block(
                        "hole",
                        [x - 0.25, x + 0.25],
                        [y - 0.25, y + 0.25],
                        [0.5, 0.63],
                    );
                }
            }
        }
        _ => m.block("steel", inner, [-b + 0.4, b - 0.4], [0.25, 0.65]),
    }
}
fn point_drain(m: &mut Mesh, square: bool, tiled: bool) {
    if square {
        let q = |k: f64, z: f64| lift(&rect(-2.1 + k, 2.1 - k, -2.1 + k, 2.1 - k), z);
        m.loft(
            "steel",
            &[q(0., 0.8), q(0., 1.1), q(0.25, 1.1), q(0.25, 0.8)],
            true,
        );
        m.block(
            if tiled { "tile" } else { "steel" },
            [-1.75, 1.75],
            [-1.75, 1.75],
            [0.8, 1.08],
        );
        if !tiled {
            for x in [-1., 0., 1.] {
                for y in [-1., 0., 1.] {
                    m.block(
                        "hole",
                        [x - 0.25, x + 0.25],
                        [y - 0.25, y + 0.25],
                        [1., 1.12],
                    );
                }
            }
        }
    } else {
        coin(m, "steel", at(0., 0., 0.8), at(0., 0., 1.1), 2.1);
        for i in 0..8 {
            let (s, c) = (TAU * i as f64 / 8.).sin_cos();
            dot6(
                m,
                "hole",
                at(c * 1.3, s * 1.3, 1.),
                at(c * 1.3, s * 1.3, 1.14),
                0.24,
            );
        }
    }
    m.tube("case", &[at(0., 0., 0.), at(0., 0., 0.9)], 1.1, 12);
}
fn toilet_model(m: &mut Mesh, kind: &str, size: P3, detail: usize) {
    // The shared toilet is 18.6 x 27.5 x 29.4 inches with a two-piece tank.
    let own = match kind {
        "one-piece" => [15.6, 27.5, 26.9],
        "smart" => [15.6, 27.5, 20.7],
        _ => [18.6, 27.5, 29.4],
    };
    scaled(m, std::array::from_fn(|i| size[i] / own[i]), |m| {
        toilet(m, kind);
        match detail {
            // Skirted base.
            1 => m.soft("body", [-5.8, 5.8], [2., 22.], [0., 11.], 2.6),
            // Classic stepped foot and lid.
            2 => {
                m.soft("body", [-5.6, 5.6], [2., 21.], [0., 1.4], 1.6);
                m.soft("body", [-9.1, 9.1], [0.2, 8.5], [27.2, 28.2], 1.2);
            }
            // Condensation lines on the tank and a supply stop.
            3 => {
                for z in [18., 20., 22., 24.] {
                    m.block("body", [-7., 7.], [7.4, 8.8], [z, z + 0.4]);
                }
            }
            // Two flush buttons.
            4 => {
                for x in [-0.8, 0.8] {
                    m.tube("metal", &[at(x, 4.6, 26.4), at(x, 4.6, 27.1)], 0.6, 10);
                }
            }
            _ => {}
        }
    });
    let (x, z) = (-size[0] * 0.5 + 0.6, 6.);
    m.tube("metal", &[at(x, 0., z), at(x, 2.2, z)], 0.35, 8);
    hose(
        m,
        "metal",
        &[
            at(x, 1.8, z),
            at(x, 2.4, z + 4.),
            at(x + 2., 3., size[2] * 0.52),
        ],
        0.18,
    );
}
/// Bathroom basin with its mounting. Kinds: under, drop, vessel and wall.
fn lavatory(m: &mut Mesh, kind: &str, w: f64, d: f64, h: f64, e: f64) {
    let (x, y) = ([-w * 0.5, w * 0.5], [0., d]);
    match kind {
        "under" => bowl(m, "sink", x, y, [0., h], 0.9, [e, e]),
        "drop" => {
            // The rim rests on the counter, the faucet deck is at the back.
            let c = [0., d * 0.5];
            let q = rays(w * 0.5, d * 0.5, 3);
            let r = |k: f64, z: f64| lift(&oval(&q, c, w * 0.5 - k, d * 0.5 - k, e), z);
            let o = [0., d * 0.5 + 1.];
            let well = |k: f64, z: f64| {
                lift(
                    &oval(&q, o, w * 0.5 - 2.4 - k, d * 0.5 - 2.6 - k, e.min(6.)),
                    z,
                )
            };
            m.loft(
                "sink",
                &[
                    r(4., 0.),
                    r(2., h * 0.4),
                    r(1.2, h - 0.8),
                    r(0., h - 0.7),
                    r(0.2, h),
                    well(0., h),
                    well(0.4, h - 0.6),
                    well(1.6, h * 0.3),
                    well(4., h * 0.15),
                ],
                false,
            );
            coin(
                m,
                "metal",
                at(0., o[1], h * 0.15 - 0.05),
                at(0., o[1], h * 0.15 + 0.15),
                0.9,
            );
            for i in [-4., 0., 4.] {
                coin(m, "hole", at(i, 1.6, h - 0.1), at(i, 1.6, h + 0.05), 0.6);
            }
        }
        _ => {
            basin(m, [0., d * 0.5], [w * 0.5, d * 0.5], e, [0., h]);
        }
    }
}
fn bath(c: &mut Catalog<'_>, row: Row) {
    let n = row.name;
    let basin_item = |h: f64| {
        x_item(row, BASINS)
            .words("bathroom,sink,basin,lavatory,vanity")
            .raised(34.7 - h)
            .water(20., 18., 1.25)
            .cost(280.)
    };
    let valve_item = || {
        x_item(row, VALVES)
            .words("shower,valve,trim,handle,bath")
            .wall(42.)
            .supply(48.)
            .cost(240.)
    };
    let drain_item = || {
        x_item(row, VALVES)
            .words("shower,drain,floor,waste,grate")
            .cost(110.)
            .island()
    };
    let tub_item = |cost: f64| {
        x_item(row, BATHS)
            .words("bathtub,tub,bath,soaking")
            .water(18., 4., 1.5)
            .cost(cost)
    };
    let mirror_item = || {
        x_item(row, MIRRORS)
            .words("mirror,bathroom,vanity,wall")
            .wall(40.)
            .cost(180.)
    };
    let towels = || {
        x_item(row, COUNTER)
            .words("towel,bathroom,linen,decor")
            .cost(20.)
    };
    match n {
        "Rabs Undermount Tub And Faucet (Sink)" => put(c, tub_item(1100.), |m| {
            tub(m, 60., 32., 20., 3., 0);
            deck_filler(m, 24., -13.6, 20., 0.);
        }),
        // One is the plain insert for a surround, the other has an apron.
        "Standard Tub" if row.folder.contains("Insertable") => {
            put(c, tub_item(420.), |m| tub(m, 60., 30., 16., 5., 0))
        }
        "Standard Tub" => put(c, tub_item(460.), |m| tub(m, 60., 30., 16., 5., 1)),
        "Soaking Tub(Inserts Into Cabinet)" => put(c, tub_item(900.), |m| {
            box_tub(
                m,
                "tub",
                [-33., 33.],
                [-17., 17.],
                24.,
                ([0., 0.], [30., 14.], 2.2),
                0.,
            );
        }),
        "BATH TUB K-1123-LA Archer 5' Bath" => {
            put(c, tub_item(980.), |m| tub(m, 60., 32., 19., 8., 1))
        }
        "TUB K-1122-GLA Archer, Alcove BubbleMassage Air Bath" => {
            put(c, tub_item(2100.), |m| tub(m, 60., 32., 19., 8., 2))
        }
        "009-Rabs Shower Niche" => {
            let builder = row.folder.contains("Pre-Built");
            let it = x_item(row, VALVES)
                .words("shower,niche,recess,shelf,tile")
                .wall(44.)
                .cost(180.);
            put(c, it, |m| {
                if builder {
                    niche(m, 12., 24., &[0.5])
                } else {
                    niche(m, 16., 28., &[0.36])
                }
            });
        }
        "005-Rabs Shower Bench" => put(
            c,
            x_item(row, VALVES)
                .words("shower,bench,seat,tile")
                .cost(320.),
            |m| {
                m.block("tile", [-18., 18.], [0., 15.], [0., 16.5]);
                m.soft("surround", [-18.5, 18.5], [0., 15.8], [16.5, 18.], 0.4);
            },
        ),
        "Button Toilet Paper Holder-RR from floor to center" => {
            let it = x_item(row, EXTRAS)
                .words("toilet paper,holder,bathroom,accessory")
                .wall(23.8)
                .cost(35.);
            put(c, it, |m| {
                coin(m, "metal", at(-3.2, 0., 2.2), at(-3.2, 0.4, 2.2), 1.3);
                m.tube(
                    "metal",
                    &bend(
                        &[at(-3.2, 0.2, 2.2), at(-3.2, 2.8, 2.2), at(2.8, 2.8, 2.2)],
                        0.8,
                    ),
                    0.32,
                    8,
                );
                coin(m, "metal", at(2.6, 2.8, 2.2), at(3., 2.8, 2.2), 0.8);
                paper_roll(m, [-2.1, 2.3], 2.8, 2.2);
            });
        }
        "Toilet Paper Holder" => {
            let it = x_item(row, EXTRAS)
                .words("toilet paper,holder,bathroom,accessory")
                .wall(24.)
                .cost(30.);
            put(c, it, |m| {
                for x in [-3.2, 3.2] {
                    bracket(m, x, 2.2, 2.9, 1);
                }
                m.rod("metal", at(-3., 2.7, 2.2), at(3., 2.7, 2.2), 0.35);
                paper_roll(m, [-2.25, 2.25], 2.7, 2.2);
            });
        }
        "Rolled Towel" => put(c, towels(), |m| {
            m.tube("fabric", &[at(-8., 0., 2.8), at(8., 0., 2.8)], 2.7, 18);
            // Rings on the ends suggest the rolled layers.
            for x in [-8., 8.] {
                for (r, slot) in [
                    (2., "accent"),
                    (1.7, "fabric"),
                    (0.9, "accent"),
                    (0.6, "fabric"),
                ] {
                    let s: f64 = if x > 0. { 1. } else { -1. };
                    let e = 0.1 + (2.7 - r) * 0.05;
                    m.tube(
                        slot,
                        &[at(x - s * 0.1, 0., 2.8), at(x + s * e, 0., 2.8)],
                        r,
                        16,
                    );
                }
            }
            m.soft("fabric", [-7.8, 7.8], [1., 3.2], [0., 0.7], 0.25);
        }),
        "Thick Hanging Towel" => put(c, towels().wall(34.), |m| {
            scaled(m, [1., 1.45, 1.], |m| towel(m, [-8., 8.], 1.5, 24., 23.));
        }),
        "Thin Hanging Towel" => put(c, towels().wall(34.), |m| {
            scaled(m, [1., 0.7, 1.], |m| towel(m, [-6., 6.], 1.5, 22., 20.));
        }),
        "Towel For Towel Ring" => put(c, towels().wall(38.), |m| {
            // The cloth is gathered where it passes through the ring.
            let r = |a: f64, b: f64, y: f64, z: f64| {
                lift(&oval(&rays(5., 1.5, 4), [0., y], a, b, 3.), z)
            };
            m.loft(
                "fabric",
                &[
                    r(5.2, 0.8, 2., 0.),
                    r(4.9, 0.95, 2., 8.),
                    r(3.4, 1.3, 2., 14.),
                    r(2.1, 1.1, 2.2, 16.4),
                    r(0.9, 0.5, 2.3, 17.2),
                ],
                false,
            );
            m.block("accent", [-5.2, 5.2], [1.1, 2.9], [1.6, 2.2]);
        }),
        "022-Rabs Mirror with Beveled Edge" => put(c, mirror_item(), |m| {
            let q = |k: f64, y: f64| {
                rect(-12. + k, 12. - k, k, 36. - k)
                    .iter()
                    .map(|p| at(p[0], y, p[1]))
                    .collect::<Vec<_>>()
            };
            m.loft("mirror", &[q(0., 0.), q(0., 0.12), q(1.2, 0.3)], false);
        }),
        "Rabs Dylan Mirror" => put(c, mirror_item(), |m| {
            m.border(
                "frame",
                &shape("Rounded", 24., 36., 0.),
                &shape("Rounded", 24., 36., 0.7),
                0.,
                1.4,
            );
            m.face("mirror", &shape("Rounded", 24., 36., 0.5), 0.1, 0.5);
        }),
        "Rabs Gubi MIrror" => put(c, mirror_item().paint(&[("frame", "leather-tan")]), |m| {
            m.border(
                "frame",
                &circle(0., 14., 14., 28),
                &circle(0., 14., 13.2, 28),
                0.,
                1.6,
            );
            m.face("mirror", &circle(0., 14., 13.4, 28), 0.2, 0.6);
            // Leather straps rise to one wall peg.
            for s in [-1., 1.] {
                let q = [
                    [s * 9.6, 23.4],
                    [s * 10.6, 22.4],
                    [s * 0.4, 36.6],
                    [-s * 0.4, 35.8],
                ];
                m.face("frame", &q, 0.5, 0.75);
            }
            coin(m, "brass", at(0., 0., 36.), at(0., 1.7, 36.), 0.8);
        }),
        "Rabs Metal Frame Circle Pivot Wall Mirror" | "Rabs Metal Frame Picot Wall Mirror" => {
            let round = n.contains("Circle");
            let (w, h) = if round { (28., 28.) } else { (24., 34.) };
            put(c, mirror_item(), |m| {
                let kind = if round { "Round" } else { "Square" };
                m.border(
                    "frame",
                    &shape(kind, w, h, 0.),
                    &shape(kind, w, h, 0.6),
                    2.,
                    2.9,
                );
                m.face("mirror", &shape(kind, w, h, 0.4), 2.2, 2.6);
                for s in [-1., 1.] {
                    let x = s * (w * 0.5 + 0.7);
                    coin(m, "metal", at(x, 0., h * 0.5), at(x, 0.35, h * 0.5), 1.1);
                    m.rod("metal", at(x, 0.2, h * 0.5), at(x, 2.9, h * 0.5), 0.35);
                    m.rod(
                        "metal",
                        at(x, 2.45, h * 0.5),
                        at(x - s * 1.2, 2.45, h * 0.5),
                        0.3,
                    );
                }
            });
        }
        "Rabs Oval Ceiling Mount Mirror" => {
            let it = x_item(row, MIRRORS)
                .words("mirror,oval,ceiling,suspended,vanity")
                .ceiling()
                .raised(44.)
                .cost(420.);
            put(c, it, |m| {
                m.border(
                    "frame",
                    &shape("Oval", 22., 34., 0.),
                    &shape("Oval", 22., 34., 0.6),
                    -0.6,
                    0.6,
                );
                m.face("mirror", &shape("Oval", 22., 34., 0.4), -0.25, 0.25);
                m.rod("frame", at(0., 0., 33.6), at(0., 0., 51.6), 0.35);
                coin(m, "frame", at(0., 0., 51.5), at(0., 0., 52.), 2.5);
            });
        }
        "Rabs Bidet" => put(
            c,
            x_item(row, TOILETS)
                .words("bidet,bathroom,plumbing")
                .water(8., 4., 1.25)
                .cost(480.),
            |m| toilet(m, "bidet"),
        ),
        "Rabs Bidet Seat" => {
            let it = x_item(row, TOILETS)
                .words("bidet,seat,washlet,toilet")
                .raised(15.5)
                .supply(8.)
                .cost(390.);
            put(c, it, |m| {
                let q = rays(7.3, 9.5, 5);
                let r = |k: f64, z: f64| lift(&oval(&q, [0., 14.5], 7.3 - k, 9.5 - k, 2.4), z);
                m.loft(
                    "seat",
                    &[r(0.1, 0.), r(0., 0.4), r(0.3, 1.), r(2.6, 1.), r(2.8, 0.)],
                    true,
                );
                m.loft("seat", &[r(0.3, 1.1), r(0.1, 1.5), r(0.8, 2.1)], false);
                m.soft("seat", [-9.4, 9.4], [0., 6.], [0., 4.2], 1.2);
                m.soft("seat", [7.4, 10.2], [4., 15.], [0.4, 2.4], 0.8);
                for y in [7.5, 9.5, 11.5] {
                    m.tube("accent", &[at(8.9, y, 2.3), at(8.9, y, 2.55)], 0.5, 8);
                }
                m.tube("metal", &[at(0., 5.6, 0.4), at(0., 12., 0.3)], 0.3, 8);
            });
        }
        _ if row.folder.contains("Toilet") => {
            let (kind, size, detail, cost) = match n {
                "019-Designer Toilet Condocs" => ("one-piece", [15., 28.5, 26.], 3, 620.),
                "019-Designer Toilet" => ("one-piece", [15., 28.5, 26.], 1, 620.),
                "Elongated Toilet" => ("two-piece", [17.5, 29.5, 29.], 0, 260.),
                "K-3658 Highline Class Five Toilet" => ("two-piece", [18.1, 28.9, 31.], 2, 390.),
                "K-3797 Reve Comfort Height Toilet" => ("one-piece", [15.4, 27.5, 28.6], 4, 1150.),
                "K-3949-U Highline Comfort Height Toilet" => {
                    ("two-piece", [18.8, 30.3, 30.6], 2, 430.)
                }
                "K-5310 Cimarron Comfort Height Toilet" => {
                    ("two-piece", [17.4, 28.6, 29.2], 1, 410.)
                }
                "Short Toilet" => ("two-piece", [17., 26., 26.5], 0, 230.),
                _ => unknown(row),
            };
            let it = x_item(row, TOILETS)
                .words("toilet,water closet,wc,bathroom")
                .water(8., 0., 3.)
                .cost(cost);
            put(c, it, |m| toilet_model(m, kind, size, detail));
        }
        "Rabs Towel Bar 1" | "Rabs Towel Bar 2" | "Rabs Towel Bar 3" | "Rabs Towel Bar 4" => {
            let i = (n.as_bytes()[n.len() - 1] - b'1') as usize;
            let l = [9., 12., 15., 12.][i];
            let it = x_item(row, EXTRAS)
                .words("towel bar,rail,bathroom,accessory")
                .wall(47.)
                .cost(45. + 10. * i as f64);
            put(c, it, |m| {
                for x in [-l, l] {
                    bracket(m, x, 1.4, 3., i % 3);
                    if i == 3 {
                        m.tube("metal", &[at(x, 2.8, 1.4), at(x, 5.6, 4.4)], 0.35, 8);
                    }
                }
                bar(m, l + 0.6, 3., 1.4, i % 3);
                if i == 3 {
                    bar(m, l + 0.6, 5.6, 4.4, 0);
                }
            });
        }
        "Rabs Lexia Tub Spout" => put(c, valve_item().wall(22.), |m| {
            coin(m, "metal", at(0., 0., 2.), at(0., 0.4, 2.), 1.5);
            let q = |y: f64, w: f64, z0: f64, z1: f64| {
                vec![
                    at(-w, y, z0),
                    at(w, y, z0),
                    at(w * 0.8, y, z1),
                    at(-w * 0.8, y, z1),
                ]
            };
            m.loft(
                "metal",
                &[
                    q(0.3, 1., 1.1, 2.9),
                    q(4.5, 1.05, 1.1, 2.8),
                    q(7., 1.15, 0.5, 2.3),
                ],
                false,
            );
            m.block("hole", [-0.7, 0.7], [5.6, 6.7], [0.45, 0.8]);
            m.tube("metal", &[at(0., 5.6, 2.5), at(0., 5.6, 3.4)], 0.3, 8);
        }),
        "K-9136 ClearFlo Tile-In Shower Drain" => {
            put(c, drain_item(), |m| point_drain(m, true, true))
        }
        "Square Drain" => put(c, drain_item(), |m| point_drain(m, true, false)),
        "Round Drain" => put(c, drain_item(), |m| point_drain(m, false, false)),
        "Strip Drain" => put(c, drain_item(), |m| strip_drain(m, 30., 2.5, 4)),
        "Linear Strip Drain 1" => put(c, drain_item(), |m| strip_drain(m, 24., 3., 0)),
        "Linear Strip Drain 2" => put(c, drain_item(), |m| strip_drain(m, 32., 3., 1)),
        "Linear Strip Drain 3" => put(c, drain_item(), |m| strip_drain(m, 36., 3.5, 2)),
        "Linear Strip Drain 4" => put(c, drain_item(), |m| strip_drain(m, 48., 3.5, 3)),
        "Elongated Shower Head" => put(c, valve_item().wall(72.), |m| {
            coin(m, "metal", at(0., 0., 3.), at(0., 0.35, 3.), 1.3);
            m.tube(
                "metal",
                &bend(&[at(0., 0.2, 3.), at(0., 8., 3.), at(0., 8., 1.)], 1.5),
                0.42,
                10,
            );
            m.soft("metal", [-3., 3.], [2., 16.], [0.1, 1.1], 1.4);
            for y in spread(3.4, 14.6, 1.4) {
                for x in [-1.6, 0., 1.6] {
                    dot6(m, "hole", at(x, y, 0.), at(x, y, 0.2), 0.16);
                }
            }
        }),
        "Hand Held Shower Head" => put(c, valve_item().wall(44.), |m| slide_bar(m, 0., 8., 24.)),
        _ if row.folder.ends_with("Shower Valve Trim") => {
            use Plate::*;
            let s = [(-2.6, 0), (2.6, 0)];
            let (plate, handles): (Plate, Vec<(f64, usize)>) = match n.split(' ').next().unwrap() {
                "K-T10183-7" => (Tall(6., 11.), vec![(-3., 4), (3., 4)]),
                "K-T10290-4" => (Round(1.7), vec![(0., 3)]),
                "K-T10359-4" => (Round(3.4), vec![(0., 3)]),
                "K-T10421-4S" => (Stepped(7.2, 9.), vec![(-1.6, 1), (2.2, 0)]),
                "K-T10594-4" => (Stepped(6.4, 11.4), s.to_vec()),
                "K-T10595-4" => (Stepped(3.8, 3.8), vec![(0., 0)]),
                "K-T10940-4" => (Tall(5.2, 7.4), vec![(-1.4, 4), (1.8, 4)]),
                "K-T10941-4" => (Tall(5., 11.6), vec![(-3., 4), (3., 4)]),
                "K-T13175-3A" => (Round(1.6), vec![(0., 1)]),
                "K-T13175-4A" => (Round(1.6), vec![(0., 2)]),
                "K-T14429-3" => (Round(1.4), vec![(0., 1)]),
                "K-T14488-3" => (Round(3.5), vec![(0., 1)]),
                "K-T14488-4" => (Round(3.5), vec![(0., 4)]),
                "K-T14489-4" => (Tall(4.6, 10.6), vec![(-2.8, 4), (2.8, 2)]),
                "K-T14491-4" => (Round(1.5), vec![(0., 4)]),
                "K-T14501-3" => (Round(3.2), vec![(0., 1)]),
                "K-T14668-4" => (Square(3.2), vec![(0., 4)]),
                "K-T72768-3" => (Stepped(6.8, 6.8), vec![(0., 1)]),
                _ => unknown(row),
            };
            put(c, valve_item(), |m| {
                trim(m, plate, &handles);
                if n.contains("High-Flow") {
                    // Bath trim comes as a hot, cold and spout set.
                    for x in [-8., 8.] {
                        m.place(at(x, 0., 0.), 0., |m| trim(m, plate, &handles));
                    }
                    m.tube(
                        "metal",
                        &bend(&[at(0., 1.5, 0.), at(0., 8.5, 0.), at(0., 8.5, -1.6)], 1.),
                        0.6,
                        10,
                    );
                }
            });
        }
        _ if row.folder.contains("Shower Valve Assys") => {
            use Plate::*;
            let (plate, style, square) = match n.split(' ').next().unwrap() {
                "K-TS11078-4" => (Square(3.3), 0, true),
                "K-TS13134-4A" => (Round(3.4), 2, false),
                "K-TS14422-4" => (Round(3.1), 4, false),
                "K-TS396-4E" => (Stepped(7., 7.), 3, false),
                "Shower" => (Round(2.8), 0, false),
                _ => unknown(row),
            };
            put(
                c,
                valve_item()
                    .wall(18.)
                    .words("shower,tub,valve,spout,shower head,trim"),
                |m| {
                    m.place(at(0., 0., 27.), 0., |m| trim(m, plate, &[(0., style)]));
                    if n == "Shower Faucet" {
                        wall_head(m, 0., 58.);
                    } else {
                        rain_head(m, 0., 60., if square { 6. } else { 5.5 }, square, 8.);
                        coin(m, "metal", at(0., 0., 2.4), at(0., 0.35, 2.4), 1.3);
                        m.tube(
                            "metal",
                            &bend(&[at(0., 0.2, 2.4), at(0., 5.8, 2.4), at(0., 5.8, 1.)], 0.9),
                            0.8,
                            10,
                        );
                    }
                },
            );
        }
        _ if row.folder.ends_with("/Faucets") => {
            let it = x_item(row, BASINS)
                .words("faucet,bathroom,sink,tap,spout")
                .raised(34.5)
                .supply(20.)
                .cost(260.);
            put(c, it, |m| match n {
                "018-Purist 3-Hole Bath Faucet" => faucet(m, "wide", [0.; 3]),
                "FAUCET K-11075 Archer Centerset Bathroom Sink Faucet" => {
                    m.soft("metal", [-3.2, 3.2], [-1.1, 1.1], [0., 0.7], 0.7);
                    for x in [-2., 2.] {
                        m.soft("metal", [x - 0.7, x + 0.7], [-0.7, 0.7], [0.6, 2.2], 0.3);
                        m.tube("metal", &[at(x, 0., 2.), at(x * 1.9, 0., 2.6)], 0.28, 8);
                    }
                    m.tube(
                        "metal",
                        &bend(
                            &[
                                at(0., 0., 0.5),
                                at(0., 0., 4.6),
                                at(0., 4.6, 4.2),
                                at(0., 4.6, 3.2),
                            ],
                            1.2,
                        ),
                        0.55,
                        10,
                    );
                    m.tube("accent", &[at(0., -0.8, 0.5), at(0., -0.8, 4.2)], 0.16, 6);
                }
                _ => {
                    for x in [-4., 4.] {
                        m.soft("metal", [x - 1.1, x + 1.1], [-1.1, 1.1], [0., 0.6], 0.6);
                        m.soft(
                            "metal",
                            [x - 0.65, x + 0.65],
                            [-0.65, 0.65],
                            [0.5, 2.4],
                            0.3,
                        );
                        m.soft(
                            "metal",
                            [(x * 0.95_f64).min(x * 1.75), (x * 0.95_f64).max(x * 1.75)],
                            [-0.35, 0.35],
                            [2.2, 2.6],
                            0.15,
                        );
                    }
                    m.soft("metal", [-1.2, 1.2], [-1.2, 1.2], [0., 0.6], 0.6);
                    m.soft("metal", [-0.75, 0.75], [-0.75, 0.75], [0.5, 5.4], 0.3);
                    m.soft("metal", [-0.7, 0.7], [-0.4, 5.6], [4.6, 5.5], 0.3);
                    m.tube("hole", &[at(0., 5., 4.5), at(0., 5., 4.8)], 0.35, 8);
                }
            });
        }
        // Bowls that come with a faucet, or a counter.
        "Rabs Bathroom Sink and Faucet-1" | "017-Rabs Bathroom Sink and Faucet-1" => {
            let single = n.starts_with("017");
            put(c, basin_item(6.), |m| {
                lavatory(m, "under", 18., 14., 6., 2.4);
                faucet(m, if single { "single" } else { "wide" }, at(0., -2.6, 7.2));
            });
        }
        "Rabs Bathroom Sink and Faucet-2" => {
            let vanity = row.folder.contains("Vanity");
            put(c, basin_item(5.5), |m| {
                lavatory(m, "under", 20., 13., 5.5, 12.);
                faucet(
                    m,
                    if vanity { "waterfall" } else { "square" },
                    at(0., -2.6, 6.7),
                );
            });
        }
        "RABS INTEGRATED SINK" => put(c, basin_item(5.).cost(520.), |m| {
            box_top(
                m,
                "sink",
                [-18.5, 18.5],
                [0., 22.],
                1.5,
                5.2,
                ([0., 12.4], [10.5, 6.6], 6.),
            );
            m.block("sink", [-18.5, 18.5], [0., 0.8], [5.2, 9.]);
            for x in [-4., 0., 4.] {
                coin(m, "hole", at(x, 3., 5.1), at(x, 3., 5.26), 0.6);
            }
        }),
        "Rabs Lacava Sink" => {
            let it = basin_item(5.).wall(30.).cost(700.);
            put(c, it, |m| {
                box_top(
                    m,
                    "sink",
                    [-16., 16.],
                    [0., 18.],
                    5.,
                    5.,
                    ([3., 10.4], [11., 5.6], 20.),
                );
                faucet(m, "square", at(3., 2.4, 5.));
                m.block("metal", [-16.4, 16.4], [18.6, 19.1], [1.8, 2.3]);
                for x in [-16.2, 16.2] {
                    m.block("metal", [x - 0.2, x + 0.2], [0., 19.], [1.8, 2.3]);
                }
            });
        }
        "Concretti Boston Sink" => put(
            c,
            basin_item(6.)
                .paint(&[("sink", "concrete-polished")])
                .cost(850.),
            |m| {
                // Sloped slab that drains to a slot at the back.
                let x = [-15., 15.];
                frame_top(m, "sink", x, [0., 18.], [0., 6.], 1.5);
                m.run(
                    "sink",
                    &[[1.4, 0.], [16.6, 0.], [16.6, 4.4], [3., 2.4], [1.4, 2.4]],
                    -13.6,
                    13.6,
                );
                m.block("hole", [-12.5, 12.5], [1.7, 2.6], [2.3, 2.46]);
            },
        ),
        "Concretti Buffalo Sink" => put(
            c,
            basin_item(6.).paint(&[("sink", "concrete")]).cost(980.),
            |m| {
                box_top(
                    m,
                    "sink",
                    [-24., 24.],
                    [0., 20.],
                    6.,
                    6.,
                    ([0., 11.4], [20.5, 6.2], 14.),
                );
            },
        ),
        "Concretti Monterey Sink" => put(
            c,
            basin_item(5.5)
                .paint(&[("sink", "concrete-stained")])
                .cost(760.),
            |m| {
                lavatory(m, "vessel", 22., 16., 5.5, 3.2);
                m.block("sink", [-6., 6.], [4.5, 11.5], [-0.8, 0.3]);
            },
        ),
        _ if n.starts_with("K-") || n == "016-Undermount Bathroom Sink" => {
            let (kind, w, d, h, e) = match n.split(' ').next().unwrap() {
                "016-Undermount" => ("under", 17., 14., 6.5, 2.),
                "K-14016" => ("vessel", 16.5, 16.5, 5.5, 2.),
                "K-14218-BT" => ("under", 19.2, 16.2, 7.1, 2.),
                "K-14281" => ("vessel", 17., 13.5, 5., 3.),
                "K-20000" => ("under", 20.3, 15.4, 6.6, 16.),
                "K-20704-N" => ("vessel", 21.4, 14.2, 5.2, 4.5),
                "K-2191" => ("vessel", 16.2, 16.2, 6., 2.),
                "K-2200" => ("vessel", 16.2, 16.2, 7.2, 2.),
                "K-2210" => ("under", 19.2, 16.2, 7.1, 2.1),
                "K-2241-1" => ("drop", 22.8, 19., 7.6, 7.),
                "K-2297-G" => ("under", 23.875, 15.625, 6.25, 14.),
                "K-2330-G" => ("under", 19.8, 15.6, 6.2, 18.),
                "K-2356-4" => ("drop", 22.6, 19.4, 7.9, 10.),
                "K-8189" => ("under", 19.8, 15.6, 7.6, 20.),
                _ => unknown(row),
            };
            let vessel = kind == "vessel";
            let mut it = basin_item(if vessel { -1.3 } else { h });
            if kind == "drop" {
                it = it.raised(36.7 - h);
            }
            if n.contains("Glass") {
                it = it.paint(&[("sink", "glass-frosted")]);
            }
            put(c, it, |m| {
                if n.starts_with("K-2200") {
                    // A straight cone, open at the top.
                    let q = [
                        [2.2, 0.],
                        [8.1, 7.],
                        [8., 7.2],
                        [7.6, 7.2],
                        [2.4, 1.],
                        [1.4, 0.8],
                    ];
                    m.lathe("sink", [0., 8.1], &q, 28);
                    coin(m, "metal", at(0., 8.1, 0.75), at(0., 8.1, 0.95), 0.9);
                    m.mark_ring([0., 8.1], 7.6);
                    return;
                }
                lavatory(m, kind, w, d, h, e);
                if n.starts_with("K-14218") {
                    // Painted leaves around the bowl, as thin inlays on the rim.
                    for i in 0..10 {
                        let (s, k) = (TAU * i as f64 / 10.).sin_cos();
                        let p = at(
                            k * (w * 0.5 - 0.45),
                            d * 0.5 + s * (d * 0.5 - 0.45),
                            h - 0.02,
                        );
                        m.place(p, TAU * i as f64 / 10. + FRAC_PI_2, |m| {
                            m.prism(
                                "plant",
                                &[[-1., 0.], [0., -0.3], [1., 0.], [0., 0.3]],
                                0.,
                                0.06,
                            );
                        });
                    }
                } else if n.starts_with("K-2191") {
                    for z in [2.4, 3.4, 4.4] {
                        let r = 8.1 * (0.9 + 0.1 * (z - 2.4) / 2.);
                        m.hoop("sink", &lift(&circle(0., d * 0.5, r, 24), z), 0.2, 6);
                    }
                } else if n.starts_with("K-20704") {
                    m.soft(
                        "sink",
                        [-5., 5.],
                        [d * 0.5 - 3., d * 0.5 + 3.],
                        [-0.4, 0.3],
                        1.,
                    );
                }
            });
        }
        _ => unknown(row),
    }
}
/// Slab with a drop: outer thickness `t`, top at `z`, and one well.
fn box_top(m: &mut Mesh, slot: &'static str, x: P2, y: P2, t: f64, z: f64, well: (P2, P2, f64)) {
    let c = [(x[0] + x[1]) * 0.5, (y[0] + y[1]) * 0.5];
    let (a, b) = ((x[1] - x[0]) * 0.5, (y[1] - y[0]) * 0.5);
    let q = rays(a, b, if well.2 < 12. { 3 } else { 2 });
    let out = |k: f64, z: f64| lift(&oval(&q, c, a - k, b - k, 99.), z);
    let (o, h, e) = well;
    let r = |k: f64, z: f64| lift(&oval(&q, o, h[0] - k, h[1] - k, e), z);
    let mut rings = vec![r(1.5, 0.), r(-0.4, 0.4)];
    if t < z - 0.5 {
        rings.push(r(-0.5, z - t));
    } else {
        rings = vec![out(0.6, 0.), out(0., 0.5)];
    }
    if t < z - 0.5 {
        rings.push(out(0., z - t));
    }
    rings.extend([
        out(0., z - 0.15),
        out(0.15, z),
        r(0., z),
        r(0.3, z - 0.6),
        r(1.2, 1.4),
        r(h[1] * 0.45, 0.9),
    ]);
    m.loft(slot, &rings, false);
    coin(m, "metal", at(o[0], o[1], 0.86), at(o[0], o[1], 1.05), 0.9);
    m.mark(&oval(&rays(h[0], h[1], 3), o, h[0], h[1], e), true, false);
}
/// Upright walls around a rectangle, open above and below.
fn frame_top(m: &mut Mesh, slot: &'static str, x: P2, y: P2, z: P2, t: f64) {
    let q = |k: f64, z: f64| lift(&rect(x[0] + k, x[1] - k, y[0] + k, y[1] - k), z);
    m.loft(
        slot,
        &[q(0., z[0]), q(0., z[1]), q(t, z[1]), q(t, z[0])],
        true,
    );
}

// Kitchen sinks and faucets

fn kitchen_faucet(m: &mut Mesh, kind: usize, p: P3) {
    m.place(p, 0., |m| match kind {
        // Gooseneck with a side lever.
        0 => {
            coin(m, "metal", at(0., 0., 0.), at(0., 0., 0.4), 1.2);
            m.tube("metal", &[at(0., 0., 0.3), at(0., 0., 5.)], 0.8, 12);
            m.tube(
                "metal",
                &bend(
                    &[
                        at(0., 0., 4.),
                        at(0., 0., 15.),
                        at(0., 7.5, 15.),
                        at(0., 7.5, 9.),
                    ],
                    3.6,
                ),
                0.48,
                10,
            );
            m.tube("metal", &[at(0., 7.5, 10.), at(0., 7.5, 7.4)], 0.68, 12);
            m.tube("metal", &[at(0.6, 0., 3.4), at(3.4, 0., 5.)], 0.26, 8);
        }
        // Industrial spring sprayer.
        1 => {
            coin(m, "metal", at(0., 0., 0.), at(0., 0., 0.5), 1.4);
            m.tube("metal", &[at(0., 0., 0.4), at(0., 0., 10.)], 0.75, 12);
            let q = bend(
                &[
                    at(0., 0., 9.),
                    at(0., 0., 21.),
                    at(0., 8., 21.),
                    at(0., 8., 13.),
                ],
                3.9,
            );
            m.tube("hole", &q, 0.3, 8);
            for i in 1..q.len() {
                for k in 0..3 {
                    let t = (k as f64 + 0.5) / 3.;
                    let c: P3 = std::array::from_fn(|j| lerp(q[i - 1][j], q[i][j], t));
                    let d = unit(sub(q[i], q[i - 1])).map(|v| v * 0.12);
                    m.tube(
                        "metal",
                        &[sub(c, d), at(c[0] + d[0], c[1] + d[1], c[2] + d[2])],
                        0.52,
                        8,
                    );
                }
            }
            m.tube("metal", &[at(0., 8., 13.2), at(0., 8., 8.4)], 0.7, 12);
            m.tube("metal", &[at(0., 0., 9.4), at(0., 7.4, 9.4)], 0.25, 8);
            m.tube("metal", &[at(0.6, 0., 3.), at(3.6, 0., 3.8)], 0.26, 8);
        }
        // Bridge faucet with cross handles.
        2 => {
            for x in [-4., 4.] {
                m.lathe(
                    "metal",
                    [x, 0.],
                    &[
                        [1.2, 0.],
                        [1.2, 0.3],
                        [0.5, 0.8],
                        [0.5, 3.2],
                        [0.8, 3.6],
                        [0.4, 4.4],
                    ],
                    12,
                );
                m.tube(
                    "metal",
                    &[at(x - 1.4, 0., 4.2), at(x + 1.4, 0., 4.2)],
                    0.24,
                    8,
                );
                m.tube("metal", &[at(x, -1.4, 4.2), at(x, 1.4, 4.2)], 0.24, 8);
            }
            m.tube("metal", &[at(-4., 0., 2.4), at(4., 0., 2.4)], 0.45, 10);
            m.tube(
                "metal",
                &bend(
                    &[
                        at(0., 0., 2.4),
                        at(0., 0., 12.),
                        at(0., 7., 12.),
                        at(0., 7., 9.),
                    ],
                    3.,
                ),
                0.45,
                10,
            );
        }
        // Low single lever with a pull-out spout.
        3 => {
            m.lathe(
                "metal",
                [0., 0.],
                &[[1.3, 0.], [1.3, 0.3], [1., 0.6], [0.9, 5.6], [0.5, 6.2]],
                14,
            );
            m.tube("metal", &[at(0., 0.2, 4.), at(0., 8.6, 8.)], 0.62, 10);
            m.tube("metal", &[at(0., 8.2, 7.9), at(0., 8.9, 6.6)], 0.7, 10);
            m.tube("metal", &[at(0., 0., 6.), at(0., -2.4, 8.4)], 0.28, 8);
        }
        // Square section arch.
        4 => {
            m.block("metal", [-1., 1.], [-1., 1.], [0., 0.4]);
            m.block("metal", [-0.6, 0.6], [-0.6, 0.6], [0.3, 14.]);
            m.block("metal", [-0.6, 0.6], [-0.6, 8.6], [13., 14.2]);
            m.block("metal", [-0.6, 0.6], [7.4, 8.6], [9.6, 13.2]);
            m.block("metal", [0.5, 3.], [-0.3, 0.3], [4., 4.5]);
        }
        // Tapered body and curved neck.
        _ => {
            m.lathe(
                "metal",
                [0., 0.],
                &[
                    [1.5, 0.],
                    [1.3, 0.5],
                    [0.8, 2.5],
                    [0.7, 6.],
                    [0.9, 7.],
                    [0.5, 7.8],
                ],
                16,
            );
            m.tube(
                "metal",
                &bend(
                    &[
                        at(0., 0., 7.),
                        at(0., 0.8, 13.),
                        at(0., 7.6, 14.),
                        at(0., 8.4, 9.),
                    ],
                    4.,
                ),
                0.46,
                10,
            );
            m.tube("metal", &[at(0., 8.4, 9.4), at(0., 8.5, 7.6)], 0.6, 10);
            m.lathe(
                "metal",
                [4.6, 0.],
                &[[1.1, 0.], [0.7, 0.6], [0.6, 2.], [0.8, 2.6], [0.3, 3.]],
                12,
            );
            m.tube("metal", &[at(4.6, 0., 2.6), at(7.4, 0., 3.4)], 0.24, 8);
        }
    });
}
#[derive(Clone, Copy)]
struct Sink {
    w: f64,
    d: f64,
    h: f64,
    /// Bowl widths, from left to right. Zero depth is a drainboard.
    bowls: &'static [(f64, f64)],
    /// Projection of the apron in front of the bowls.
    apron: f64,
    /// Deck for the faucet, behind the bowls.
    deck: f64,
    faucet: Option<usize>,
}
fn kitchen_sink(m: &mut Mesh, s: Sink) {
    let total: f64 = s.bowls.iter().map(|b| b.0).sum();
    let mut x = -s.w * 0.5;
    let y = [s.deck, s.d - s.apron];
    for (share, deep) in s.bowls {
        let w = s.w * share / total;
        if *deep > 0. {
            bowl(
                m,
                "sink",
                [x, x + w],
                y,
                [s.h * (1. - deep), s.h],
                0.7,
                [99., 14.],
            );
        } else {
            m.block("sink", [x, x + w], y, [s.h - 0.8, s.h - 0.3]);
            for t in spread(y[0] + 2., y[1] - 2., 1.6) {
                m.block(
                    "sink",
                    [x + 1., x + w],
                    [t - 0.25, t + 0.25],
                    [s.h - 0.35, s.h],
                );
            }
        }
        x += w;
    }
    if s.deck > 0. {
        m.block(
            "sink",
            [-s.w * 0.5, s.w * 0.5],
            [0., s.deck],
            [s.h - 0.6, s.h],
        );
    }
    if s.apron > 0. {
        m.soft(
            "sink",
            [-s.w * 0.5, s.w * 0.5],
            [y[1] - 0.1, s.d],
            [0., s.h],
            0.6,
        );
    }
    if let Some(kind) = s.faucet {
        let y = if s.deck > 0. { s.deck * 0.5 } else { -2.4 };
        kitchen_faucet(m, kind, at(0., y, s.h + if s.deck > 0. { 0. } else { 1.3 }));
    }
}
fn kitchen_sinks(c: &mut Catalog<'_>, row: Row) {
    let n = row.name;
    let tap = || {
        x_item(row, KITCHEN)
            .words("faucet,kitchen,tap,sprayer,sink")
            .raised(36.)
            .supply(20.)
            .cost(320.)
    };
    if row.folder.contains("Faucets-Kitchen") {
        let kind = match n {
            "160-Rabs Koi Kitchen Sink Faucet" => 5,
            "ATH-KF Arthur Kitchen Faucet" => 2,
            "Bellera Kitchen Faucet" => 3,
            "Gooseneck Faucet" => 0,
            "Modern Faucet Industrial Sprayer" => 1,
            "VLT-KF Voltaire Kitchen Faucet" => 4,
            "Rabs Air Gap" => {
                return put(
                    c,
                    x_item(row, KITCHEN)
                        .words("air gap,dishwasher,kitchen,sink")
                        .raised(36.)
                        .cost(25.),
                    |m| {
                        m.lathe(
                            "metal",
                            [0., 0.],
                            &[
                                [0.95, 0.],
                                [0.95, 0.3],
                                [0.85, 0.4],
                                [0.85, 2.3],
                                [0.6, 2.6],
                            ],
                            16,
                        );
                        for x in [-0.4, 0., 0.4] {
                            m.block("hole", [x - 0.08, x + 0.08], [0.5, 0.88], [1.2, 2.]);
                        }
                    },
                )
            }
            "Rabs Kohler Purist Ceiling Mount" => {
                let it = tap()
                    .ceiling()
                    .raised(50.)
                    .words("faucet,ceiling,pot filler,kitchen,tap");
                return put(c, it, |m| {
                    coin(m, "metal", at(0., 0., 45.6), at(0., 0., 46.), 1.6);
                    m.rod("metal", at(0., 0., 8.), at(0., 0., 45.8), 0.45);
                    m.tube("metal", &[at(0., 0., 0.), at(0., 0., 8.4)], 0.75, 14);
                    m.tube("metal", &[at(0., 0., 6.4), at(3., 0., 6.4)], 0.26, 8);
                });
            }
            "The 80 Dollar Side Spray" => {
                return put(
                    c,
                    tap().cost(80.).words("side spray,sprayer,kitchen,sink"),
                    |m| {
                        m.lathe(
                            "metal",
                            [0., 0.],
                            &[[1., 0.], [1., 0.3], [0.6, 0.6], [0.55, 1.8]],
                            14,
                        );
                        m.lathe(
                            "metal",
                            [0., 0.],
                            &[[0.42, 1.7], [0.5, 4.], [0.65, 6.], [0.4, 6.4]],
                            12,
                        );
                        m.tube("metal", &[at(0., 0.1, 5.6), at(0., 1.7, 5.3)], 0.5, 10);
                        m.tube("hole", &[at(0., 1.65, 5.31), at(0., 1.76, 5.28)], 0.38, 10);
                        m.tube("hole", &[at(0., -0.5, 4.8), at(0., -0.9, 3.6)], 0.16, 6);
                    },
                );
            }
            _ => unknown(row),
        };
        return put(c, tap(), |m| {
            kitchen_faucet(m, kind, [0.; 3]);
            if kind == 5 {
                m.lathe(
                    "metal",
                    [-4.6, 0.],
                    &[[0.9, 0.], [0.6, 0.5], [0.5, 2.], [0.7, 4.], [0.3, 4.6]],
                    12,
                );
            }
        });
    }
    const ONE: &[(f64, f64)] = &[(1., 1.)];
    const TWO: &[(f64, f64)] = &[(1., 1.), (1., 1.)];
    let base = Sink {
        w: 32.,
        d: 18.,
        h: 9.,
        bowls: ONE,
        apron: 0.,
        deck: 0.,
        faucet: None,
    };
    let (s, slot) = match n {
        "168-Rabs Sink Faucet and Chop Combo" => (
            Sink {
                w: 33.,
                faucet: Some(0),
                ..base
            },
            "metal-stainless",
        ),
        "195-Rabs Custom Sink and Faucet-Offset" => (
            Sink {
                w: 36.,
                bowls: &[(0.62, 1.), (0.38, 0.7)],
                faucet: Some(3),
                ..base
            },
            "metal-stainless",
        ),
        "Rabs Modern Industrial Kitchen Sink and Faucet Combo" => (
            Sink {
                w: 30.,
                h: 10.,
                apron: 0.6,
                faucet: Some(1),
                ..base
            },
            "metal-stainless",
        ),
        "Ikea Apron Sink" => (
            Sink {
                w: 32.6,
                d: 26.,
                h: 8.,
                bowls: TWO,
                apron: 2.,
                deck: 4.,
                ..base
            },
            "porcelain-white",
        ),
        "K-5664 Whitehaven Apron Front Sink" => (
            Sink {
                w: 32.7,
                d: 21.6,
                h: 9.6,
                apron: 1.4,
                ..base
            },
            "porcelain-white",
        ),
        "156-Double Undermount Sink" => (Sink { bowls: TWO, ..base }, "metal-stainless"),
        "157-Dual Size Basin" => (
            Sink {
                bowls: &[(0.62, 1.), (0.38, 0.75)],
                ..base
            },
            "metal-stainless",
        ),
        "158-Single Basin Kitchen" => (Sink { w: 28., ..base }, "metal-stainless"),
        "159-Oblong (undermount) Sink" => (
            Sink {
                w: 26.,
                d: 15.,
                h: 8.,
                ..base
            },
            "metal-stainless",
        ),
        "Apron Front Sink" => (
            Sink {
                w: 30.,
                d: 20.,
                h: 10.,
                apron: 1.2,
                ..base
            },
            "porcelain-white",
        ),
        "BOHOLMEN Sink with BAGVIK Faucet" => (
            Sink {
                w: 35.4,
                d: 19.7,
                h: 7.,
                bowls: &[(0.5, 1.), (0.5, 0.)],
                deck: 2.8,
                faucet: Some(3),
                ..base
            },
            "metal-stainless",
        ),
        "HANA - PMR GEO" => (
            Sink {
                w: 24.,
                d: 20.,
                h: 9.,
                deck: 3.,
                ..base
            },
            "stone-granite-black",
        ),
        "IWS-4 - Ideal Workstation" => (
            Sink {
                w: 49.,
                d: 22.,
                h: 10.,
                ..base
            },
            "metal-stainless",
        ),
        "IWW 4D - Ideal Work&WashStation 4' Double Bowl Sink" => (
            Sink {
                w: 49.,
                d: 22.,
                h: 10.,
                bowls: &[(0.65, 1.), (0.35, 1.)],
                ..base
            },
            "metal-stainless",
        ),
        "K-3171 Undertone Under-Mount Kitchen Sink" => (
            Sink {
                w: 31.5,
                d: 18.,
                h: 9.5,
                bowls: TWO,
                ..base
            },
            "metal-stainless",
        ),
        "K-3361-4 Staccato Top-Mount Kitchen Sink" => (
            Sink {
                w: 33.,
                d: 22.,
                h: 8.3,
                bowls: &[(0.6, 1.), (0.4, 0.8)],
                deck: 3.4,
                ..base
            },
            "metal-stainless",
        ),
        "K-3388 Poise Under-Mount Kitchen Sink" => (
            Sink {
                w: 32.,
                d: 18.,
                h: 9.6,
                bowls: &[(0.42, 0.7), (0.58, 1.)],
                ..base
            },
            "metal-stainless",
        ),
        "K-3822-3 Vault Top-Mount/Under-Mount Kitchen Sink" => (
            Sink {
                w: 33.,
                d: 22.,
                h: 9.3,
                bowls: TWO,
                deck: 3.2,
                ..base
            },
            "metal-stainless",
        ),
        "K-3823-1 Vault Top-Mount/Under-Mount Kitchen Sink" => (
            Sink {
                w: 33.,
                d: 22.,
                h: 9.3,
                bowls: &[(0.6, 1.), (0.4, 0.8)],
                deck: 3.2,
                ..base
            },
            "metal-stainless",
        ),
        "K-3891 Staccato Under-Mount Kitchen Sink" => (
            Sink {
                w: 32.,
                d: 18.3,
                h: 8.3,
                bowls: &[(0.55, 1.), (0.45, 0.8)],
                ..base
            },
            "metal-stainless",
        ),
        "K-5282 Strive Under-Mount Kitchen Sink" => (
            Sink {
                w: 29.,
                d: 18.3,
                h: 9.3,
                ..base
            },
            "metal-stainless",
        ),
        "K-5416 Strive, Self-Trimming, SmartDivide Apron Front Kitchen Sink" => (
            Sink {
                w: 35.5,
                d: 21.3,
                h: 9.3,
                bowls: &[(1., 1.)],
                apron: 1.1,
                ..base
            },
            "metal-stainless",
        ),
        // The two entries of the same model are the two common widths.
        "K-6489 Whitehaven, Self-Trimming Under-Mount Kitchen Sink" => {
            let first = inventory::rows()
                .find(|r| r.kind == row.kind && r.name == n)
                .unwrap()
                .index
                == row.index;
            (
                Sink {
                    w: if first { 35.7 } else { 32.7 },
                    d: 21.6,
                    h: 9.6,
                    apron: 1.6,
                    ..base
                },
                "porcelain-white",
            )
        }
        "Rabs Sink" => (
            Sink {
                w: 24.,
                h: 8.,
                ..base
            },
            "metal-stainless",
        ),
        "Rabs Sink With Countertop" => (
            Sink {
                w: 27.,
                d: 16.,
                h: 8.5,
                faucet: Some(0),
                ..base
            },
            "metal-stainless",
        ),
        "San Francisco Sink" => (
            Sink {
                w: 36.,
                d: 19.,
                h: 10.,
                bowls: &[(0.35, 0.6), (0.65, 1.)],
                ..base
            },
            "stone-granite-black",
        ),
        "The Galley - IWS-2 - Ideal WashStations" => (
            Sink {
                w: 25.,
                d: 22.,
                h: 10.,
                ..base
            },
            "metal-stainless",
        ),
        _ => unknown(row),
    };
    let rim = if s.deck > 0. || s.apron > 1. {
        36.2
    } else {
        34.7
    };
    let it = x_item(row, KITCHEN)
        .words("kitchen,sink,basin,undermount,apron")
        .paint(&[("sink", slot)])
        .raised(((rim - s.h) * 100.).round() / 100.)
        .water(20., 18., 1.5)
        .cost(420. + s.w * 6.);
    put(c, it, |m| {
        kitchen_sink(m, s);
        let h = s.h;
        if n.starts_with("168") {
            m.soft("wood", [3., 16.], [0.8, 17.2], [h + 0.05, h + 1.1], 0.4);
        } else if n.starts_with("K-5416") {
            // Low divider that stops half way up.
            m.soft("sink", [1., 2.], [0.6, s.d - 1.7], [0.9, h * 0.55], 0.3);
        } else if n.contains("Ideal") {
            // Work ledges with a sliding board and a colander tray.
            for y in [[0.6, 1.4], [s.d - 1.4, s.d - 0.6]] {
                m.block(
                    "sink",
                    [-s.w * 0.5 + 0.6, s.w * 0.5 - 0.6],
                    y,
                    [h - 1.6, h - 1.2],
                );
            }
            m.soft(
                "wood",
                [-s.w * 0.5 + 1., -s.w * 0.5 + 10.],
                [0.9, s.d - 0.9],
                [h - 1.2, h - 0.3],
                0.3,
            );
            if s.w > 30. {
                frame_top(
                    m,
                    "accent",
                    [s.w * 0.5 - 12., s.w * 0.5 - 1.],
                    [1., s.d - 1.],
                    [h - 1.25, h - 0.5],
                    0.5,
                );
                for y in spread(3., s.d - 3., 2.) {
                    m.block(
                        "accent",
                        [s.w * 0.5 - 11.7, s.w * 0.5 - 1.3],
                        [y - 0.15, y + 0.15],
                        [h - 1.2, h - 0.95],
                    );
                }
            }
        } else if n == "Rabs Sink With Countertop" {
            // Counter around the bowl, open over the sink.
            let z = [h, h + 1.25];
            m.block("top", [-24., 24.], [-4., 0.3], z);
            m.block("top", [-24., 24.], [15.7, 21.5], z);
            for x in [[-24., -13.2], [13.2, 24.]] {
                m.block("top", x, [0.3, 15.7], z);
            }
        } else if n.starts_with("HANA") {
            coin(
                m,
                "metal",
                at(8., 1.5, h - 0.05),
                at(8., 1.5, h + 0.15),
                0.7,
            );
        }
    });
}

// Kitchen appliances

/// Refrigerator layouts: 0 French door, 1 side by side, 2 top freezer,
/// 3 bottom freezer, 4 one full door.
fn fridge(m: &mut Mesh, w: f64, h: f64, d: f64, kind: usize) {
    let (a, y) = (w * 0.5, d - 2.);
    let foot = 3.;
    m.block("body", [-a + 0.1, a - 0.1], [0., y - 2.4], [foot, h]);
    m.block("hole", [-a + 0.5, a - 0.5], [0.5, y - 3.], [0., foot + 0.1]);
    let door = |m: &mut Mesh, x: P2, z: P2| {
        m.soft(
            "body",
            [x[0] + 0.1, x[1] - 0.1],
            [y - 2.3, y],
            [z[0] + 0.1, z[1] - 0.1],
            0.5,
        );
    };
    let split = |m: &mut Mesh, x: f64, z: P2| {
        door(m, [-a, x], z);
        door(m, [x, a], z);
        let k = [lerp(z[0], z[1], 0.12), lerp(z[0], z[1], 0.88)];
        pull(m, [x - 1.6, k[0]], [x - 1.6, k[1]], y);
        pull(m, [x + 1.6, k[0]], [x + 1.6, k[1]], y);
    };
    let k = a - 3.;
    match kind {
        0 => {
            let z = foot + (h - foot) * 0.36;
            split(m, 0., [z, h]);
            door(m, [-a, a], [foot, z]);
            pull(m, [-k, z - 2.6], [k, z - 2.6], y);
        }
        1 => split(m, -a * 0.18, [foot, h]),
        2 | 3 => {
            let z = foot + (h - foot) * if kind == 2 { 0.68 } else { 0.34 };
            door(m, [-a, a], [foot, z]);
            door(m, [-a, a], [z, h]);
            if kind == 2 {
                pull(m, [a - 2., z - 20.], [a - 2., z - 2.], y);
                pull(m, [a - 2., z + 2.], [a - 2., z + 13.], y);
            } else {
                pull(m, [a - 2., z + 3.], [a - 2., z + 26.], y);
                pull(m, [-k, z - 2.6], [k, z - 2.6], y);
            }
        }
        _ => {
            door(m, [-a, a], [foot, h]);
            pull(m, [a - 2., h * 0.35], [a - 2., h * 0.7], y);
        }
    }
}
fn oven_door(m: &mut Mesh, x: P2, z: P2, y: f64) {
    m.soft("body", x, [y - 1.6, y], z, 0.4);
    let (w, h) = (x[1] - x[0], z[1] - z[0]);
    if h > 9. {
        m.block(
            "screen",
            [x[0] + w * 0.16, x[1] - w * 0.16],
            [y - 0.1, y + 0.08],
            [z[0] + h * 0.18, z[1] - h * 0.3],
        );
    }
    let k = z[1] - (h * 0.13).max(1.2);
    pull(m, [x[0] + 2., k], [x[1] - 2., k], y);
}
fn burner(m: &mut Mesh, x: f64, y: f64, z: f64, r: f64) {
    m.lathe(
        "rubber",
        [x, y],
        &[[r, z], [r, z + 0.3], [r * 0.7, z + 0.7]],
        12,
    );
    m.mark_ring([x, y], r * 1.6);
}
/// Burners under continuous cast grates.
fn cook_surface(m: &mut Mesh, x: P2, y: P2, z: f64, across: usize) {
    let w = (x[1] - x[0]) / across as f64;
    for i in 0..across {
        let (p, q) = (x[0] + w * i as f64, x[0] + w * (i + 1) as f64);
        for t in [0.27, 0.73] {
            burner(m, (p + q) * 0.5, lerp(y[0], y[1], t), z, 1.5);
        }
        for s in [p + 0.3, (p + q) * 0.5 - 0.2, q - 0.7] {
            m.block("grate", [s, s + 0.4], y, [z + 0.9, z + 1.4]);
        }
        for t in [0., 0.27, 0.5, 0.73, 1.] {
            let c = lerp(y[0], y[1] - 0.4, t);
            m.block(
                "grate",
                [p + 0.3, q - 0.3],
                [c, c + 0.4],
                [z + 0.9, z + 1.4],
            );
        }
        for s in [p + 0.3, q - 0.7] {
            for c in [y[0], y[1] - 0.4] {
                m.block("grate", [s, s + 0.4], [c, c + 0.4], [z, z + 1.]);
            }
        }
    }
}
#[derive(Clone, Copy)]
struct Range {
    w: f64,
    /// Heights of the oven doors from the bottom, in inches.
    doors: &'static [f64],
    columns: usize,
    griddle: bool,
    back: f64,
    legs: bool,
}
fn range(m: &mut Mesh, r: Range) {
    let (a, y) = (r.w * 0.5, 25.);
    let foot = if r.legs { 5. } else { 1.5 };
    if r.legs {
        legs(m, "accent", a - 2., [3., y - 4.], foot + 0.1, 0.9, 0.);
    } else {
        m.block("hole", [-a + 0.5, a - 0.5], [0.5, y - 3.], [0., foot + 0.1]);
    }
    m.block("body", [-a, a], [0., y - 1.6], [foot, 35.]);
    m.block("body", [-a, a], [y - 1.8, y + 0.6], [30.6, 35.]);
    knobs(m, r.columns * 2 + 1, a - 3.5, y + 0.6, 32.8);
    let sum: f64 = r.doors.iter().sum();
    let mut z = foot + 0.4;
    for d in r.doors {
        let h = (30.2 - foot - 0.4) * d / sum;
        oven_door(m, [-a + 0.2, a - 0.2], [z, z + h - 0.3], y);
        z += h;
    }
    m.block("steel", [-a, a], [0., y + 0.4], [35., 35.6]);
    let x = if r.griddle {
        [-a + 1., a - 11.5]
    } else {
        [-a + 1., a - 1.]
    };
    cook_surface(m, x, [2., y - 1.5], 35.6, r.columns);
    if r.griddle {
        frame_top(
            m,
            "steel",
            [a - 11., a - 1.],
            [2., y - 1.5],
            [35.5, 36.9],
            0.4,
        );
        m.block("grate", [a - 10.7, a - 1.3], [2.3, y - 1.8], [35.5, 36.2]);
    }
    if r.back > 0. {
        m.block("body", [-a, a], [0., 2.2], [35.5, 36. + r.back]);
        if r.back > 4. {
            m.block(
                "display",
                [-4., 4.],
                [2.1, 2.3],
                [36.6 + r.back * 0.3, 35.2 + r.back],
            );
        }
    }
}
/// Microwave with a keypad on the right. Kind 1 adds a trim kit, 2 a vent
/// grille on top, 3 a drop-down door with a full handle.
fn microwave(m: &mut Mesh, w: f64, h: f64, d: f64, kind: usize) {
    let (a, y) = (w * 0.5, d - 2.);
    let (mut p, mut z) = (a, [0., h]);
    if kind == 1 {
        frame(m, "body", [-a, a], [0., h], 1.8, [y - 0.7, y - 0.1]);
        p -= 1.8;
        z = [1.8, h - 1.8];
    } else if kind == 2 {
        z[1] = h - 2.;
        m.block("body", [-a, a], [0., y - 0.6], [z[1], h]);
        for i in 0..4 {
            let t = z[1] + 0.25 + i as f64 * 0.42;
            m.block("hole", [-a + 1., a - 1.], [y - 0.7, y - 0.5], [t, t + 0.2]);
        }
    }
    m.block("body", [-p + 0.1, p - 0.1], [0., y - 1.2], [z[0], z[1]]);
    if kind == 3 {
        oven_door(m, [-p, p], [z[0], z[1] - 3.2], y);
        m.soft("body", [-p, p], [y - 1.6, y], [z[1] - 3.1, z[1]], 0.3);
        m.block(
            "display",
            [-5., 5.],
            [y - 0.1, y + 0.08],
            [z[1] - 2.4, z[1] - 0.8],
        );
        return;
    }
    let s = p - (w * 0.22).min(6.);
    m.soft("body", [-p, s - 0.1], [y - 1.3, y], z, 0.3);
    let k = (z[1] - z[0]) * 0.16;
    m.block(
        "screen",
        [-p + 1.6, s - 2.4],
        [y - 0.1, y + 0.08],
        [z[0] + k, z[1] - k],
    );
    m.soft("body", [s + 0.1, p], [y - 1.3, y], z, 0.3);
    m.block(
        "display",
        [s + 0.7, p - 0.6],
        [y - 0.1, y + 0.08],
        [z[1] - 2.8, z[1] - 1.2],
    );
    for r in 0..3 {
        for q in 0..3 {
            let x = lerp(s + 0.8, p - 1.3, q as f64 / 2.);
            let t = z[0] + 1.2 + r as f64 * 1.3;
            m.block("accent", [x, x + 0.5], [y - 0.1, y + 0.1], [t, t + 0.7]);
        }
    }
    pull(m, [s - 1., z[0] + 1.], [s - 1., z[1] - 1.], y);
}
fn wine(m: &mut Mesh, w: f64, h: f64, d: f64, shelves: usize) {
    let (a, y) = (w * 0.5, d - 2.);
    m.block("body", [-a, a], [0., 1.], [0., h]);
    for x in [[-a, -a + 1.], [a - 1., a]] {
        m.block("body", x, [1., y - 1.7], [0., h]);
    }
    for z in [[0., 3.], [h - 1.2, h]] {
        m.block("body", [-a + 1., a - 1.], [1., y - 1.7], z);
    }
    for i in 0..shelves {
        let z = lerp(4., h - 6.5, i as f64 / (shelves - 1).max(1) as f64);
        m.block("wood", [-a + 1., a - 1.], [y - 3.4, y - 2.4], [z, z + 0.8]);
        for x in spread(-a + 3.2, a - 3.2, 4.2) {
            m.tube(
                "bottle",
                &[at(x, 3., z + 2.4), at(x, y - 4., z + 2.4)],
                1.5,
                8,
            );
        }
    }
    frame(
        m,
        "accent",
        [-a + 0.05, a - 0.05],
        [3., h - 0.1],
        1.6,
        [y - 1.6, y],
    );
    m.block(
        "glass",
        [-a + 1.5, a - 1.5],
        [y - 1., y - 0.7],
        [4.4, h - 1.6],
    );
    pull(m, [a - 0.9, h * 0.35], [a - 0.9, h * 0.75], y);
}
fn dishwasher(m: &mut Mesh, w: f64, kind: usize) {
    let (a, y) = (w * 0.5, 23.);
    m.block("case", [-a + 0.3, a - 0.3], [0., y - 1.6], [3.5, 33.8]);
    m.block("hole", [-a + 0.3, a - 0.3], [1., y - 3.], [0., 3.6]);
    match kind {
        // Panel with a pocket handle, or older front controls, or bar handles.
        0 => {
            m.soft("body", [-a, a], [y - 1.6, y], [4., 30.4], 0.4);
            m.soft("body", [-a, a], [y - 1.6, y], [31.6, 34.2], 0.3);
            m.block(
                "hole",
                [-a + 0.4, a - 0.4],
                [y - 1.5, y - 0.9],
                [30.3, 31.7],
            );
        }
        1 => {
            m.soft("body", [-a, a], [y - 1.6, y], [4., 28.], 0.4);
            m.block("screen", [-a, a], [y - 1.6, y + 0.3], [28.2, 34.2]);
            for i in 0..5 {
                let x = -a + 3. + i as f64 * 1.7;
                m.block("accent", [x, x + 1.1], [y + 0.2, y + 0.5], [30.6, 31.6]);
            }
            m.tube(
                "accent",
                &[at(a - 4., y + 0.2, 31.2), at(a - 4., y + 1.3, 31.2)],
                1.2,
                12,
            );
        }
        _ => {
            m.soft("body", [-a, a], [y - 1.6, y], [4., 34.2], 0.4);
            pull(m, [-a + 2., 31.], [a - 2., 31.], y);
            if kind == 3 {
                m.block("display", [-3., 3.], [y - 0.1, y + 0.06], [32.6, 33.6]);
            }
        }
    }
}
fn kitchen(c: &mut Catalog<'_>, row: Row) {
    let n = row.name;
    let steel = [("body", "metal-stainless")];
    let unit =
        |words: &'static str, cost: f64| x_item(row, COOKING).words(words).cost(cost).paint(&steel);
    let cold = |cost: f64| unit("refrigerator,fridge,freezer,kitchen,appliance", cost).supply(12.);
    let micro = |z: f64| unit("microwave,oven,kitchen,appliance", 420.).raised(z);
    let oven = |cost: f64| unit("wall oven,oven,built-in,kitchen,appliance", cost);
    let cook = |cost: f64| unit("range,stove,oven,gas,kitchen,appliance", cost).gas();
    let fryer = || {
        unit("air fryer,countertop,kitchen,appliance", 120.)
            .raised(36.)
            .paint(&[("body", "plastic-black")])
    };
    let matte = [("body", "metal-white"), ("accent", "metal-bronze")];
    let r30 = Range {
        w: 29.9,
        doors: &[1.],
        columns: 2,
        griddle: false,
        back: 0.,
        legs: false,
    };
    match n {
        "563-51-C-L Rev-a-shelf Paper Towel Holder" => {
            let it = x_item(row, "Decor/Kitchen/Accessories")
                .words("paper towel,holder,cabinet,kitchen")
                .wall(48.)
                .cost(30.);
            put(c, it, |m| {
                for x in [-6.6, 6.6] {
                    m.block("metal", [x - 0.15, x + 0.15], [0., 4.2], [2.2, 3.4]);
                    coin(
                        m,
                        "metal",
                        at(x - 0.2, 3.6, 2.8),
                        at(x + 0.2, 3.6, 2.8),
                        1.1,
                    );
                }
                m.block("metal", [-6.7, 6.7], [0., 0.2], [2.2, 3.4]);
                m.tube("paper", &[at(-5.5, 3.6, 2.8), at(5.5, 3.6, 2.8)], 2.7, 20);
                m.tube("wood", &[at(-6.5, 3.6, 2.8), at(6.5, 3.6, 2.8)], 0.6, 10);
            });
        }
        "Cushion Top (Sink)" => {
            let it = x_item(row, "Furniture/Dining")
                .words("cushion,bench,seat,upholstery")
                .raised(17.)
                .cost(140.);
            put(c, it, |m| {
                m.soft("upholstery", [-18., 18.], [0., 18.], [0., 3.4], 1.2);
                for x in [-12., -4., 4., 12.] {
                    m.tube("accent", &[at(x, 9., 3.3), at(x, 9., 3.55)], 0.5, 8);
                }
                m.hoop(
                    "accent",
                    &lift(&rounded(-17.95, 17.95, 0.05, 17.95, 1.2, 3), 2.9),
                    0.15,
                    5,
                );
            });
        }
        "RABS RANGE GRIDDLE" => put(
            c,
            cook(260.)
                .raised(36.)
                .words("griddle,range,cooktop,kitchen"),
            |m| {
                frame_top(m, "steel", [-6., 6.], [0., 20.], [0.3, 2.4], 0.3);
                m.block("grate", [-5.75, 5.75], [0.25, 19.75], [0., 1.1]);
                m.block("hole", [-5., 5.], [18.4, 19.4], [1., 1.16]);
                for x in [-5.2, 5.2] {
                    m.tube(
                        "accent",
                        &[at(x, 3., 2.3), at(x, 3., 3.), at(x, 7., 3.), at(x, 7., 2.3)],
                        0.2,
                        6,
                    );
                }
            },
        ),
        "Rabs Sink Drain" => {
            let it = x_item(row, KITCHEN)
                .words("sink,drain,strainer,basket")
                .raised(26.)
                .cost(35.);
            put(c, it, |m| {
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[
                        [0.75, 0.],
                        [0.75, 2.],
                        [1.7, 2.4],
                        [1.7, 3.4],
                        [2.25, 3.6],
                        [2.25, 3.75],
                        [1.6, 3.7],
                        [1.5, 3.],
                    ],
                    20,
                );
                m.tube("metal", &[at(0., 0., 2.9), at(0., 0., 3.9)], 0.3, 8);
                for i in 0..6 {
                    let (s, k) = (TAU * i as f64 / 6.).sin_cos();
                    dot6(
                        m,
                        "hole",
                        at(k * 0.95, s * 0.95, 2.95),
                        at(k * 0.95, s * 0.95, 3.08),
                        0.24,
                    );
                }
            });
        }
        "CAFE DW CDT875P4NW2" => put(
            c,
            unit("dishwasher,kitchen,appliance", 1200.)
                .water(6., 6., 0.75)
                .paint(&matte),
            |m| dishwasher(m, 23.9, 3),
        ),
        "CAFE FRIDGE CYE22TP4MW2" => put(c, cold(3300.).paint(&matte), |m| {
            fridge(m, 35.75, 69.9, 31.25, 0)
        }),
        "CAFE RANGE MODEL CGS750P4MW2" => put(c, cook(3400.).paint(&matte), |m| {
            range(
                m,
                Range {
                    doors: &[0.6, 0.4],
                    ..r30
                },
            )
        }),
        "Rabs GE Cafe 36 Cooktop" => put(
            c,
            cook(1700.).raised(35.8).words("cooktop,gas,burner,kitchen"),
            |m| cooktop(m, 36., 21., 3),
        ),
        "204-Gas Cooktop" => put(
            c,
            cook(900.).raised(35.8).words("cooktop,gas,burner,kitchen"),
            |m| cooktop(m, 30., 21., 2),
        ),
        "161 old D/W" => put(
            c,
            unit("dishwasher,kitchen,appliance", 500.).water(6., 6., 0.75),
            |m| dishwasher(m, 23.9, 1),
        ),
        "161-D/W" => put(
            c,
            unit("dishwasher,kitchen,appliance", 800.).water(6., 6., 0.75),
            |m| dishwasher(m, 23.9, 0),
        ),
        "Apartment Dishwasher" => put(
            c,
            unit("dishwasher,compact,kitchen,appliance", 650.).water(6., 6., 0.75),
            |m| dishwasher(m, 17.7, 0),
        ),
        "RABS DISHWASHER 2" => put(
            c,
            unit("dishwasher,kitchen,appliance", 950.).water(6., 6., 0.75),
            |m| dishwasher(m, 23.9, 2),
        ),
        "Range and Hood Together" => put(c, cook(2100.), |m| {
            range(m, r30);
            m.place(at(0., 0., 66.), 0., |m| {
                hood(
                    m,
                    Hood {
                        w: 30.,
                        d: 19.,
                        h: 30.,
                        shape: Canopy::Pyramid,
                        island: false,
                    },
                )
            });
        }),
        _ if row.folder.contains("Fridge Folder") => {
            let (w, h, d, kind, cost) = match n {
                "18 inch integrated fridge" => (17.8, 84., 26., 4, 3900.),
                "30 inch integrated Fridge" => (29.8, 84., 26., 3, 5200.),
                "CYE22TP - Counter-Depth French-Door Refrigerator" => {
                    (35.75, 69.9, 31.25, 0, 3300.)
                }
                "CYE22TP - Counter-Depth French-Door Refrigerator (Inserts Into Cabinet)" => {
                    (35.75, 69.9, 31.25, 0, 3300.)
                }
                "LG_Refrigerator with Instaview" => (35.9, 70.3, 33.5, 0, 2900.),
                "SIDE BY SIDE REFRIGERATOR" => (36., 69., 33., 1, 1600.),
                "Sub Zero BI-36S-S-PH" => (36., 84., 26., 1, 10500.),
                "Sub-Zero IC-24L-RH" => (24., 84., 26., 4, 7800.),
                "Sub-Zero IC-36R-LH_3ds" => (36., 84., 26., 4, 9200.),
                "Sub-Zero IC-36RH 24LH" => (60., 84., 26., 1, 16500.),
                "Sub-Zero Side-by-Side Refrigerator, 60-inch Overall" => (60., 84., 26., 1, 15500.),
                "TOP BOTTOM FRIDGE" => (29.8, 66., 31., 2, 900.),
                "Vintec_V40-IC2ESS Wine Cooler In Cabinet" => {
                    return put(
                        c,
                        unit("wine,cooler,fridge,cabinet,built-in", 1900.).raised(32.),
                        |m| wine(m, 23.4, 17.9, 23., 2),
                    );
                }
                _ => unknown(row),
            };
            let panel = n.contains("integrated") || n.contains("IC-");
            let mut it = cold(cost);
            if panel {
                it = it.paint(&[("body", "cabinet-white"), ("accent", "metal-black")]);
            }
            if n.contains("Inserts Into") {
                it = it.raised(0.5);
            }
            put(c, it, |m| {
                let (a, y) = (w * 0.5, d - 2.);
                if n == "Sub-Zero IC-36RH 24LH" {
                    // Two columns, 36 and 24 inches wide.
                    m.place(at(-12., 0., 0.), 0., |m| fridge(m, 35.9, h, d, 4));
                    m.place(at(18., 0., 0.), 0., |m| {
                        scaled(m, [-1., 1., 1.], |m| fridge(m, 23.9, h, d, 4))
                    });
                    return;
                }
                if n == "Sub-Zero IC-36R-LH_3ds" {
                    // The left hinge puts the handle on the other side.
                    scaled(m, [-1., 1., 1.], |m| fridge(m, w, h, d, kind));
                    frame(
                        m,
                        "body",
                        [-a + 1.6, a - 1.6],
                        [6., h - 3.],
                        2.2,
                        [y - 0.1, y + 0.4],
                    );
                    return;
                }
                fridge(m, w, h, d, kind);
                if n.starts_with("CYE") {
                    m.block(
                        "screen",
                        [-a + 5., -4.],
                        [y - 0.1, y + 0.08],
                        [h * 0.58, h * 0.76],
                    );
                } else if n.contains("Instaview") {
                    m.block(
                        "screen",
                        [3.6, a - 1.6],
                        [y - 0.1, y + 0.08],
                        [h * 0.42, h * 0.95],
                    );
                } else if n == "SIDE BY SIDE REFRIGERATOR" {
                    m.block(
                        "screen",
                        [-a + 2.6, -a * 0.18 - 3.4],
                        [y - 0.1, y + 0.08],
                        [h * 0.5, h * 0.7],
                    );
                } else if n.contains("60-inch") || n.starts_with("Sub Zero") {
                    m.block("body", [-a, a], [y - 1., y + 0.2], [h, h + 0.6]);
                    let top = if w > 40. { 84.6 } else { 84.6 - 0.1 };
                    for i in 0..5 {
                        let z = top + i as f64 * 0.8;
                        m.run(
                            "steel",
                            &[[y - 2., z], [y, z], [y - 0.4, z + 0.5], [y - 2., z + 0.5]],
                            -a + 0.5,
                            a - 0.5,
                        );
                    }
                    if w < 40. {
                        // Professional handle bosses.
                        for z in [h * 0.2, h * 0.8] {
                            m.block(
                                "accent",
                                [-a * 0.18 - 2.6, -a * 0.18 + 2.6],
                                [y - 0.1, y + 0.3],
                                [z - 1., z + 1.],
                            );
                        }
                    }
                } else if n.contains("integrated") || n.contains("24L") {
                    let z = if kind == 3 { 3. + (h - 3.) * 0.34 } else { 3. };
                    frame(
                        m,
                        "body",
                        [-a + 1., a - 1.],
                        [z + 4., h - 1.],
                        2.2,
                        [y - 0.1, y + 0.4],
                    );
                }
            });
        }
        "Rabs Stackable Laundry" => put(c, stack_item(row), |m| stacked(m, 24., 24., 66.)),
        "CWB713P2NS1 - Built-In Microwave/Convection Oven" => put(c, micro(48.).cost(1500.), |m| {
            microwave(m, 29.75, 19.4, 22., 3)
        }),
        "MCES Built-in Microwave" => put(c, micro(50.), |m| microwave(m, 24., 15.5, 18., 1)),
        "Rabs-Microwave With Trim Kit" => put(c, micro(50.), |m| microwave(m, 27., 18.4, 19., 1)),
        "Whirlpool Slim Microwave" => put(c, micro(60.), |m| microwave(m, 29.9, 10.3, 18.3, 2)),
        "MW Jenn Aire 24\" Built-In" => put(c, micro(50.).cost(1500.), |m| {
            microwave(m, 23.9, 17.9, 21., 3)
        }),
        "MW Miele 24\" Built-In" => put(
            c,
            micro(50.).cost(1800.).paint(&[("body", "ceramic-black")]),
            |m| microwave(m, 23.4, 17.9, 22.5, 3),
        ),
        "Generic Microwave Built-In" => put(c, micro(50.), |m| microwave(m, 29.9, 17.5, 18., 1)),
        "MDD30CM/B/TH - 30\" E Series Contemporary Drop-Down Door Microwave Oven" => {
            put(c, micro(48.).cost(2400.), |m| {
                microwave(m, 29.9, 19.9, 23., 3)
            })
        }
        "MW Jenn Aire Built-In" => put(c, micro(50.).cost(1600.), |m| {
            microwave(m, 29.8, 19., 21., 3)
        }),
        "MW Kitchenaid Built-In" => put(c, micro(50.).cost(1300.), |m| {
            microwave(m, 29.8, 19., 20., 1)
        }),
        "WD Jenn Aire" | "WD Kitchenaid" => {
            let jenn = n.contains("Jenn");
            put(
                c,
                unit("warming drawer,oven,kitchen,appliance", 1300.).raised(24.),
                |m| {
                    let (w, h) = if jenn { (29.8, 10.4) } else { (29.9, 10.) };
                    m.block(
                        "body",
                        [-w * 0.5 + 0.8, w * 0.5 - 0.8],
                        [0., 20.5],
                        [0.3, h - 0.3],
                    );
                    oven_door(
                        m,
                        [-w * 0.5, w * 0.5],
                        [0., if jenn { h } else { h - 1.8 }],
                        22.,
                    );
                    if !jenn {
                        m.block("body", [-w * 0.5, w * 0.5], [20.4, 21.8], [h - 1.7, h]);
                        m.block("display", [-3., 3.], [21.7, 21.9], [h - 1.3, h - 0.4]);
                    }
                },
            );
        }
        "Generic Microwave Countertop" => put(c, micro(36.).cost(180.), |m| {
            microwave(m, 21., 12., 17., 0);
            for x in [-9., 9.] {
                for y in [2., 13.] {
                    m.tube("hole", &[at(x, y, -0.5), at(x, y, 0.1)], 0.6, 8);
                }
            }
        }),
        "CVM521P2MS1 - Over-the-Range Microwave Oven" => {
            put(c, micro(66.).wall(66.).cost(900.), |m| {
                microwave(m, 29.9, 17., 17., 2)
            })
        }
        "DMOR205 Microwave Hood" => put(c, micro(66.).wall(66.), |m| {
            microwave(m, 29.8, 16.4, 16.5, 2);
            m.block("hole", [-12., -2.], [3., 11.], [-0.2, 0.1]);
            m.block("hole", [2., 12.], [3., 11.], [-0.2, 0.1]);
        }),
        _ if row.folder.contains("Under Cabinet(Microwaves)") => {
            let (w, h, d, kind) = match n {
                "GE Monogram ZSA2201RSS" => (23.8, 13.8, 14., 3),
                "GE Profile JVM1790SK" => (29.9, 16.5, 17.5, 2),
                "GE SpaceMaker" => (29.8, 15.8, 15., 2),
                "Generic Microwave Under Cabinet" => (24., 13., 15., 0),
                "MW Jenn Aire Under Cabinet" => (29.8, 17., 17., 3),
                _ => unknown(row),
            };
            put(c, micro(54.).wall(54.), |m| {
                microwave(m, w, h, d, kind);
                if n == "GE SpaceMaker" {
                    m.block("light", [-3., 3.], [4., 6.], [-0.12, 0.1]);
                }
            });
        }
        "Rabs Air Fryer" => {
            // The two folders show a drawer fryer and an oven style fryer.
            let drawer = row.folder.contains("Countertop Items");
            put(c, fryer(), |m| {
                if drawer {
                    let r =
                        |k: f64, z: f64| lift(&rounded(-5.4 + k, 5.4 - k, k, 12. - k, 3., 4), z);
                    m.loft(
                        "body",
                        &[r(0.5, 0.), r(0., 1.), r(0., 7.), r(0.6, 11.), r(1.8, 12.4)],
                        false,
                    );
                    m.soft("body", [-4., 4.], [11., 12.6], [1.2, 7.], 0.6);
                    m.soft("accent", [-0.9, 0.9], [12.4, 16.], [3.6, 5.2], 0.4);
                    m.tilt(at(0., 11.6, 9.), 0.2, |m| {
                        coin(m, "display", at(0., 0., 0.), at(0., 0.4, 0.), 1.7)
                    });
                } else {
                    m.soft("body", [-7., 7.], [0., 13.], [0.6, 14.], 1.);
                    m.block("screen", [-5.4, 5.4], [12.9, 13.2], [2.6, 10.]);
                    m.block("display", [-4., 4.], [12.9, 13.15], [11., 12.8]);
                    pull(m, [-4.6, 9.2], [4.6, 9.2], 13.1);
                    legs(m, "hole", 5.6, [1.6, 11.4], 0.7, 0.5, 0.);
                }
            });
        }
        "24 Inch Single Wall Oven" => {
            put(c, oven(1800.).raised(30.), |m| wall_oven(m, 23.8, 1, 24.))
        }
        "30\" Double Oven" => put(c, oven(3300.).raised(16.), |m| wall_oven(m, 29.8, 2, 50.)),
        "DO30PE/S/PH - 30\" E Series Professional Built-In Double Oven" => {
            put(c, oven(7200.).raised(16.), |m| {
                wall_oven(m, 29.9, 2, 50.6);
                knobs(m, 2, 11.5, 23., 48.6);
            })
        }
        "Oven For Quick Tool - 27\" Double Wall Oven with Convection" => {
            put(c, oven(3000.).raised(16.), |m| wall_oven(m, 26.8, 2, 50.))
        }
        "162- 30\" Gas Double-Oven Range with Convection" => put(c, cook(2300.), |m| {
            range(
                m,
                Range {
                    doors: &[0.62, 0.38],
                    back: 6.,
                    ..r30
                },
            )
        }),
        "162-30 Inch 4 Burner Range" => put(c, cook(1000.), |m| range(m, r30)),
        "163 - 30\" Gas Range with Convection" => put(c, cook(1500.), |m| {
            range(
                m,
                Range {
                    doors: &[0.25, 0.75],
                    back: 1.5,
                    ..r30
                },
            )
        }),
        "163-Range with back controls" => put(c, cook(900.), |m| {
            range(
                m,
                Range {
                    doors: &[0.25, 0.75],
                    back: 9.,
                    ..r30
                },
            )
        }),
        "Rabs La Cornue 1908 Range" => {
            let it = cook(11500.).paint(&[("body", "metal-black"), ("accent", "metal-brass")]);
            put(c, it, |m| {
                let r = Range {
                    w: 43.,
                    doors: &[1.],
                    columns: 3,
                    griddle: true,
                    back: 3.,
                    legs: true,
                };
                range(m, r);
                // Brass corner beads and a towel rail.
                for x in [-21.4, 21.4] {
                    m.tube("accent", &[at(x, 25.2, 5.), at(x, 25.2, 35.)], 0.4, 8);
                }
                pull(m, [-19., 29.6], [19., 29.6], 25.6);
            });
        }
        "ZGP366NTSS - 36\" Gas Range" => put(c, cook(5200.), |m| {
            range(
                m,
                Range {
                    w: 35.9,
                    columns: 3,
                    back: 3.,
                    legs: true,
                    ..r30
                },
            )
        }),
        "Cafe Wine Fridge For Quick Tools" => put(
            c,
            unit("wine,cooler,fridge,beverage,appliance", 1600.)
                .paint(&[("accent", "metal-bronze")]),
            |m| wine(m, 23.7, 34.2, 25., 4),
        ),
        "Wine Cooler Cabinet Insert" => {
            put(c, unit("wine,cooler,fridge,cabinet,appliance", 700.), |m| {
                wine(m, 14.8, 34., 24., 5)
            })
        }
        "Kitchen Angled Concrete Island" => {
            let it = x_item(row, "Cabinets/Island")
                .words("island,kitchen,concrete,counter,waterfall")
                .island()
                .cost(4200.);
            put(c, it, |m| {
                let q = |x: f64, k: f64, z: f64| {
                    lift(
                        &[
                            [-x + 14. - k, -18.],
                            [x - k, -18.],
                            [x - 14. + k, 18.],
                            [-x + k, 18.],
                        ],
                        z,
                    )
                };
                m.loft("cabinet", &[q(42., 0., 0.), q(42., 0., 33.)], false);
                let top = |k: f64, z: f64| {
                    lift(
                        &[
                            [-36. - k, -21.],
                            [50. + k, -21.],
                            [36. + k, 23.],
                            [-50. - k, 23.],
                        ],
                        z,
                    )
                };
                m.loft("concrete", &[top(0., 33.), top(0., 36.)], false);
                m.loft(
                    "concrete",
                    &[
                        lift(&[[36., -21.], [50., -21.], [36., 23.], [32., 23.]], 0.),
                        lift(&[[40., -21.], [50., -21.], [36., 23.], [26., 23.]], 33.1),
                    ],
                    false,
                );
            });
        }
        "Rabs Vector Cab" => {
            let it = x_item(row, "Cabinets/Kitchen Models")
                .words("cabinet,angled,corner,kitchen,base")
                .cost(650.);
            put(c, it, |m| {
                let q = [[-18., 0.], [18., 0.], [18., 12.], [6., 24.], [-18., 24.]];
                m.prism("cabinet", &inset(&q, 2.), 0., 4.1);
                m.prism("cabinet", &q, 4., 34.5);
                m.block("cabinet", [-17.6, 5.4], [24., 24.7], [4.4, 34.1]);
                m.rod("metal", at(-3., 25.6, 17.), at(-3., 25.6, 27.), 0.22);
                m.place(at(12., 18., 0.), -FRAC_PI_4, |m| {
                    m.block("cabinet", [-7.8, 7.8], [0., 0.7], [4.4, 34.1]);
                    m.rod("metal", at(-5.6, 1.6, 17.), at(-5.6, 1.6, 27.), 0.22);
                });
            });
        }
        "Rabs West Elm Barden Bar Stool" => {
            let it = x_item(row, "Furniture/Dining")
                .words("stool,bar,counter,seat,kitchen")
                .island()
                .cost(320.);
            put(c, it, |m| {
                m.soft("leather", [-8.5, 8.5], [-8., 8.], [28., 31.], 1.4);
                legs(m, "wood", 6.6, [-6.2, 6.2], 28.2, 0.65, 1.8);
                for z in [9., 20.] {
                    let k = 6.6 + 1.8 * (1. - z / 28.2);
                    rail(m, "metal", [-k, k], [-k + 0.4, k - 0.4], z, 0.32);
                }
                // Low curved back.
                m.prism(
                    "leather",
                    &strip([0., 0.], 8.2, 9.3, PI * 1.12, PI * 1.88, 10),
                    34.,
                    39.,
                );
                for x in [-5., 5.] {
                    m.tube("wood", &[at(x, -7., 28.5), at(x, -7.6, 35.)], 0.5, 8);
                }
            });
        }
        _ => unknown(row),
    }
}
fn cooktop(m: &mut Mesh, w: f64, d: f64, across: usize) {
    let a = w * 0.5;
    m.soft("steel", [-a, a], [0., d], [0., 0.6], 0.8);
    cook_surface(m, [-a + 1.2, a - 1.2], [1., d - 4.6], 0.58, across);
    for i in 0..across * 2 - 1 {
        let x = (i as f64 - (across as f64 - 1.)) * 3.2;
        m.tube(
            "accent",
            &[at(x, d - 2.3, 0.55), at(x, d - 2.3, 1.6)],
            0.8,
            10,
        );
    }
}
fn wall_oven(m: &mut Mesh, w: f64, n: usize, h: f64) {
    let (a, y) = (w * 0.5, 23.);
    m.block("body", [-a + 0.8, a - 0.8], [0., y - 1.5], [0.2, h - 0.2]);
    m.block("body", [-a, a], [y - 1.6, y], [h - 4., h]);
    m.block("display", [-5., 5.], [y - 0.1, y + 0.08], [h - 3., h - 1.]);
    let l = (h - 4.2) / n as f64;
    for i in 0..n {
        let z = i as f64 * l;
        oven_door(m, [-a, a], [z, z + l - 0.3], y);
    }
}

// Hoods

#[derive(Clone, Copy, PartialEq)]
enum Canopy {
    Pyramid,
    Flat,
    Glass,
    Flare,
    Barrel,
    Box,
    Taper,
}
#[derive(Clone, Copy)]
struct Hood {
    w: f64,
    d: f64,
    h: f64,
    shape: Canopy,
    island: bool,
}
fn hood(m: &mut Mesh, s: Hood) {
    let y0 = if s.island { -s.d * 0.5 } else { 0. };
    let (a, h) = (s.w * 0.5, s.h);
    let mid = |d: f64| {
        if s.island {
            [-d * 0.5, d * 0.5]
        } else {
            [0., d]
        }
    };
    let ring = |w: f64, d: f64, z: f64| lift(&rect(-w * 0.5, w * 0.5, mid(d)[0], mid(d)[1]), z);
    let stack = |m: &mut Mesh, w: f64, d: f64, z: f64| {
        m.loft("body", &[ring(w, d, z), ring(w, d, h)], false)
    };
    match s.shape {
        Canopy::Pyramid => {
            m.loft(
                "body",
                &[
                    ring(s.w, s.d, 0.),
                    ring(s.w, s.d, 2.4),
                    ring(11., 10., h * 0.42),
                ],
                false,
            );
            stack(m, 11., 10., h * 0.42 - 0.1);
        }
        Canopy::Flat => {
            m.loft("body", &[ring(s.w, s.d, 0.), ring(s.w, s.d, 2.5)], false);
            stack(m, 12., 10., 2.4);
        }
        Canopy::Glass => {
            m.loft(
                "body",
                &[
                    ring(s.w * 0.62, s.d * 0.7, 0.),
                    ring(s.w * 0.62, s.d * 0.7, 2.),
                ],
                false,
            );
            // Bowed glass wing over the steel box.
            let mut q: Vec<P2> = (0..=10)
                .map(|i| lerp(-1., 1., i as f64 / 10.))
                .map(|t| [t * a, 3.8 - t * t * 3.])
                .collect();
            q.extend(
                (0..=10)
                    .map(|i| lerp(1., -1., i as f64 / 10.))
                    .map(|t| [t * a, 4.15 - t * t * 3.]),
            );
            m.face("glass", &q, y0, y0 + s.d);
            stack(m, 11., 10., 1.9);
        }
        Canopy::Flare => {
            let rings: Vec<_> = (0..=7)
                .map(|i| {
                    let t = i as f64 / 7.;
                    let k = (1. - t).powf(2.4);
                    ring(
                        lerp(12., s.w, k),
                        lerp(10., s.d, k),
                        3. + t * (h * 0.75 - 3.),
                    )
                })
                .collect();
            let mut all = vec![ring(s.w, s.d, 0.)];
            all.extend(rings);
            all.push(ring(12., 10., h));
            m.loft("body", &all, false);
        }
        Canopy::Barrel => {
            let mut q = vec![[mid(s.d)[0], 0.], [mid(s.d)[1], 0.]];
            q.extend((0..=8).map(|i| {
                let (v, k) = (FRAC_PI_2 * i as f64 / 8.).sin_cos();
                let end = if s.island { -mid(s.d)[1] } else { 8. };
                [lerp(end, mid(s.d)[1], k), 1.5 + v * h * 0.4]
            }));
            if !s.island {
                q.push([0., 1.5 + h * 0.4]);
            }
            m.run("body", &q, -a, a);
            stack(m, 12., 8., h * 0.3);
        }
        Canopy::Box => {
            m.loft("body", &[ring(s.w, s.d, 0.), ring(s.w, s.d, h)], false);
        }
        Canopy::Taper => {
            let (w, d) = (s.w * 0.62, s.d * 0.66);
            m.loft(
                "body",
                &[ring(s.w, s.d, 0.), ring(s.w, s.d, 5.), ring(w, d, h)],
                false,
            );
        }
    }
    let k = if s.shape == Canopy::Glass { 0.6 } else { 0.9 };
    let (x, y) = (
        a * k - 0.6,
        [y0 + s.d * 0.12, y0 + s.d * if k < 0.8 { 0.6 } else { 0.72 }],
    );
    for x in [[-x, -0.2], [0.2, x]] {
        m.block("rubber", x, y, [-0.15, 0.1]);
    }
    for x in [-a * 0.4, a * 0.4] {
        let y = y0 + s.d * if k < 0.8 { 0.65 } else { 0.86 };
        m.tube(
            "light",
            &[at(x, y, -0.12), at(x, y, 0.1)],
            (s.d * 0.05).min(1.),
            12,
        );
    }
}
fn hoods(c: &mut Catalog<'_>, row: Row) {
    use Canopy::*;
    let n = row.name;
    let island = row.folder.contains("Island");
    let (w, d, h, shape, finish, cost) = match n {
        "HPB3011-4_N Insert Range Hood 30\"" => (28.4, 17., 11., Box, "metal-stainless", 700.),
        "GE Monogram 36\" Island Canopy Glass ZV925SLSS_DC" => {
            (36., 25.6, 34., Glass, "metal-stainless", 2300.)
        }
        "Hotte Centrale 36\" Island Canopy F.910X" => {
            (36., 24., 32., Pyramid, "metal-stainless", 1500.)
        }
        "Jenn-Air 36\" Euro Style Island Canopy JXI8036WS" => {
            (36., 27., 33., Pyramid, "metal-stainless", 2200.)
        }
        "Jenn-Air 36\" Island Canopy Flat JXI8236WS" => {
            (36., 26., 32., Flat, "metal-stainless", 1900.)
        }
        "Jenn-Air 36\" Island Glass Canopy JXI5036WS" => {
            (36., 25., 32., Glass, "metal-stainless", 1800.)
        }
        "Jenn-Air 42\" Euro Style Island Canopy JXI8042WS" => {
            (42., 27., 33., Pyramid, "metal-stainless", 2400.)
        }
        "Rabs Electrolux E36PC75GSS Hood" => (36., 27., 36., Flare, "metal-stainless", 2100.),
        "Rabs Rustic Custom Island Canopy Hood" => (54., 30., 36., Taper, "wood-driftwood", 3800.),
        "GE Caf\u{e9} Wall Hood CV936MSS_DC" => (36., 20., 33., Pyramid, "metal-stainless", 1300.),
        "Hood Exhaust Unit 2" => (30., 20., 6., Box, "metal-stainless", 300.),
        "Jenn-Air 30\" Curved Hood JXT5830ADS" => (30., 20., 30., Barrel, "metal-stainless", 1100.),
        "Kitchen Aid 48\" Wall Canopy with Vent" => {
            (48., 24., 34., Pyramid, "metal-stainless", 2200.)
        }
        "165-36 Wall Mount Range Hood" => (36., 20., 30., Pyramid, "metal-stainless", 800.),
        "165-Rabs Hood 1" => (36., 21., 36., Taper, "paint-white", 1400.),
        "206-Rabs Hood With Hood Insert(Fixture)" => (42., 22., 36., Taper, "cabinet-white", 1900.),
        "Crissair 36\" Wall Canopy Flat CRR079" => (36., 19.7, 32., Flat, "metal-stainless", 1100.),
        "Custom Hood" => (42., 22., 40., Flare, "stucco-white", 2400.),
        "Custom Hood With Liner and Shelves" => (42., 22., 38., Taper, "cabinet-white", 2900.),
        "GE Profile 30\" Wall Canopy PV970NSS_DC" => {
            (30., 19.7, 33., Flat, "metal-stainless", 900.)
        }
        "GE Profile 36\" Wall Canopy PV976NSS_DC" => {
            (36., 19.7, 33., Flat, "metal-stainless", 1000.)
        }
        "Hotte 36\" Decorative Wall Canopy F.904X" => {
            (36., 20., 32., Flare, "metal-stainless", 1400.)
        }
        "Jenn-Air 30\" Euro Style Wall Canopy JXW8030WS" => {
            (30., 22., 33., Pyramid, "metal-stainless", 1300.)
        }
        "Jenn-Air 36\" Euro Style Wall Canopy JXW8036WS" => {
            (36., 22., 33., Pyramid, "metal-stainless", 1400.)
        }
        "Jenn-Air 42\" Euro Style Wall Canopy JXW8042WS" => {
            (42., 22., 33., Pyramid, "metal-stainless", 1600.)
        }
        "Jones Hood" => (48., 24., 42., Taper, "paint-greige", 2600.),
        "Rabs 36\" Copper Hood" => (36., 22., 36., Flare, "metal-copper", 2800.),
        "Rabs 56\" Copper Hood With Liner" => (56., 26., 40., Flare, "metal-copper", 4600.),
        "Rabs Copper Hood Without Liner" => (42., 24., 38., Taper, "metal-copper", 3100.),
        "Rabs Hood(Fixture)" => (36., 20., 34., Box, "paint-white", 1200.),
        "Sharon's Leather and Metal Range Hood" => (48., 24., 38., Taper, "leather-brown", 4200.),
        "Stucco Hood Surround With Hood Insert And Light" => {
            (48., 24., 44., Taper, "stucco-white", 2600.)
        }
        _ => unknown(row),
    };
    let mut it = x_item(row, COOKING)
        .words("range hood,canopy,vent,exhaust,kitchen")
        .paint(&[("body", finish)])
        .cost(cost);
    it = if island {
        it.ceiling().raised(66.)
    } else {
        it.wall(66.)
    };
    if !n.contains("Without Liner") {
        it = it.lamp(600., at(0., if island { 0. } else { d * 0.6 }, -0.5));
    }
    put(c, it, |m| {
        if n.contains("Without Liner") {
            // An open copper shell, so another insert can go inside it.
            let q = |k: f64, z: f64, w: f64, d: f64| {
                lift(&rect(-w * 0.5 + k, w * 0.5 - k, k, d - k), z)
            };
            m.loft(
                "body",
                &[
                    q(0., 0., w, d),
                    q(0., 5., w, d),
                    q(0., h, 26., 16.),
                    q(0.3, h, 26., 16.),
                    q(0.3, 5., w, d),
                    q(0.3, 0., w, d),
                ],
                true,
            );
            for z in [1., 4.] {
                m.block(
                    "accent",
                    [-w * 0.5 - 0.1, w * 0.5 + 0.1],
                    [d - 0.1, d + 0.25],
                    [z - 0.3, z + 0.3],
                );
            }
            return;
        }
        hood(
            m,
            Hood {
                w,
                d,
                h,
                shape,
                island,
            },
        );
        let a = w * 0.5;
        let y0 = if island { -d * 0.5 } else { 0. };
        // Trim that makes each custom hood its own design.
        match n {
            "HPB3011-4_N Insert Range Hood 30\"" => {
                m.block("steel", [-a - 0.8, a + 0.8], [y0, d + 0.8], [0., 0.3]);
                m.tube(
                    "galv",
                    &[at(0., d * 0.5, h), at(0., d * 0.5, h + 3.)],
                    3.5,
                    16,
                );
            }
            "Hood Exhaust Unit 2" => {
                m.run(
                    "body",
                    &[[d - 0.2, 0.], [d + 1.2, 1.], [d + 1.2, 2.], [d - 0.2, 3.4]],
                    -a,
                    a,
                );
                knobs(m, 2, 3., d + 1.1, 1.5);
            }
            "165-Rabs Hood 1" => {
                m.soft("body", [-a - 1., a + 1.], [0., d + 1.], [4.6, 6.4], 0.4);
            }
            "206-Rabs Hood With Hood Insert(Fixture)" => {
                m.soft("wood", [-a - 0.8, a + 0.8], [0., d + 0.8], [0., 4.6], 0.4);
            }
            "Custom Hood" => {
                m.soft("wood", [-a - 0.8, a + 0.8], [0., d + 0.9], [0., 4.], 0.5);
                m.block("body", [-9., 9.], [0., 13.], [h - 1.5, h]);
            }
            "Custom Hood With Liner and Shelves" => {
                m.block("steel", [-a + 2., a - 2.], [2., d - 2.], [-0.3, 0.05]);
                for s in [-1., 1.] {
                    let x = |p: f64, q: f64| {
                        if s > 0. {
                            [a + p, a + q]
                        } else {
                            [-a - q, -a - p]
                        }
                    };
                    m.block("cabinet", x(9., 9.8), [0., 10.], [0., h]);
                    m.block("cabinet", x(0., 9.), [0., 0.5], [0., h]);
                    for z in [0., h * 0.33, h * 0.66, h - 0.9] {
                        m.block("cabinet", x(0., 9.05), [0.5, 10.], [z, z + 0.9]);
                    }
                }
            }
            "Jones Hood" => {
                m.soft("body", [-a - 1.2, a + 1.2], [0., d + 1.2], [0., 3.], 0.5);
                m.soft(
                    "body",
                    [-a * 0.62 - 2., a * 0.62 + 2.],
                    [0., d * 0.66 + 2.],
                    [h - 3., h],
                    0.5,
                );
                for i in -3..=3 {
                    let t = i as f64 / 3.;
                    m.tube(
                        "body",
                        &[
                            at(t * (a - 1.), d, 5.),
                            at(t * (a * 0.62 - 1.), d * 0.66, h - 2.),
                        ],
                        0.3,
                        6,
                    );
                }
            }
            "Rabs 36\" Copper Hood" => {
                m.block("body", [-a - 0.3, a + 0.3], [0., d + 0.3], [0., 1.]);
                for i in 0..9 {
                    let x = lerp(-a + 2., a - 2., i as f64 / 8.);
                    dot6(m, "accent", at(x, d - 0.1, 2.), at(x, d + 0.3, 2.), 0.35);
                }
            }
            "Rabs 56\" Copper Hood With Liner" => {
                m.block("steel", [-a + 3., a - 3.], [3., d - 3.], [-0.4, 0.05]);
                for z in [0., 2.4] {
                    m.block("accent", [-a - 0.3, a + 0.3], [0., d + 0.35], [z, z + 0.6]);
                }
            }
            "Rabs Hood(Fixture)" => {
                m.soft("body", [-a - 0.8, a + 0.8], [0., d + 0.8], [0., 4.], 0.4);
                frame(
                    m,
                    "body",
                    [-a + 2., a - 2.],
                    [6., h - 2.],
                    2.4,
                    [d - 0.1, d + 0.5],
                );
            }
            "Sharon's Leather and Metal Range Hood" => {
                for (z, k) in [(0., 0.), (h - 2., 1.)] {
                    let (x, y) = (
                        lerp(a, a * 0.62 + 0.8, k) + 0.4,
                        lerp(d, d * 0.66 + 0.8, k) + 0.4,
                    );
                    m.block("metal", [-x, x], [0., y], [z, z + 2.]);
                }
                for x in [-0.55, 0.55] {
                    let p = |t: f64| {
                        at(
                            x * lerp(a, a * 0.62, t),
                            lerp(d, d * 0.66, t) + 0.1,
                            lerp(5., h - 2., t),
                        )
                    };
                    m.tube("metal", &[p(0.), p(1.)], 0.7, 4);
                    for i in 1..6 {
                        let q = p(i as f64 / 6.);
                        dot6(m, "accent", q, at(q[0], q[1] + 0.9, q[2]), 0.4);
                    }
                }
            }
            "Stucco Hood Surround With Hood Insert And Light" => {
                m.soft("wood", [-a - 1.5, a + 1.5], [0., d + 1.5], [0., 6.], 0.7);
                m.block("steel", [-14., 14.], [4., d - 3.], [-0.4, 0.1]);
            }
            "Rabs Rustic Custom Island Canopy Hood" => {
                for z in [0., 3.8] {
                    m.block(
                        "frame",
                        [-a - 0.3, a + 0.3],
                        [y0 - 0.3, -y0 + 0.3],
                        [z, z + 1.],
                    );
                }
                for x in [-a + 4., 0., a - 4.] {
                    let p = |s: f64| at(x * 0.62, s * d * 0.33, h - 0.6);
                    for s in [-1., 1.] {
                        m.tube("frame", &[at(x, s * d * 0.5, 4.8), p(s)], 0.5, 6);
                    }
                }
            }
            "GE Caf\u{e9} Wall Hood CV936MSS_DC" => knobs(m, 3, 4., d - 0.1, 1.2),
            "Kitchen Aid 48\" Wall Canopy with Vent" => {
                m.block("steel", [-a, a], [0., 1.], [2., h]);
                pull(m, [-a + 2., 1.2], [a - 2., 1.2], d);
            }
            "165-36 Wall Mount Range Hood" => {
                for x in [-1.8, -0.6, 0.6, 1.8] {
                    m.block(
                        "accent",
                        [x - 0.4, x + 0.4],
                        [d - 0.1, d + 0.12],
                        [0.8, 1.5],
                    );
                }
            }
            "Crissair 36\" Wall Canopy Flat CRR079"
            | "Jenn-Air 36\" Island Canopy Flat JXI8236WS" => {
                m.block(
                    "steel",
                    [-6.4, 6.4],
                    [
                        if island { -5.4 } else { 0. },
                        if island { 5.4 } else { 10.4 },
                    ],
                    [h * 0.55, h * 0.55 + 0.3],
                );
                m.block(
                    "display",
                    [-3., 3.],
                    [y0 + d - 0.1, y0 + d + 0.08],
                    [0.8, 1.7],
                );
            }
            _ if n.contains("GE Profile") => {
                m.block("screen", [-4., 4.], [d - 0.1, d + 0.08], [0.6, 1.8]);
            }
            _ if n.contains("Euro Style") => {
                m.block(
                    "steel",
                    [-a - 0.2, a + 0.2],
                    [y0 + d - 0.2, y0 + d + 0.2],
                    [1.9, 2.4],
                );
            }
            _ => {}
        }
    });
}

// Laundry

fn stack_item(row: Row) -> Item {
    x_item(row, LAUNDRY)
        .words("washer,dryer,stacked,laundry,appliance")
        .water(42., 36., 2.)
        .cost(1900.)
}
/// Front loader with a round door. Dryers have no soap drawer.
fn front_loader(m: &mut Mesh, w: f64, d: f64, h: f64, dryer: bool) {
    let (a, y) = (w * 0.5, d - 2.2);
    m.soft("case", [-a, a], [0., y], [0.8, h], 0.8);
    for x in [-a + 2., a - 2.] {
        for y in [2.5, y - 2.5] {
            m.tube("hole", &[at(x, y, 0.), at(x, y, 1.1)], 0.9, 8);
        }
    }
    let (r, z) = (w * 0.31, h * 0.44);
    let ring = |r: f64, y: f64| {
        circle(0., z, r, 18)
            .iter()
            .map(|p| at(p[0], y, p[1]))
            .collect::<Vec<_>>()
    };
    m.loft(
        "accent",
        &[
            ring(r, y - 0.2),
            ring(r, y + 1.),
            ring(r * 0.94, y + 1.5),
            ring(r * 0.76, y + 1.5),
            ring(r * 0.72, y - 0.2),
        ],
        true,
    );
    m.loft(
        "window",
        &[
            ring(r * 0.75, y - 0.1),
            ring(r * 0.75, y + 0.9),
            ring(r * 0.45, y + 2.),
        ],
        false,
    );
    m.block(
        "accent",
        [r * 0.86, r * 1.02],
        [y + 0.9, y + 2.2],
        [z - 2., z + 2.],
    );
    let p = h - 5.2;
    m.block(
        "screen",
        [-a + 0.8, a - 0.8],
        [y - 0.1, y + 0.12],
        [p, h - 0.9],
    );
    m.tube(
        "accent",
        &[at(0., y, p + 2.2), at(0., y + 1.3, p + 2.2)],
        1.3,
        14,
    );
    m.block("display", [3., a - 3.], [y, y + 0.2], [p + 1.2, p + 3.2]);
    if !dryer {
        m.soft(
            "case",
            [-a + 1.2, -4.],
            [y - 0.1, y + 0.5],
            [p + 0.5, p + 3.8],
            0.2,
        );
    }
}
fn stacked(m: &mut Mesh, w: f64, d: f64, h: f64) {
    front_loader(m, w, d, h * 0.5 - 0.3, false);
    m.place(at(0., 0., h * 0.5 - 0.3), 0., |m| {
        front_loader(m, w, d, h * 0.5 + 0.3, true)
    });
}
/// Recessed supply box with two valves and a standpipe.
fn hookup_box(m: &mut Mesh, x: f64, z: f64) {
    m.place(at(x, 0., z), 0., |m| {
        frame(m, "case", [-5.5, 5.5], [0., 8.5], 1., [-3., 0.3]);
        m.block("case", [-4.6, 4.6], [-3., -2.7], [0.9, 7.6]);
        for (x, slot) in [(-2.8, "hot"), (0., "cold")] {
            m.tube("brass", &[at(x, -1.5, 0.8), at(x, -1.5, 4.4)], 0.42, 8);
            m.block(slot, [x - 0.9, x + 0.9], [-1.1, -0.7], [3., 3.5]);
            m.tube("brass", &[at(x, -1.5, 3.2), at(x, -0.9, 3.2)], 0.3, 8);
        }
        m.tube("hole", &[at(3., -1.4, 0.8), at(3., -1.4, 1.4)], 1., 12);
    });
}
fn hookups(m: &mut Mesh, x: f64, z: f64) {
    hookup_box(m, x, z);
    // Dryer receptacle and the vent collar near the floor.
    m.block("case", [x + 9., x + 13.], [0., 0.3], [z + 1., z + 5.5]);
    m.tube(
        "hole",
        &[at(x + 11., 0.2, z + 3.2), at(x + 11., 0.45, z + 3.2)],
        1.1,
        12,
    );
    coin(m, "galv", at(x + 11., 0., 6.), at(x + 11., 1.4, 6.), 2.);
    m.tube(
        "hole",
        &[at(x + 11., 1.3, 6.), at(x + 11., 1.48, 6.)],
        1.8,
        16,
    );
}
fn laundry(c: &mut Catalog<'_>, row: Row) {
    let n = row.name;
    let pair = || {
        x_item(row, LAUNDRY)
            .words("washer,dryer,laundry,appliance,hookup")
            .water(42., 36., 2.)
            .cost(1900.)
    };
    match n {
        "Fixture (Interior)" => put(
            c,
            pair().words("laundry,sink,utility,faucet").cost(420.),
            |m| {
                // Generic interior laundry basin on a cabinet.
                m.block("cabinet", [-12., 12.], [0., 21.], [3.5, 24.]);
                m.block("hole", [-11.5, 11.5], [1., 18.], [0., 3.6]);
                for x in [-5.9, 5.9] {
                    m.block("cabinet", [x - 5.7, x + 5.7], [21., 21.7], [4., 23.6]);
                    let h = x - x.signum() * 4.4;
                    m.rod("metal", at(h, 22.6, 15.), at(h, 22.6, 21.), 0.22);
                }
                bowl(
                    m,
                    "sink",
                    [-12.4, 12.4],
                    [0., 22.],
                    [24., 34.],
                    1.1,
                    [99., 10.],
                );
                m.block("sink", [-12.4, 12.4], [0., 3.6], [33.2, 34.]);
                faucet(m, "single", at(0., 1.8, 34.));
            },
        ),
        "Rabs GE Washer Dryer Combo Ventless" => put(c, pair().cost(2600.), |m| {
            front_loader(m, 28., 32.4, 46.6, false);
            m.block("case", [-13.2, 13.2], [1., 28.], [46.5, 47.4]);
        }),
        // The insert has a trimmed opening instead of an exposed top.
        "Rabs GE Washer Dryer Combo Ventless As Insert" => put(c, pair().cost(2700.), |m| {
            front_loader(m, 28., 32.4, 46.6, false);
            frame(m, "cabinet", [-16., 16.], [-0.1, 49.6], 1.8, [26., 29.6]);
        }),
        "Rabs Laundry Hookups" => {
            let it = x_item(row, PIPES)
                .words("laundry,hookup,washer,box,outlet,dryer vent")
                .wall(0.)
                .supply(42.)
                .cost(180.);
            put(c, it, |m| hookups(m, 0., 36.));
        }
        "Rabs Stacked Laundry With Hookups" => {
            // One entry is a full-size pair, the other a compact pair.
            let first = inventory::rows()
                .find(|r| r.kind == row.kind && r.name == n)
                .unwrap()
                .index
                == row.index;
            let (w, d, h) = if first {
                (27., 31., 77.)
            } else {
                (23.6, 25., 67.)
            };
            put(c, stack_item(row), |m| {
                m.place(at(0., 4., 0.), 0., |m| stacked(m, w, d, h));
                hookups(m, if first { -5. } else { -6. }, h + 3.);
                for (x, k) in [(-7.8, -9.), (-5., -7.)] {
                    hose(
                        m,
                        "rubber",
                        &[
                            at(x, 0.6, h + 4.),
                            at(x, 2., h - 2.),
                            at(k, 2., 30.),
                            at(k, 4.2, 28.),
                        ],
                        0.4,
                    );
                }
            });
        }
        "Rabs Washer Dryer Side By Side With Hookups" => put(c, pair(), |m| {
            for (x, dryer) in [(-13.8, false), (13.8, true)] {
                m.place(at(x, 4., 0.), 0., |m| {
                    front_loader(m, 27., 31., 38.5, dryer)
                });
            }
            hookups(m, -5., 42.);
        }),
        "Washer/Dryer FL Pair" => put(c, pair(), |m| {
            for (x, dryer) in [(-13.8, false), (13.8, true)] {
                m.place(at(x, 0., 0.), 0., |m| {
                    m.soft("case", [-13.5, 13.5], [0., 28.], [0., 13.], 0.6);
                    pull(m, [-6., 9.5], [6., 9.5], 28.);
                    m.place(at(0., 0., 13.), 0., |m| {
                        front_loader(m, 27., 31., 38.5, dryer)
                    });
                });
            }
        }),
        _ => unknown(row),
    }
}

// Mechanical and utility

/// Ceiling register seen from below. Air leaves on three or four sides.
fn register(m: &mut Mesh, w: f64, d: f64, ways: usize, arrows: bool) {
    let (a, b) = (w * 0.5 + 1.2, d * 0.5 + 1.2);
    frame_top(m, "body", [-a, a], [-b, b], [0., 0.62], 1.2);
    // Mounted items hang from their top face, so the duct stays implied.
    m.block(
        "hole",
        [-a + 1.1, a - 1.1],
        [-b + 1.1, b - 1.1],
        [0.55, 0.62],
    );
    let (p, q) = (w * 0.5 - 0.1, d * 0.5 - 0.1);
    let n = ((q * 2. / 1.3) as usize).clamp(2, 5);
    let split = p.min(q * 1.6) * 0.9;
    // Blades across the middle, then short blades toward each open end.
    let left = -p + split * 0.6;
    let right = if ways == 4 { p - split * 0.6 } else { p };
    for i in 0..n {
        let y = lerp(-q + 0.4, q - 0.4, i as f64 / (n - 1) as f64);
        let s = if y > 0. { 0.35 } else { -0.35 };
        let c = [
            [y - 0.06, 0.05],
            [y + 0.06, 0.05],
            [y + 0.06 - s, 0.56],
            [y - 0.06 - s, 0.56],
        ];
        m.run("body", &c, left + 0.2, right - 0.2);
    }
    for (e, s, on) in [(left, -1., true), (right, 1., ways == 4)] {
        if on {
            for i in 0..3 {
                let x = e + s * (0.2 + i as f64 * (split * 0.6 - 0.5) / 2.5);
                let c = [
                    [x - 0.06, 0.05],
                    [x + 0.06, 0.05],
                    [x + 0.06 - s * 0.3, 0.56],
                    [x - 0.06 - s * 0.3, 0.56],
                ];
                m.face("body", &c, -q, q);
            }
        }
    }
    if arrows {
        let mut to = vec![[0., 1.], [0., -1.], [-1., 0.]];
        if ways == 4 {
            to.push([1., 0.]);
        }
        for [u, v] in to {
            let (s, e) = (a * f64::abs(u) + b * f64::abs(v), 5.);
            let tip = [u * (s + e), v * (s + e)];
            m.mark(&[[u * (s + 0.6), v * (s + 0.6)], tip], false, false);
            let k = |t: f64| [tip[0] - u * 1.4 + v * t, tip[1] - v * 1.4 + u * t];
            m.mark(&[k(0.8), tip, k(-0.8)], false, false);
        }
    } else {
        m.mark(&[[-a, -b], [a, b]], false, false);
        m.mark(&[[-a, b], [a, -b]], false, false);
    }
}
fn furnace(m: &mut Mesh, w: f64) {
    let a = w * 0.5;
    m.soft("case", [-a, a], [0., 28.5], [0., 34.], 0.3);
    for z in [[2., 15.], [16., 32.]] {
        m.block("case", [-a + 0.6, a - 0.6], [28.4, 28.9], z);
    }
    for i in 0..5 {
        let z = 26. + i as f64 * 1.1;
        m.block("hole", [-a + 3., a - 3.], [28.8, 28.98], [z, z + 0.4]);
    }
    // Cooling coil case, plenum and the gas and vent connections.
    m.block("galv", [-a + 0.3, a - 0.3], [2., 23.], [34., 54.]);
    m.block("galv", [-a + 1.5, a - 1.5], [3.5, 21.5], [54., 72.]);
    m.tube(
        "case",
        &[at(a - 4., 25.6, 33.8), at(a - 4., 25.6, 72.)],
        1.2,
        10,
    );
    m.tube(
        "grate",
        &bend(
            &[
                at(a - 0.2, 24., 22.),
                at(a + 3., 24., 22.),
                at(a + 3., 24., 44.),
            ],
            1.,
        ),
        0.45,
        8,
    );
    for z in [40., 43.] {
        m.tube(
            "copper",
            &[at(-a + 5., 22.8, z), at(-a + 5., 26., z)],
            0.45,
            8,
        );
    }
}
fn tankless(m: &mut Mesh, w: f64, h: f64, d: f64) {
    let a = w * 0.5;
    m.soft("case", [-a, a], [0., d], [6., 6. + h], 0.7);
    m.block(
        "display",
        [-2.2, 2.2],
        [d - 0.1, d + 0.12],
        [6. + h * 0.3, 8. + h * 0.3],
    );
    m.tube(
        "case",
        &[at(0., d * 0.5, 5.9 + h), at(0., d * 0.5, 10. + h)],
        1.8,
        14,
    );
    for (x, slot) in [
        (-0.7, "hot"),
        (-0.25, "cold"),
        (0.2, "grate"),
        (0.65, "copper"),
    ] {
        let x = x * a;
        m.tube(
            "copper",
            &[at(x, d * 0.5, 0.), at(x, d * 0.5, 6.4)],
            0.45,
            8,
        );
        m.tube(
            slot,
            &[at(x, d * 0.5, 2.6), at(x, d * 0.5 + 1.5, 2.6)],
            0.4,
            8,
        );
    }
}
fn services(c: &mut Catalog<'_>, row: Row) {
    let n = row.name;
    let mech = |words: &'static str, cost: f64| x_item(row, HVAC).words(words).cost(cost);
    let tub = |cost: f64| {
        x_item(row, KITCHEN)
            .words("utility,sink,laundry,tub")
            .water(40., 16., 1.5)
            .cost(cost)
    };
    if row.folder.contains("Registers") {
        let ways = if n.contains('4') && n.ends_with("4-Way") {
            4
        } else {
            3
        };
        let size = n.split(' ').collect::<String>();
        let (d, w) = if size.starts_with("12x12") {
            (12., 12.)
        } else if size.starts_with("4x12") {
            (4., 12.)
        } else if size.starts_with("4x8") {
            (4., 8.)
        } else {
            unknown(row)
        };
        let arrows = row.folder.contains("Arrow");
        let it = mech("register,diffuser,vent,hvac,supply,ceiling", 25. + w)
            .ceiling()
            .paint(&[("body", "metal-white")]);
        return put(c, it, |m| register(m, w, d, ways, arrows));
    }
    match n {
        "18\" w/ Gas Upflow" => put(
            c,
            mech("furnace,gas,upflow,hvac,heating", 2600.).gas(),
            |m| furnace(m, 18.),
        ),
        "24\" w/ Gas Upflow" => put(
            c,
            mech("furnace,gas,upflow,hvac,heating", 3000.).gas(),
            |m| furnace(m, 24.),
        ),
        // The detail version is wider than the symbol suggests by its filter.
        "Mech_24\" w/ Gas Upflow" => put(
            c,
            mech("furnace,gas,upflow,hvac,heating", 3100.).gas(),
            |m| {
                furnace(m, 24.);
                m.block("galv", [-20., -12.], [2., 26.], [0., 18.]);
                m.block("case", [-20.2, -18.6], [1.8, 26.4], [1., 17.]);
            },
        ),
        "Small Window AC" => put(
            c,
            mech("air conditioner,window,ac,cooling", 220.)
                .wall(30.)
                .paint(&[("body", "plastic-white")]),
            |m| {
                m.block("body", [-9.2, 9.2], [-10., 6.], [0., 13.4]);
                m.soft("body", [-9.6, 9.6], [6., 8.], [-0.3, 13.7], 0.5);
                for i in 0..8 {
                    let z = 1. + i as f64;
                    m.block("hole", [-8.6, 8.6], [7.9, 8.1], [z, z + 0.35]);
                }
                m.block("hole", [-8.6, 2.], [7.9, 8.1], [10., 12.8]);
                m.block("display", [3.4, 8.4], [7.9, 8.12], [10.4, 12.6]);
                for x in [[-16., -9.2], [9.2, 16.]] {
                    m.block("case", x, [-0.4, 0.4], [0., 13.4]);
                }
            },
        ),
        "Concentric Vent" => {
            let it = x_item(row, HVAC)
                .words("vent,concentric,flue,intake,exhaust")
                .wall(60.)
                .paint(&[("body", "plastic-white")])
                .cost(90.);
            put(c, it, |m| {
                coin(m, "body", at(0., 0., 4.), at(0., 0.4, 4.), 4.);
                coin(m, "body", at(0., 0.3, 4.), at(0., 5., 4.), 2.3);
                coin(m, "hole", at(0., 4.9, 4.), at(0., 5.1, 4.), 2.1);
                coin(m, "body", at(0., 4., 4.), at(0., 10., 4.), 1.2);
                coin(m, "hole", at(0., 9.9, 4.), at(0., 10.1, 4.), 1.);
                for a in [0., FRAC_PI_2] {
                    let (s, k) = f64::sin_cos(a);
                    let p = |t: f64| at(t * k, 4.6, 4. + t * s);
                    dot6(m, "body", p(-2.2), p(2.2), 0.15);
                }
            });
        }
        "Cover Plate" => {
            let it = x_item(row, PIPES)
                .words("cover plate,access,cleanout,wall")
                .wall(16.)
                .cost(15.);
            put(c, it, |m| {
                m.face("steel", &rounded(-4., 4., 0., 8., 0.6, 4), 0., 0.15);
                for x in [-3.2, 3.2] {
                    for z in [0.8, 7.2] {
                        dot6(m, "accent", at(x, 0.1, z), at(x, 0.24, z), 0.25);
                    }
                }
            });
        }
        "Tankless Water Heater" => {
            let it = x_item(row, PIPES)
                .words("water heater,tankless,gas,plumbing")
                .wall(48.)
                .supply(48.)
                .gas()
                .cost(1300.);
            put(c, it, |m| tankless(m, 18.5, 26., 10.));
        }
        "Mech_Tankless Water Heater" => {
            let it = x_item(row, PIPES)
                .words("water heater,tankless,gas,plumbing")
                .wall(48.)
                .supply(48.)
                .gas()
                .cost(1200.);
            put(c, it, |m| {
                tankless(m, 14., 24., 9.);
                // Expansion tank beside the cabinet.
                m.lathe(
                    "cold",
                    [12., 5.],
                    &[[1., 12.], [3.6, 14.], [3.8, 20.], [3.4, 23.], [0.8, 24.6]],
                    16,
                );
                hose(
                    m,
                    "copper",
                    &[at(12., 5., 12.4), at(12., 5., 2.), at(-1.8, 5., 2.)],
                    0.4,
                );
            });
        }
        "Mech_Large Gas WH" => {
            let it = x_item(row, PIPES)
                .words("water heater,tank,gas,plumbing")
                .supply(60.)
                .gas()
                .cost(1600.);
            put(c, it, |m| {
                m.lathe(
                    "case",
                    [0., 0.],
                    &[[12.6, 0.], [13., 0.6], [13., 58.], [12.4, 59.4], [2., 60.]],
                    28,
                );
                m.lathe("galv", [0., 0.], &[[4.2, 61.6], [2., 63.6], [2., 72.]], 16);
                for i in 0..3 {
                    let (s, k) = (TAU * i as f64 / 3.).sin_cos();
                    dot6(
                        m,
                        "galv",
                        at(k * 3.4, s * 3.4, 59.6),
                        at(k * 3.4, s * 3.4, 62.2),
                        0.15,
                    );
                }
                for (x, slot) in [(-8., "hot"), (8., "cold")] {
                    m.tube("copper", &[at(x, 0., 59.), at(x, 0., 70.)], 0.45, 8);
                    m.tube(slot, &[at(x, 0., 59.4), at(x, 0., 60.6)], 0.8, 8);
                }
                m.soft("rubber", [-2.4, 2.4], [12.4, 15.4], [11., 17.], 0.5);
                m.tube("hot", &[at(0., 15.2, 14.), at(0., 16.2, 14.)], 1.2, 12);
                m.block("hole", [-5., 5.], [12., 13.2], [2.5, 7.]);
                m.tube(
                    "copper",
                    &[at(12.6, 0., 50.), at(14.4, 0., 50.), at(14.4, 0., 6.)],
                    0.4,
                    8,
                );
            });
        }
        "BoschEV200 EV charging station" => {
            let it = x_item(row, "Outdoor/Utilities")
                .words("ev,charger,charging,car,garage")
                .wall(42.)
                .cost(700.);
            put(c, it, |m| {
                let q = |k: f64, y: f64| {
                    rounded(-5.2 + k, 5.2 - k, k, 15. - k, 2.6, 5)
                        .iter()
                        .map(|p| at(p[0], y, p[1]))
                        .collect::<Vec<_>>()
                };
                m.loft(
                    "case",
                    &[q(0.3, 0.), q(0., 0.5), q(0., 4.), q(0.8, 5.)],
                    false,
                );
                m.face("screen", &circle(0., 10., 2.4, 20), 4.9, 5.12);
                for (r, y) in [(5.6, 1.6), (6.4, 2.6), (5.8, 3.6)] {
                    let ring: Vec<P3> = circle(0., 6., r, 20)
                        .iter()
                        .map(|p| at(p[0], y, p[1]))
                        .collect();
                    m.hoop("rubber", &ring, 0.4, 6);
                }
                m.soft("rubber", [4.6, 7.], [4., 7.], [6., 10.], 0.6);
                m.tube("rubber", &[at(5.8, 5.5, 6.4), at(5.8, 5.5, 2.)], 0.6, 8);
            });
        }
        "Utility_Double Basin Laundry Sink" | "Utility_Single Basin Laundry Sink" => {
            let two = n.contains("Double");
            put(
                c,
                tub(if two { 420. } else { 260. }).paint(&[("sink", "plastic-white")]),
                |m| {
                    let a = if two { 20. } else { 12. };
                    let bowls: &[P2] = if two {
                        &[[-20., 0.], [0., 20.]]
                    } else {
                        &[[-12., 12.]]
                    };
                    for x in bowls {
                        bowl(m, "sink", *x, [3., 24.], [20., 34.], 1., [99., 9.]);
                    }
                    m.block("sink", [-a, a], [0., 3.2], [31.5, 34.]);
                    legs(m, "metal", a - 2., [3.6, 21.6], 20.4, 0.7, 0.);
                    faucet(m, "wide", at(0., 1.6, 34.));
                    for x in bowls {
                        let x = (x[0] + x[1]) * 0.5;
                        m.tube("case", &[at(x, 13., 14.), at(x, 13., 20.8)], 0.8, 10);
                        m.tube(
                            "case",
                            &bend(
                                &[
                                    at(x, 13., 14.4),
                                    at(x, 13., 11.),
                                    at(x, 8., 11.),
                                    at(x, 8., 15.),
                                    at(x, 0., 15.),
                                ],
                                1.4,
                            ),
                            0.75,
                            10,
                        );
                    }
                },
            );
        }
        "Utility_Front Loading Clothes Washer" => {
            let it = x_item(row, LAUNDRY)
                .words("washer,laundry,front load,appliance")
                .water(42., 36., 2.)
                .cost(900.);
            put(c, it, |m| front_loader(m, 27., 31., 38.5, false));
        }
        "Utility_Glass Front Clothes Dryer" => {
            let it = x_item(row, LAUNDRY)
                .words("dryer,laundry,glass door,appliance")
                .cost(900.);
            put(c, it, |m| {
                front_loader(m, 27., 31., 38.5, true);
                coin(m, "galv", at(0., -2., 6.), at(0., 0.2, 6.), 2.);
            });
        }
        _ => unknown(row),
    }
}

// Fireplaces

fn firebox(w: f64, h: f64, d: f64, ow: f64, oh: f64, sill: f64, arch: usize) -> Opening {
    Opening {
        w,
        h,
        d,
        ow,
        oh,
        sill,
        arch,
    }
}
fn hearth(c: &mut Catalog<'_>, row: Row) {
    let n = row.name;
    let fire = |cost: f64| {
        x_item(row, BUILT_IN)
            .words("fireplace,mantel,hearth,gas,surround")
            .gas()
            .prop(r#""mantel":true"#)
            .fire(500., at(0., 4., 14.))
            .cost(cost)
    };
    let linear = |cost: f64| {
        x_item(row, LINEAR)
            .words("fireplace,linear,gas,modern,ribbon,insert")
            .gas()
            .fire(420., at(0., 4., 8.))
            .cost(cost)
    };
    let part = |words: &'static str, cost: f64| x_item(row, HEARTHS).words(words).cost(cost);
    // Mantel style, opening, its arch, then the mantel, facing and hearth.
    let classic = |style: usize, ow: f64, oh: f64, arch: usize, m: &mut Mesh, front: usize| {
        let o = firebox(ow + 8., oh + 5., 19., ow, oh - 1., 1., arch);
        m.soft(
            "hearth",
            [-ow * 0.5 - 16., ow * 0.5 + 16.],
            [-0.4, 17.],
            [0., 1.],
            0.3,
        );
        m.place(at(0., 0., 1.), 0., |m| {
            mantel(m, style, ow, oh);
            facing(m, ow, oh);
            o.draw(m, "unit", 16.);
            o.fire(m, 16., 900 + style);
            if front > 0 {
                unit_front(m, &o, front - 1);
            }
        });
    };
    match n {
        "Rabs Fireplace Doors(Inserts Into Wall)" => {
            put(c, part("fireplace,doors,glass,screen", 380.), |m| {
                let o = firebox(40., 32., 2., 36., 28., 1.8, 0);
                unit_front(m, &o, 2);
            })
        }
        "Rabs Fireplace Doors To Cut Into Wall" => {
            put(c, part("fireplace,doors,glass,arched,opening", 420.), |m| {
                // Arched pair with a lined opening behind it.
                let o = firebox(46., 36., 8., 40., 30., 2., 1);
                o.draw(m, "unit", 7.);
                unit_front(m, &o, 2);
            })
        }
        "Fireplace Hole(sink)" => put(c, part("fireplace,opening,recess,sink,firebox", 0.), |m| {
            let o = firebox(38., 32., 20., 34., 29., 0., 0);
            o.draw(m, "masonry", 18.);
        }),
        "Fireplace Taper to Wall(sink)" => put(
            c,
            part("fireplace,taper,chimney,wall,smoke chamber", 0.),
            |m| {
                let r = |a: f64, d: f64, z: f64| lift(&rect(-a, a, 0., d), z);
                m.loft(
                    "chase",
                    &[r(30., 24., 0.), r(30., 24., 2.), r(18., 1., 36.)],
                    false,
                );
            },
        ),
        "Fireplace Taper(sink)" => put(c, part("fireplace,taper,chimney,smoke chamber", 0.), |m| {
            let r = |a: f64, b: f64, z: f64| lift(&rect(-a, a, -b, b), z);
            m.loft(
                "chase",
                &[
                    r(30., 12., 0.),
                    r(30., 12., 2.),
                    r(14., 9., 34.),
                    r(14., 9., 36.),
                ],
                false,
            );
        }),
        "Fireplace-Danville" => put(c, fire(5200.), |m| classic(2, 36., 30., 0, m, 1)),
        "Fireplace-Frankly" => put(
            c,
            fire(4800.).paint(&[("surround", "stone-slate"), ("hearth", "stone-slate")]),
            |m| classic(0, 36., 28., 0, m, 2),
        ),
        "Fireplace-Oakland" => {
            let it = fire(5600.).paint(&[
                ("mantel", "wood-oak"),
                ("surround", "tile-zellige-green"),
                ("hearth", "tile-zellige-green"),
            ]);
            put(c, it, |m| classic(1, 34., 28., 0, m, 3));
        }
        "Fireplace-Regal" => {
            let it = fire(9400.).paint(&[
                ("mantel", "stone-limestone"),
                ("surround", "stone-marble-white"),
            ]);
            put(c, it, |m| classic(4, 42., 32., 1, m, 0));
        }
        "Fireplace-Rustic" => {
            let it = fire(6900.).paint(&[
                ("mantel", "wood-driftwood"),
                ("surround", "stone-fieldstone"),
                ("hearth", "stone-fieldstone"),
            ]);
            put(c, it, |m| classic(10, 42., 32., 0, m, 0));
        }
        "Fireplace-San Carlos" => {
            let it = fire(6100.).paint(&[
                ("mantel", "stone-travertine"),
                ("surround", "tile-terracotta"),
                ("hearth", "tile-terracotta"),
            ]);
            put(c, it, |m| classic(6, 36., 30., 1, m, 1));
        }
        "Fuller Reeded Fluted Fireplace" => {
            put(c, fire(5400.).paint(&[("mantel", "paint-white")]), |m| {
                let (o, a) = (firebox(60., 48., 18., 36., 28., 6., 0), 30.);
                o.draw(m, "mantel", 15.);
                o.fire(m, 15., 921);
                // Half-round reeds on the legs and over the opening.
                for i in 0..34 {
                    let x = lerp(-a + 0.9, a - 0.9, i as f64 / 33.);
                    let z = if x.abs() < 19. { 35.5 } else { 0. };
                    m.tube("mantel", &[at(x, 0., z), at(x, 0., 48.)], 0.88, 8);
                }
                m.border(
                    "surround",
                    &rect(-19., 19., 5., 35.),
                    &rect(-17.8, 17.8, 6.2, 33.8),
                    0.,
                    1.4,
                );
                m.soft("mantel", [-a - 1.5, a + 1.5], [-1., 8.], [48., 50.5], 0.5);
                m.soft("hearth", [-a - 1.5, a + 1.5], [0., 14.], [0., 2.], 0.4);
            })
        }
        "Linear Fire Insert" => {
            // The example is recessed in the wall, the insert has a flange.
            let example = row.folder.contains("Example");
            put(c, linear(2900.), |m| {
                let (w, h) = if example { (60., 18.) } else { (50., 16.) };
                m.place(at(0., -7., 0.), 0., |m| {
                    linear_box(
                        m,
                        w,
                        h,
                        14.,
                        [true, false, false, false],
                        if example { Bed::Glass } else { Bed::Stones },
                        31,
                    )
                });
                if !example {
                    frame(
                        m,
                        "trim",
                        [-w * 0.5 - 1.6, w * 0.5 + 1.6],
                        [-1.6, h + 1.6],
                        2.4,
                        [-0.1, 0.5],
                    );
                }
            });
        }
        "Linear Fireplace With Stone Mantle" | "Rabs Linear Fireplace With Stone Mantle" => {
            let rabs = n.starts_with("Rabs");
            let it = linear(4600.).paint(&[
                (
                    "surround",
                    if rabs {
                        "stone-stacked-slate"
                    } else {
                        "stone-travertine"
                    },
                ),
                (
                    "mantel",
                    if rabs {
                        "wood-walnut"
                    } else {
                        "stone-limestone"
                    },
                ),
            ]);
            put(c, it, |m| {
                let (w, z) = (if rabs { 48. } else { 60. }, 14.);
                m.place(at(0., -7., z), 0., |m| {
                    linear_box(
                        m,
                        w,
                        18.,
                        14.,
                        [true, false, false, false],
                        if rabs { Bed::Logs } else { Bed::Glass },
                        33,
                    )
                });
                let a = w * 0.5 + 12.;
                m.block("surround", [-a, a], [-0.5, 1.5], [0., z]);
                m.block("surround", [-a, a], [-0.5, 1.5], [z + 18., z + 34.]);
                for x in [[-a, -w * 0.5], [w * 0.5, a]] {
                    m.block("surround", x, [-0.5, 1.5], [z, z + 18.]);
                }
                if rabs {
                    m.soft(
                        "mantel",
                        [-a + 4., a - 4.],
                        [1., 10.],
                        [z + 22., z + 27.],
                        0.5,
                    );
                } else {
                    m.soft(
                        "mantel",
                        [-a - 2., a + 2.],
                        [-0.5, 9.],
                        [z + 34., z + 37.],
                        0.4,
                    );
                    m.soft("mantel", [-a - 2., a + 2.], [0., 14.], [0., 4.], 0.4);
                }
            });
        }
        "Victorian Fireplace" => {
            let it = fire(5900.).paint(&[
                ("mantel", "stone-marble-white"),
                ("surround", "tile-zellige-white"),
                ("hearth", "tile-checker"),
            ]);
            put(c, it, |m| classic(3, 34., 30., 1, m, 0));
        }
        "Victorian Fireplace-2" => {
            let it = fire(6400.).paint(&[
                ("mantel", "trim-black"),
                ("surround", "tile-zellige-green"),
                ("hearth", "tile-hex-black"),
            ]);
            put(c, it, |m| {
                classic(9, 32., 30., 2, m, 0);
                // Cast basket front.
                for i in 0..9 {
                    let x = lerp(-11., 11., i as f64 / 8.);
                    m.tube("grate", &[at(x, -1., 3.), at(x, -0.4, 9.)], 0.3, 6);
                }
                for z in [3., 9.] {
                    m.tube("grate", &[at(-11.4, -0.7, z), at(11.4, -0.7, z)], 0.4, 6);
                }
            });
        }
        "Chimney Cap With Rabs Fireplace Stack (Sink)" => {
            put(c, part("chimney,cap,crown,flue,stack", 850.), |m| {
                m.block("masonry", [-17., 17.], [-12., 12.], [0., 48.]);
                for (z, k) in [(38., 1.), (41., 2.), (44., 1.)] {
                    m.block(
                        "masonry",
                        [-17. - k, 17. + k],
                        [-12. - k, 12. + k],
                        [z, z + 2.9],
                    );
                }
                let r = |k: f64, z: f64| lift(&rect(-20. + k, 20. - k, -15. + k, 15. - k), z);
                m.loft("crown", &[r(0., 48.), r(0., 50.), r(9., 52.)], false);
                frame_top(m, "flue", [-6.5, 6.5], [-6.5, 6.5], [50., 58.], 0.9);
            })
        }
        "Chimney Steal Screen Cap(Sink)" => put(
            c,
            part("chimney,cap,screen,spark arrestor,steel", 160.),
            |m| {
                let a = 8.;
                frame_top(m, "chimney", [-a, a], [-a, a], [0., 2.], 0.3);
                for t in spread(-a + 0.4, a - 0.4, 1.9) {
                    for s in [-a + 0.3, a - 0.3] {
                        dot6(m, "mesh", at(t, s, 1.8), at(t, s, 10.2), 0.12);
                        dot6(m, "mesh", at(s, t, 1.8), at(s, t, 10.2), 0.12);
                    }
                }
                for z in [4., 6., 8.] {
                    rail(m, "mesh", [-a + 0.3, a - 0.3], [-a + 0.3, a - 0.3], z, 0.12);
                }
                let r = |k: f64, z: f64| {
                    lift(&rect(-a - 2. + k, a + 2. - k, -a - 2. + k, a + 2. - k), z)
                };
                m.loft("chimney", &[r(0., 10.), r(0., 10.5), r(9., 13.)], false);
            },
        ),
        "Fire Pit Drop in(Sink)" => {
            let it = x_item(row, OUTDOOR)
                .words("fire pit,burner,drop in,gas,outdoor")
                .island()
                .gas()
                .fire(500., at(0., 0., 8.))
                .cost(900.);
            put(c, it, |m| {
                m.lathe(
                    "trim",
                    [0., 0.],
                    &[
                        [11., 0.],
                        [12., 4.],
                        [15., 4.2],
                        [15., 4.6],
                        [11.6, 4.6],
                        [10.8, 2.],
                    ],
                    28,
                );
                for r in [4., 8.] {
                    m.hoop("chimney", &lift(&circle(0., 0., r, 20), 4.), 0.4, 6);
                }
                m.tube("chimney", &[at(-8., 0., 4.), at(8., 0., 4.)], 0.4, 6);
                beads(m, [-7., 7.], [-7., 7.], 2., 1.6, 41);
                flames(m, at(0., 0., 4.2), 13., 12., 11.);
            });
        }
        "Rabs Modern Stepped Mantle" | "Rabs Mosswood Mantle" => {
            let it = x_item(row, MANTELS)
                .words("mantel,mantle,surround,fireplace,shelf")
                .cost(1100.);
            if n.contains("Stepped") {
                put(c, it, |m| {
                    for (i, k) in [0., 3., 6.].into_iter().enumerate() {
                        let y = 5. - i as f64 * 1.6;
                        let (p, q) = (18.5 + k, 30.5 + k);
                        let e = 3. + if i == 2 { 2. } else { 0. };
                        m.face(
                            "mantel",
                            &[
                                [-p - e, 0.],
                                [-p, 0.],
                                [-p, q],
                                [p, q],
                                [p, 0.],
                                [p + e, 0.],
                                [p + e, q + e],
                                [-p - e, q + e],
                            ],
                            0.,
                            6.6 - y,
                        );
                    }
                    m.soft("mantel", [-31., 31.], [0., 8.], [41.4, 44.], 0.3);
                });
            } else {
                put(c, it.paint(&[("mantel", "wood-white-oak")]), |m| {
                    mantel(m, 7, 36., 30.);
                    m.soft("mantel", [-30., 30.], [0., 9.], [40., 43.], 0.5);
                    for x in [-22., 22.] {
                        m.run(
                            "mantel",
                            &[[5.8, 33.], [8.4, 38.6], [8.4, 40.2], [5.8, 40.2]],
                            x - 1.6,
                            x + 1.6,
                        );
                    }
                });
            }
        }
        _ => unknown(row),
    }
}

// Structural connectors

/// Nominal lumber size to actual inches.
fn actual(nominal: f64) -> f64 {
    match nominal as usize {
        1 => 0.75,
        2 => 1.5625,
        3 => 2.5625,
        4 => 3.5625,
        6 => 5.5,
        8 => 7.5,
        10 => 9.5,
        _ => nominal - 0.5,
    }
}
fn holes(m: &mut Mesh, x: &[f64], z: &[f64], y: P2) {
    for x in x {
        for z in z {
            dot6(m, "hole", at(*x, y[0], *z), at(*x, y[1], *z), 0.1);
        }
    }
}
/// Joist hanger open toward the room. Top flanges replace the nailed face
/// when `top` is set.
fn hanger(m: &mut Mesh, w: f64, h: f64, d: f64, flange: f64, top: bool, t: f64) {
    let a = w * 0.5;
    m.block("galv", [-a - t, a + t], [0., d], [0., t]);
    for s in [-1., 1.] {
        let x = |p: f64, q: f64| {
            if s > 0. {
                [a + p, a + q]
            } else {
                [-a - q, -a - p]
            }
        };
        let q = [[0., 0.], [d, 0.], [d, t * 3.], [d * 0.55, h], [0., h]];
        m.run("galv", &q, x(0., t)[0], x(0., t)[1]);
        m.block("galv", x(0., flange), [-t, 0.01], [0.3, h]);
        let n = (h / 1.6) as usize;
        let z: Vec<f64> = (0..n)
            .map(|i| lerp(0.9, h - 0.7, i as f64 / (n.max(2) - 1) as f64))
            .collect();
        holes(m, &[s * (a + flange * 0.62)], &z, [-0.05, 0.06]);
        if top {
            m.block("galv", x(0., flange), [-2.5, 0.01], [h - 0.01, h + t]);
        }
    }
}
/// Bent strap: half the length faces the room, half faces sideways.
fn twist(m: &mut Mesh, l: f64, w: f64, t: f64) {
    let ring = |z: f64, turn: f64| -> Vec<P3> {
        let (s, c) = turn.sin_cos();
        [
            [-w * 0.5, -t * 0.5],
            [w * 0.5, -t * 0.5],
            [w * 0.5, t * 0.5],
            [-w * 0.5, t * 0.5],
        ]
        .map(|p: P2| at(p[0] * c - p[1] * s, p[0] * s + p[1] * c, z))
        .to_vec()
    };
    let (p, q) = (l * 0.5 - 0.9, l * 0.5 + 0.9);
    let mut r = vec![ring(0., 0.)];
    r.extend((0..=5).map(|i| ring(lerp(p, q, i as f64 / 5.), FRAC_PI_2 * i as f64 / 5.)));
    r.push(ring(l, FRAC_PI_2));
    m.loft("galv", &r, false);
    for z in spread(0.6, p - 0.6, 1.2) {
        holes(
            m,
            &[if (z / 1.2) as usize % 2 == 0 {
                -w * 0.2
            } else {
                w * 0.2
            }],
            &[z],
            [-t, t],
        );
    }
    for z in spread(q + 0.6, l - 0.6, 1.2) {
        dot6(m, "hole", at(-t, 0., z), at(t, 0., z), 0.1);
    }
}
fn bolt_head(m: &mut Mesh, a: P3, b: P3, r: f64) {
    dot6(m, "accent", a, b, r);
}
fn connector(c: &mut Catalog<'_>, row: Row) {
    let code = row.name.split('_').nth(1).unwrap_or("");
    let it = x_item(row, FRAMING)
        .words("connector,framing,simpson,steel,fastener,structural")
        .note("Connector study sized from its catalog code. Confirm gauge, fasteners and loads with the maker")
        .cost(15.);
    let t = 0.08;
    // Plain base for posts: size of the post, and height of the side straps.
    let post = |s: &str| -> P2 {
        let v: Vec<f64> = s.bytes().map(|b| f64::from(b - b'0')).collect();
        [actual(v[0]), actual(v[v.len() - 1])]
    };
    let base = |m: &mut Mesh, p: P2, h: f64, standoff: f64, t: f64| {
        let (a, b) = (p[0] * 0.5, p[1] * 0.5);
        m.block("galv", [-a - t, a + t], [-b, b], [standoff, standoff + t]);
        for s in [-1., 1.] {
            let x = if s > 0. { [a, a + t] } else { [-a - t, -a] };
            m.block("galv", x, [-b * 0.62, b * 0.62], [standoff, standoff + h]);
            for z in [0.4, 0.75] {
                let z = standoff + h * z;
                bolt_head(
                    m,
                    at(s * (a + t * 0.5), 0., z),
                    at(s * (a + t + 0.35), 0., z),
                    0.42,
                );
            }
        }
    };
    match code {
        "SB58X24" | "SB78X24" => {
            let r = if code.starts_with("SB58") {
                0.3125
            } else {
                0.4375
            };
            put(c, it.words("anchor bolt,foundation,hold-down,rod"), |m| {
                // Bent anchor with a sweep at the embedded end.
                let q = bend(
                    &[
                        at(0., 0., 24.),
                        at(0., 0., 5.),
                        at(0., 2.4, 1.6),
                        at(0., 5., 1.),
                    ],
                    3.,
                );
                m.tube("galv", &q, r, 10);
                for i in 0..7 {
                    let z = 19. + i as f64 * 0.7;
                    m.tube("galv", &[at(0., 0., z), at(0., 0., z + 0.24)], r * 1.12, 8);
                }
                dot6(
                    m,
                    "accent",
                    at(0., 0., 22.4),
                    at(0., 0., 22.4 + r * 1.8),
                    r * 1.9,
                );
            });
        }
        "SFC425" => put(c, it.words("steel framing,clip,connector,stud"), |m| {
            m.block("galv", [-2.125, 2.125], [0., 0.07], [0., 5.]);
            m.block("galv", [-2.125, 2.125], [0., 3.], [0., 0.07]);
            for x in [-2.09, 2.09] {
                m.run(
                    "galv",
                    &[[0., 0.], [3., 0.], [0., 4.]],
                    x - 0.035,
                    x + 0.035,
                );
            }
            holes(m, &[-1.4, 0., 1.4], &[1., 2.4, 4.2], [-0.02, 0.11]);
        }),
        "SLS70" => put(
            c,
            it.words("steel framing,slide clip,deflection,stud"),
            |m| {
                m.block("galv", [0., 3.], [0., 0.1], [0., 7.]);
                m.block("galv", [0., 0.1], [0., 2.5], [0., 7.]);
                for z in [1.6, 3.5, 5.4] {
                    m.block("hole", [0.9, 2.5], [0.05, 0.13], [z - 0.14, z + 0.14]);
                    m.tube("hole", &[at(0.05, 1.5, z), at(0.13, 1.5, z)], 0.14, 8);
                }
            },
        ),
        "1212HT" | "1616HT" => {
            let l = if code.starts_with("12") { 12. } else { 16. };
            put(
                c,
                it.words("t strap,heavy,plate,beam,post,connector")
                    .cost(55.),
                |m| {
                    let (a, w) = (l * 0.5, if l < 14. { 1.25 } else { 1.5 });
                    let q = [
                        [-w, 0.],
                        [w, 0.],
                        [w, l - 2. * w],
                        [a, l - 2. * w],
                        [a, l],
                        [-a, l],
                        [-a, l - 2. * w],
                        [-w, l - 2. * w],
                    ];
                    m.face("galv", &q, 0., 0.25);
                    for p in [
                        [0., 1.4],
                        [0., l * 0.4],
                        [-a + 1.4, l - w],
                        [a - 1.4, l - w],
                        [0., l - w],
                    ] {
                        dot6(m, "hole", at(p[0], 0.2, p[1]), at(p[0], 0.28, p[1]), 0.36);
                    }
                },
            );
        }
        "ABU44" | "ABU66" => {
            let p = post(&code[3..]);
            put(
                c,
                it.words("post base,standoff,adjustable,column").cost(30.),
                |m| {
                    m.block(
                        "galv",
                        [-p[0] * 0.5, p[0] * 0.5],
                        [-p[1] * 0.5, p[1] * 0.5],
                        [0., 0.12],
                    );
                    for x in [-p[0] * 0.5 + 0.1, p[0] * 0.5 - 0.1] {
                        m.block(
                            "galv",
                            [x - 0.1, x + 0.1],
                            [-p[1] * 0.5, p[1] * 0.5],
                            [0.1, 1.05],
                        );
                    }
                    base(m, p, if p[0] < 4. { 5.5 } else { 6. }, 1., 0.1);
                    dot6(m, "accent", at(0., 0., 0.1), at(0., 0., 0.9), 0.5);
                },
            );
        }
        "APHH610" | "APHH610R" => {
            let w = if code.ends_with('R') { 6. } else { 5.5 };
            put(
                c,
                it.words("hanger,decorative,heavy,joist,black,outdoor")
                    .cost(60.)
                    .paint(&[("galv", "metal-black")]),
                |m| {
                    hanger(m, w, 7.6, 3.5, 2., false, 0.14);
                    for s in [-1., 1.] {
                        for z in [1.6, 3.8, 6.] {
                            bolt_head(
                                m,
                                at(s * (w * 0.5 + 0.1), 1.3, z),
                                at(s * (w * 0.5 + 0.5), 1.3, z),
                                0.42,
                            );
                        }
                    }
                },
            );
        }
        "APVGP1212" => {
            put(
                c,
                it.words("gable plate,truss,decorative,ridge,black")
                    .cost(90.)
                    .paint(&[("galv", "metal-black")]),
                |m| {
                    // Two legs at a 12:12 pitch with a center tail.
                    let q = [
                        [-12., 0.],
                        [-8.1, -3.9],
                        [-2.75, 1.45],
                        [-2.75, -6.],
                        [2.75, -6.],
                        [2.75, 1.45],
                        [8.1, -3.9],
                        [12., 0.],
                        [0., 12.],
                    ];
                    let q: Vec<P2> = q.iter().map(|p| [p[0], p[1] + 6.]).collect();
                    m.face("galv", &q, 0., 0.14);
                    for p in [
                        [-8.8, 4.6],
                        [8.8, 4.6],
                        [-4.6, 8.8],
                        [4.6, 8.8],
                        [0., 13.6],
                        [0., 2.],
                        [0., 6.],
                    ] {
                        bolt_head(m, at(p[0], 0.1, p[1]), at(p[0], 0.5, p[1]), 0.5);
                    }
                },
            );
        }
        "AS14B" | "AS26B" | "AS44B" => {
            // The code has no public size table here, so the numbers are read
            // as the lumber they fit, like the other codes in this folder.
            let p = post(&code[2..4]);
            put(c, it.words("strap,tie,connector,decorative,black").paint(&[("galv", "metal-black")]).note("The code does not state a size. Drawn as a U strap for that lumber: confirm it with the maker"), |m| {
                base(m, p, 5. + p[1] * 0.5, 0., 0.1);
                for s in [-1., 1.] {
                    let x = s * (p[0] * 0.5 + 0.9);
                    m.block("galv", [x - 0.9, x + 0.9], [-p[1] * 0.31, p[1] * 0.31], [5. + p[1] * 0.5 - 0.1, 5. + p[1] * 0.5]);
                }
            });
        }
        _ if code.starts_with("BA") => {
            let w = match &code[2..5] {
                "156" => 1.5625,
                "256" => 2.5625,
                _ => 3.5625,
            };
            let h = if code.ends_with("1188") { 11.875 } else { 14. };
            put(
                c,
                it.words("joist hanger,top flange,i-joist,connector")
                    .cost(18.),
                |m| hanger(m, w, h, 3., 1.6, true, t),
            );
        }
        "BC4" | "BC46" | "BC6" => {
            let beam = actual(f64::from(code.as_bytes()[2] - b'0'));
            let under = actual(f64::from(code.as_bytes()[code.len() - 1] - b'0'));
            put(
                c,
                it.words("post cap,beam,column,connector").cost(20.),
                |m| {
                    let (a, b, l) = (beam * 0.5, under * 0.5, under * 0.5 + 1.4);
                    m.block("galv", [-a - t, a + t], [-l, l], [3., 3. + t]);
                    for s in [-1., 1.] {
                        let x = if s > 0. { [a, a + t] } else { [-a - t, -a] };
                        m.block("galv", x, [-l, l], [3., 6.6]);
                        let y = if s > 0. { [b, b + t] } else { [-b - t, -b] };
                        m.block("galv", [-a, a], y, [0., 3.05]);
                        for y in [-l * 0.6, l * 0.6] {
                            for z in [4., 5.6] {
                                dot6(
                                    m,
                                    "hole",
                                    at(s * a, y, z),
                                    at(s * (a + t + 0.03), y, z),
                                    0.1,
                                );
                            }
                        }
                        for x in [-a * 0.5, a * 0.5] {
                            dot6(
                                m,
                                "hole",
                                at(x, s * b, 1.4),
                                at(x, s * (b + t + 0.03), 1.4),
                                0.1,
                            );
                        }
                    }
                },
            );
        }
        "CB44" | "CB66" | "CB88" => {
            // The two CB44 entries share one part.
            let p = post(&code[2..]);
            put(
                c,
                it.words("column base,post,embedded,concrete").cost(35.),
                |m| {
                    base(m, p, 7., 7., 0.18);
                    for s in [-1., 1.] {
                        let x = s * (p[0] * 0.5 + 0.09);
                        m.block("galv", [x - 0.09, x + 0.09], [-1., 1.], [0., 7.1]);
                        m.block(
                            "galv",
                            [
                                x - if s > 0. { 0.09 } else { 1.6 },
                                x + if s > 0. { 1.6 } else { 0.09 },
                            ],
                            [-1., 1.],
                            [0., 0.18],
                        );
                    }
                },
            );
        }
        _ if code.starts_with("CBS") => {
            let square = code.starts_with("CBSQ");
            let digits = &code[if square { 4 } else { 3 }..][..2];
            let p = post(digits);
            put(
                c,
                it.words("column base,post,standoff,concrete").cost(45.),
                |m| {
                    base(m, p, if square { 6.4 } else { 7.6 }, 7., 0.13);
                    m.block(
                        "galv",
                        [-p[0] * 0.5, p[0] * 0.5],
                        [-p[1] * 0.5, p[1] * 0.5],
                        [6., 6.12],
                    );
                    for x in [-p[0] * 0.5 + 0.1, p[0] * 0.5 - 0.1] {
                        m.block(
                            "galv",
                            [x - 0.1, x + 0.1],
                            [-p[1] * 0.5, p[1] * 0.5],
                            [6., 7.05],
                        );
                    }
                    for x in [-p[0] * 0.3, p[0] * 0.3] {
                        m.block("galv", [x - 0.07, x + 0.07], [-0.9, 0.9], [0., 6.05]);
                        m.block("galv", [x - 0.07, x + 0.07], [-0.9, 1.9], [0., 0.6]);
                    }
                    if square {
                        // Screw pattern in place of through bolts.
                        for s in [-1., 1.] {
                            for y in [-0.8, 0.8] {
                                for z in [8.2, 9.8, 11.4] {
                                    let x = s * (p[0] * 0.5 + 0.1);
                                    dot6(m, "accent", at(x, y, z), at(x + s * 0.2, y, z), 0.2);
                                }
                            }
                        }
                    }
                    if code.contains("SDS") {
                        m.block(
                            "accent",
                            [-p[0] * 0.5 - 0.3, -p[0] * 0.5 - 0.12],
                            [-0.5, 0.5],
                            [12.4, 13.1],
                        );
                    }
                },
            );
        }
        "CC106" | "CC66" | "CCQ66SDS25" | "CCC66" | "ECC44" | "ECC66" => {
            let digits = code
                .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                .trim_end_matches("SDS25");
            let under = actual(f64::from(digits.as_bytes()[digits.len() - 1] - b'0'));
            let beam = if digits.starts_with("10") {
                9.5
            } else {
                actual(f64::from(digits.as_bytes()[0] - b'0'))
            };
            let end = code.starts_with('E');
            let screws = code.starts_with("CCQ");
            put(
                c,
                it.words("column cap,beam,post,girder,connector").cost(120.),
                |m| {
                    let t = 0.24;
                    let (a, b) = (beam * 0.5, under * 0.5);
                    let y = if end { [-b, b + 3.] } else { [-b - 3., b + 3.] };
                    // One U channel, or two that cross for a four-way cap.
                    let turns: &[f64] = if code.starts_with("CCC") {
                        &[0., FRAC_PI_2]
                    } else {
                        &[0.]
                    };
                    for turn in turns {
                        m.place([0.; 3], *turn, |m| {
                            m.block("galv", [-a - t, a + t], y, [4., 4. + t]);
                            for s in [-1., 1.] {
                                let x = if s > 0. { [a, a + t] } else { [-a - t, -a] };
                                let wings = if turns.len() > 1 {
                                    vec![[-b - 5., -b], [b, b + 5.]]
                                } else {
                                    vec![y]
                                };
                                for y in wings {
                                    m.block("galv", x, y, [4., 10.5]);
                                    for k in [0.25, 0.75] {
                                        let y = lerp(y[0], y[1], k);
                                        let z: &[f64] =
                                            if screws { &[5.8, 7.4, 9.] } else { &[7.] };
                                        for z in z {
                                            bolt_head(
                                                m,
                                                at(s * (a + t - 0.02), y, *z),
                                                at(s * (a + t + 0.35), y, *z),
                                                if screws { 0.22 } else { 0.5 },
                                            );
                                        }
                                    }
                                }
                            }
                            if turns.len() > 1 {
                                m.block("galv", [-a - t, a + t], [-b - 5., b + 5.], [4., 4. + t]);
                            }
                        });
                    }
                    for s in [-1., 1.] {
                        let y = if s > 0. { [b, b + t] } else { [-b - t, -b] };
                        m.block("galv", [-under * 0.36, under * 0.36], y, [0., 4.05]);
                        bolt_head(
                            m,
                            at(0., s * (b + t - 0.02), 1.8),
                            at(0., s * (b + t + 0.35), 1.8),
                            0.5,
                        );
                    }
                },
            );
        }
        "H181Z" => put(c, it.words("hurricane tie,rafter,truss,connector"), |m| {
            m.block("galv", [-2.6, 2.6], [0., 0.06], [0., 2.8]);
            for x in [[-0.86, -0.8], [0.8, 0.86]] {
                m.block("galv", x, [0., 1.6], [2., 6.2]);
                for z in [3.2, 4.4, 5.6] {
                    dot6(
                        m,
                        "hole",
                        at(x[0] - 0.02, 0.9, z),
                        at(x[1] + 0.02, 0.9, z),
                        0.1,
                    );
                }
            }
            m.block("galv", [-0.86, 0.86], [0., 0.06], [2.7, 4.]);
            holes(m, &[-2., -1., 1., 2.], &[0.6, 1.8], [-0.02, 0.09]);
        }),
        "HTS16" | "LTS12" | "LTS16" | "MTS12" => {
            let l = if code.ends_with("12") { 12. } else { 16. };
            let gauge = match &code[..1] {
                "H" => 0.075,
                "M" => 0.06,
                _ => 0.05,
            };
            put(
                c,
                it.words("twist strap,rafter,truss,tie,connector").cost(5.),
                |m| twist(m, l, 1.25, gauge),
            );
        }
        "HU28" | "HU28-2" => {
            let w = if code.ends_with("-2") { 3.125 } else { 1.5625 };
            put(
                c,
                it.words("joist hanger,face mount,heavy,connector"),
                |m| hanger(m, w, if w > 2. { 7. } else { 5.25 }, 2.5, 1.5, false, 0.09),
            );
        }
        "LTP4" | "LTP5" => {
            let five = code.ends_with('5');
            put(
                c,
                it.words("lateral tie plate,framing,connector").cost(3.),
                |m| {
                    let (w, h) = if five { (4.5, 5.125) } else { (4.25, 3.) };
                    m.face("galv", &rect(-w * 0.5, w * 0.5, 0., h), 0., 0.05);
                    let z: Vec<f64> = spread(0.5, h - 0.5, if five { 1.1 } else { 0.8 });
                    for (i, z) in z.iter().enumerate() {
                        let k = if i % 2 == 0 { 0. } else { 0.35 };
                        holes(m, &[-1.6 + k, -0.5 + k, 0.6 + k, 1.5], &[*z], [-0.02, 0.07]);
                    }
                },
            );
        }
        "LU24" | "LU26" | "LU28" | "LU210" | "LUS28" | "LUS210" => {
            let speed = code.starts_with("LUS");
            let h = match code {
                "LU24" => 3.,
                "LU26" => 4.5,
                "LU28" => 6.375,
                "LU210" => 7.81,
                "LUS28" => 6.625,
                _ => 7.81,
            };
            put(
                c,
                it.words("joist hanger,light,face mount,connector").cost(3.),
                |m| {
                    hanger(
                        m,
                        1.5625,
                        h,
                        if speed { 1.75 } else { 1.5 },
                        0.8,
                        false,
                        0.05,
                    );
                    if speed {
                        // Domes for the slanted double-shear nails.
                        for s in [-1., 1.] {
                            for z in [0.35, 0.65] {
                                m.tube(
                                    "galv",
                                    &[at(s * 0.8, 0.5, h * z), at(s * 0.96, 0.5, h * z)],
                                    0.24,
                                    8,
                                );
                            }
                        }
                    }
                },
            );
        }
        "ST2122" => put(c, it.words("strap tie,splice,connector").cost(5.), |m| {
            m.face("galv", &rect(-1.03, 1.03, 0., 12.8), 0., 0.05);
            for (i, z) in spread(0.6, 12.2, 1.).into_iter().enumerate() {
                holes(
                    m,
                    if i % 2 == 0 { &[-0.6, 0.6] } else { &[-0.2] },
                    &[z],
                    [-0.02, 0.07],
                );
            }
        }),
        "ATR1X12HDG" => put(
            c,
            it.words("threaded rod,anchor,all thread,galvanized"),
            |m| {
                m.tube("galv", &[at(0., 0., 0.), at(0., 0., 12.)], 0.44, 12);
                for i in 0..19 {
                    let z = 0.2 + i as f64 * 0.62;
                    m.tube("galv", &[at(0., 0., z), at(0., 0., z + 0.3)], 0.5, 8);
                }
            },
        ),
        _ => unknown(row),
    }
}

// Potted plants

/// Blade with a triangular section. `shape` lists widths from base to tip.
fn blade(
    m: &mut Mesh,
    slot: &'static str,
    base: P3,
    yaw: f64,
    len: f64,
    wide: f64,
    rise: f64,
    droop: f64,
    shape: &[f64],
) {
    let (s, c) = yaw.sin_cos();
    let n = shape.len() - 1;
    let rings: Vec<Vec<P3>> = shape
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let t = i as f64 / n as f64;
            let r = len * t * rise.cos();
            let z = base[2] + len * (t * rise.sin() - t * t * droop);
            let (x, y) = (base[0] + r * c, base[1] + r * s);
            let w = (wide * 0.5 * k).max(0.03);
            // A keel below the midrib keeps thin leaves solid.
            vec![
                at(x - s * w, y + c * w, z),
                at(x + s * w, y - c * w, z),
                at(x - c * 0.02, y - s * 0.02, z - 0.06 - w * 0.12),
            ]
        })
        .collect();
    m.loft(slot, &rings, false);
}
const PADDLE: &[f64] = &[0.12, 0.8, 1., 0.75, 0.05];
const STRAP: &[f64] = &[0.55, 1., 0.7, 0.04];
const SLIP: &[f64] = &[0.6, 1., 0.05];
const FIDDLE: &[f64] = &[0.1, 0.62, 0.7, 1., 0.3];
const ROUND: &[f64] = &[0.2, 1., 0.9, 0.12];
const SPEAR: &[f64] = &[1., 0.05];

#[derive(Clone, Copy)]
enum Pot {
    Taper,
    Tube,
    Cube,
    Bowl,
    Basket,
    Urn,
}
/// Pot, soil and the height of the soil.
fn pot(m: &mut Mesh, kind: Pot, r: f64, h: f64) -> f64 {
    let wall = r * 0.1;
    let z = h - 0.9;
    let mut turned = |q: &[P2]| m.lathe("pot", [0., 0.], q, 16);
    match kind {
        Pot::Taper => turned(&[
            [r * 0.68, 0.],
            [r * 0.94, h - 1.6],
            [r, h - 1.5],
            [r, h],
            [r - wall, h],
            [r - wall * 1.2, z - 0.4],
        ]),
        Pot::Tube => turned(&[
            [r * 0.96, 0.],
            [r, 0.4],
            [r, h],
            [r - wall, h],
            [r - wall, z - 0.4],
        ]),
        Pot::Bowl => turned(&[
            [r * 0.42, 0.],
            [r * 0.8, h * 0.28],
            [r, h * 0.72],
            [r * 0.96, h],
            [r * 0.96 - wall, h],
            [r * 0.86, z - 0.4],
        ]),
        Pot::Urn => turned(&[
            [r * 0.5, 0.],
            [r * 0.56, h * 0.1],
            [r, h * 0.55],
            [r * 0.82, h * 0.88],
            [r * 0.9, h],
            [r * 0.9 - wall, h],
            [r * 0.7, z - 0.4],
        ]),
        Pot::Basket => {
            turned(&[
                [r * 0.8, 0.],
                [r, h * 0.4],
                [r * 0.94, h],
                [r * 0.94 - wall, h],
                [r * 0.84, z - 0.4],
            ]);
            for i in 1..6 {
                let t = i as f64 / 6.;
                let k = if t < 0.4 {
                    lerp(0.8, 1., t / 0.4)
                } else {
                    lerp(1., 0.94, (t - 0.4) / 0.6)
                };
                m.hoop("pot", &lift(&circle(0., 0., r * k, 16), h * t), 0.28, 4);
            }
        }
        Pot::Cube => {
            let q = |k: f64, z: f64| lift(&rounded(-r + k, r - k, -r + k, r - k, 0.4, 2), z);
            m.loft(
                "pot",
                &[
                    q(r * 0.08, 0.),
                    q(0., h * 0.96),
                    q(0., h),
                    q(wall, h),
                    q(wall, z - 0.4),
                ],
                false,
            );
        }
    }
    if let Pot::Cube = kind {
        m.block(
            "soil",
            [-r * 0.89, r * 0.89],
            [-r * 0.89, r * 0.89],
            [z - 0.6, z],
        );
    } else {
        let k = if let Pot::Urn = kind { 0.72 } else { 0.86 };
        coin(m, "soil", at(0., 0., z - 0.6), at(0., 0., z), r * k);
    }
    z - 0.1
}
#[derive(Clone, Copy)]
enum Grow {
    /// Large arching leaves on stalks from the soil: count, length, width.
    Paddles(usize, f64, f64, &'static [f64]),
    /// Canes with a head of straps: canes, straps per cane, strap length.
    Canes(usize, usize, f64, f64),
    /// Branched trunk with leaves along it: branches, leaves each, size.
    Tree(usize, usize, f64, f64, &'static [f64]),
    /// Feather palm: fronds and length.
    Palm(usize, f64),
    /// Fan palm: stalks and fan radius.
    Fans(usize, f64),
    /// Culms with small leaves.
    Bamboo(usize, usize),
    /// Upright spears from the soil: count, width and droop.
    Spears(usize, f64, f64),
    /// Flat rosette of fleshy leaves: rings.
    Rosette(usize),
}
/// Grows a plant from the soil at `z` up to about `h`.
fn grow(m: &mut Mesh, g: Grow, z: f64, h: f64, seed: usize) {
    let v = |i: usize| vary(seed * 211 + i);
    let gold = PI * (3. - 5f64.sqrt());
    let tall = h - z;
    match g {
        Grow::Paddles(n, len, wide, shape) => {
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                let a = i as f64 * gold + v(i) * 0.4;
                let lean = lerp(0.12, 0.5, 1. - t) * tall * 0.5;
                let top = z + tall * lerp(0.42, 0.78, t);
                let p = at(a.cos() * lean, a.sin() * lean, top);
                m.tube(
                    "leaf",
                    &[
                        at(a.cos() * 0.8, a.sin() * 0.8, z),
                        at(p[0] * 0.45, p[1] * 0.45, lerp(z, top, 0.6)),
                        p,
                    ],
                    0.32,
                    5,
                );
                blade(
                    m,
                    "leaf",
                    p,
                    a,
                    len * lerp(0.85, 1.1, v(i + 40)),
                    wide,
                    lerp(0.35, 0.95, t),
                    0.55,
                    shape,
                );
            }
        }
        Grow::Canes(n, straps, len, wide) => {
            for i in 0..n {
                let a = TAU * i as f64 / n as f64 + v(i);
                let top = z + (tall - len * 0.6) * lerp(0.45, 1., (i + 1) as f64 / n as f64);
                let r = if n > 1 { 1.8 } else { 0. };
                let p = at(a.cos() * r * 1.5, a.sin() * r * 1.5, top);
                m.tube("stem", &[at(a.cos() * r, a.sin() * r, z), p], 0.75, 7);
                for j in 0..straps {
                    let t = j as f64 / straps as f64;
                    let q = at(p[0], p[1], top - (1. - t) * 3.);
                    blade(
                        m,
                        "leaf",
                        q,
                        j as f64 * gold + a,
                        len * lerp(1., 0.8, t),
                        wide,
                        lerp(0.2, 1.25, t),
                        0.5,
                        STRAP,
                    );
                }
            }
        }
        Grow::Tree(n, leaves, len, wide, shape) => {
            let fork = z + tall * if n > 1 { 0.4 } else { 0.05 };
            m.tube("stem", &[at(0., 0., z), at(0.3, 0.2, fork + 0.2)], 0.7, 7);
            for i in 0..n {
                let a = TAU * i as f64 / n as f64 + v(i) * 0.6;
                let reach = if n > 1 { tall * 0.18 } else { 0.8 };
                let top = at(
                    a.cos() * reach,
                    a.sin() * reach,
                    h - len * 0.35 - v(i + 9) * tall * 0.08,
                );
                let q = [
                    at(0.3, 0.2, fork),
                    at(top[0] * 0.7, top[1] * 0.7, lerp(fork, top[2], 0.45)),
                    top,
                ];
                m.pipe("stem", &q, |k| 0.55 - 0.14 * k as f64, 6, false);
                for j in 0..leaves {
                    let t = (j as f64 + 0.6) / leaves as f64;
                    let s = t * 2.;
                    let k = (s as usize).min(1);
                    let p: P3 = std::array::from_fn(|d| lerp(q[k][d], q[k + 1][d], s - k as f64));
                    blade(
                        m,
                        "leaf",
                        p,
                        j as f64 * gold + a,
                        len * lerp(1.1, 0.8, t),
                        wide,
                        lerp(0.1, 0.9, t),
                        0.35,
                        shape,
                    );
                }
            }
        }
        Grow::Palm(n, len) => {
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                let a = i as f64 * gold;
                let rise = lerp(0.75, 1.35, t);
                let point = |u: f64| {
                    let r = len * u * rise.cos() + len * u * u * 0.32;
                    at(
                        a.cos() * r,
                        a.sin() * r,
                        z + (tall * lerp(0.75, 1.05, t)) * (1.5 * u - 0.62 * u * u) / 0.907,
                    )
                };
                let q: Vec<P3> = (0..=4).map(|k| point(k as f64 / 4.)).collect();
                m.pipe("stem", &q, |k| 0.34 - 0.06 * k as f64, 4, false);
                for k in 0..7 {
                    let u = lerp(0.36, 0.98, k as f64 / 6.);
                    let l = len * 0.42 * (1. - (u - 0.55).abs() * 1.3);
                    for s in [-1., 1.] {
                        blade(m, "leaf", point(u), a + s * 0.95, l, 0.9, 0.25, 0.4, SPEAR);
                    }
                }
            }
        }
        Grow::Fans(n, r) => {
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                let a = i as f64 * gold;
                let lean = tall * lerp(0.42, 0.1, t);
                let p = at(
                    a.cos() * lean,
                    a.sin() * lean,
                    z + (tall - r * 0.55) * lerp(0.55, 1., t),
                );
                m.tube(
                    "leaf",
                    &[
                        at(a.cos(), a.sin(), z),
                        at(p[0] * 0.5, p[1] * 0.5, lerp(z, p[2], 0.65)),
                        p,
                    ],
                    0.28,
                    5,
                );
                for k in 0..8 {
                    let s = lerp(-1.75, 1.75, k as f64 / 7.);
                    blade(
                        m,
                        "leaf",
                        p,
                        a + s,
                        r * (1. - 0.1 * s.abs()),
                        r * 0.27,
                        0.55,
                        0.3,
                        SLIP,
                    );
                }
            }
        }
        Grow::Bamboo(n, leaves) => {
            for i in 0..n {
                let a = i as f64 * gold;
                let r = 0.9 + 0.5 * i as f64;
                let top = h - v(i) * tall * 0.25;
                let p = |t: f64| {
                    at(
                        a.cos() * r * (1. + t * 0.8),
                        a.sin() * r * (1. + t * 0.8),
                        lerp(z, top, t),
                    )
                };
                m.tube("stem", &[p(0.), p(1.)], 0.34, 6);
                for k in 1..4 {
                    let c = p(k as f64 / 4.);
                    m.tube(
                        "stem",
                        &[at(c[0], c[1], c[2] - 0.12), at(c[0], c[1], c[2] + 0.12)],
                        0.46,
                        5,
                    );
                }
                for k in 0..leaves {
                    let t = lerp(0.35, 0.98, k as f64 / leaves as f64);
                    blade(
                        m,
                        "leaf",
                        p(t),
                        k as f64 * gold + a,
                        7. + 3. * v(i * 20 + k),
                        1.1,
                        0.5,
                        0.55,
                        SLIP,
                    );
                }
            }
        }
        Grow::Spears(n, wide, droop) => {
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                let a = i as f64 * gold;
                let p = at(a.cos() * t * 2.4, a.sin() * t * 2.4, z);
                let rise = lerp(1.5, if droop > 0.2 { 0.75 } else { 1.2 }, t);
                blade(
                    m,
                    "leaf",
                    p,
                    a,
                    tall * lerp(1., 0.7, v(i)),
                    wide,
                    rise,
                    droop * t,
                    STRAP,
                );
            }
        }
        Grow::Rosette(n) => {
            for ring in 0..n {
                let t = ring as f64 / n as f64;
                for i in 0..8 {
                    let a = TAU * (i as f64 + 0.5 * (ring % 2) as f64) / 8.;
                    blade(
                        m,
                        "leaf",
                        at(0., 0., z + ring as f64 * 0.3),
                        a,
                        tall * lerp(1.1, 0.6, t),
                        tall * 0.34,
                        lerp(0.25, 1.2, t),
                        0.08,
                        FIDDLE,
                    );
                }
            }
        }
    }
}
fn potted(c: &mut Catalog<'_>, row: Row) {
    use Grow::*;
    let n = row.name;
    // Two entries repeat one name: the later one is the lower bowl.
    let again = inventory::rows()
        .find(|r| r.kind == row.kind && r.name == n)
        .unwrap()
        .index
        != row.index;
    let (kind, r, ph, h, g, finish, leaf) = match n {
        "Banana Leaf In Pot" => (
            Pot::Taper,
            8.,
            14.,
            62.,
            Paddles(7, 26., 9., PADDLE),
            "ceramic-white",
            "foliage-green",
        ),
        "Banana Plant in Pot-Small" => (
            Pot::Tube,
            5.5,
            9.,
            34.,
            Paddles(6, 15., 6., PADDLE),
            "tile-terracotta",
            "foliage-light",
        ),
        "Dracaena In Pot" => (
            Pot::Cube,
            6.5,
            13.,
            56.,
            Canes(3, 14, 15., 1.4),
            "ceramic-black",
            "foliage-dark",
        ),
        "Long Planter WIth Plants" => (
            Pot::Cube,
            6.,
            11.,
            30.,
            Spears(9, 1.5, 0.35),
            "concrete",
            "foliage-green",
        ),
        "Palm Fan In Pot" => (
            Pot::Taper,
            8.,
            13.,
            54.,
            Fans(8, 13.),
            "concrete",
            "foliage-green",
        ),
        "Plant-12" => (
            Pot::Bowl,
            6.,
            7.,
            22.,
            Paddles(12, 8., 4., ROUND),
            "ceramic-white",
            "foliage-light",
        ),
        "Pot-001" if again => (
            Pot::Bowl,
            9.,
            9.,
            24.,
            Spears(16, 1.2, 0.55),
            "concrete",
            "foliage-blue",
        ),
        "Pot-001" => (
            Pot::Urn,
            8.,
            15.,
            38.,
            Spears(18, 1.4, 0.45),
            "tile-terracotta",
            "foliage-green",
        ),
        "Potted Alocacia" => (
            Pot::Tube,
            7.,
            12.,
            42.,
            Paddles(8, 15., 11., &[0.55, 1., 0.62, 0.04]),
            "ceramic-white",
            "foliage-dark",
        ),
        "Potted Bamboo" => (
            Pot::Cube,
            7.,
            14.,
            72.,
            Bamboo(8, 9),
            "ceramic-black",
            "foliage-green",
        ),
        "Potted Bamboo 2" => (
            Pot::Tube,
            8.,
            16.,
            84.,
            Bamboo(10, 8),
            "concrete",
            "foliage-light",
        ),
        "Potted Bamboo 3" => (
            Pot::Basket,
            7.,
            11.,
            54.,
            Bamboo(6, 10),
            "wood-oak",
            "foliage-green",
        ),
        "Potted Banana Leaf 3" => (
            Pot::Basket,
            9.,
            14.,
            74.,
            Paddles(8, 30., 10., PADDLE),
            "wood-oak",
            "foliage-green",
        ),
        "Potted Banana Leaf 4" => (
            Pot::Cube,
            8.,
            15.,
            66.,
            Paddles(9, 24., 11., PADDLE),
            "concrete-polished",
            "foliage-light",
        ),
        "Potted Black Fig" => (
            Pot::Taper,
            8.,
            14.,
            60.,
            Tree(4, 11, 9., 5., ROUND),
            "ceramic-white",
            "foliage-bronze",
        ),
        "Potted Dracaena 4" => (
            Pot::Tube,
            7.,
            13.,
            64.,
            Canes(4, 12, 17., 1.6),
            "ceramic-white",
            "foliage-green",
        ),
        "Potted Dracena 2" => (
            Pot::Taper,
            6.,
            11.,
            44.,
            Canes(1, 26, 19., 1.8),
            "tile-terracotta",
            "foliage-light",
        ),
        "Potted Fiddle Leaf 2" => (
            Pot::Tube,
            8.,
            14.,
            66.,
            Tree(1, 24, 12., 8., FIDDLE),
            "ceramic-white",
            "foliage-green",
        ),
        "Potted Fiddle Leaf 3" => (
            Pot::Basket,
            8.5,
            13.,
            72.,
            Tree(3, 13, 12., 8., FIDDLE),
            "wood-oak",
            "foliage-green",
        ),
        "Potted Fiddle Leaf 4\\" => (
            Pot::Cube,
            8.,
            15.,
            78.,
            Tree(5, 10, 11., 7.5, FIDDLE),
            "ceramic-black",
            "foliage-dark",
        ),
        "Potted Palm" => (
            Pot::Taper,
            8.,
            13.,
            60.,
            Palm(9, 34.),
            "ceramic-white",
            "foliage-green",
        ),
        "Potted Palm 2" => (
            Pot::Basket,
            8.,
            12.,
            66.,
            Palm(10, 36.),
            "wood-oak",
            "foliage-light",
        ),
        "Potted Palm 5" => (
            Pot::Urn,
            9.,
            16.,
            76.,
            Palm(11, 40.),
            "tile-terracotta",
            "foliage-green",
        ),
        "Potted Palm 6" => (
            Pot::Cube,
            8.,
            14.,
            58.,
            Palm(8, 32.),
            "concrete",
            "foliage-dark",
        ),
        "Potted Palm 7" => (
            Pot::Bowl,
            10.,
            12.,
            48.,
            Palm(12, 28.),
            "ceramic-black",
            "foliage-green",
        ),
        "Potted Red Yucca" => (
            Pot::Bowl,
            9.,
            10.,
            34.,
            Spears(26, 0.9, 0.3),
            "concrete",
            "foliage-blue",
        ),
        "Potted Rubber Plant" => (
            Pot::Taper,
            7.,
            12.,
            50.,
            Tree(3, 11, 10., 5.4, ROUND),
            "ceramic-white",
            "foliage-dark",
        ),
        "Potted Rubber Plant 3" => (
            Pot::Tube,
            7.5,
            13.,
            58.,
            Tree(1, 22, 11., 6., ROUND),
            "ceramic-black",
            "foliage-bronze",
        ),
        "Potted Rubber Plant 5" => (
            Pot::Cube,
            7.,
            14.,
            68.,
            Tree(4, 10, 11., 6., ROUND),
            "concrete-polished",
            "foliage-dark",
        ),
        "Potted Rubber Tree 2" => (
            Pot::Basket,
            9.,
            14.,
            80.,
            Tree(5, 11, 11., 6., ROUND),
            "wood-oak",
            "foliage-dark",
        ),
        "Potted Silver Dollar Plant" => (
            Pot::Bowl,
            6.,
            7.,
            28.,
            Tree(5, 11, 3.6, 3.4, ROUND),
            "ceramic-white",
            "foliage-blue",
        ),
        "Potted Succulent" => (
            Pot::Bowl,
            4.,
            4.,
            8.,
            Rosette(4),
            "concrete",
            "foliage-blue",
        ),
        "Potted Yucca Cane" => (
            Pot::Taper,
            7.,
            12.,
            62.,
            Canes(3, 18, 17., 1.9),
            "tile-terracotta",
            "foliage-green",
        ),
        "Pottted Calathea 2" => (
            Pot::Tube,
            6.,
            10.,
            30.,
            Paddles(14, 9., 5., ROUND),
            "ceramic-white",
            "foliage-dark",
        ),
        "Snake Plant In Pot" => (
            Pot::Cube,
            5.5,
            10.,
            36.,
            Spears(14, 2.4, 0.02),
            "ceramic-white",
            "foliage-dark",
        ),
        _ => unknown(row),
    };
    let bamboo = matches!(g, Bamboo(..));
    let it = x_item(row, POTTED)
        .words("plant,potted,houseplant,pot,greenery")
        .paint(&[
            ("pot", finish),
            ("leaf", leaf),
            (
                "stem",
                if bamboo {
                    "foliage-light"
                } else {
                    "bark-brown"
                },
            ),
        ])
        .island()
        .cost(40. + h);
    put(c, it, |m| {
        if n.starts_with("Long Planter") {
            // One trough with a row of plants.
            let q = |k: f64, z: f64| lift(&rounded(-21. + k, 21. - k, -r + k, r - k, 0.4, 2), z);
            m.loft(
                "pot",
                &[
                    q(0.6, 0.),
                    q(0., ph - 0.4),
                    q(0., ph),
                    q(0.8, ph),
                    q(0.8, ph - 1.6),
                ],
                false,
            );
            m.block(
                "soil",
                [-20.1, 20.1],
                [-r + 0.9, r - 0.9],
                [ph - 1.7, ph - 0.9],
            );
            for i in 0..5 {
                m.place(at(-16. + 8. * i as f64, 0., 0.), i as f64, |m| {
                    let h = h * (0.85 + 0.2 * vary(row.index + i));
                    if i % 2 == 0 {
                        grow(m, g, ph - 1., h, i + 3);
                    } else {
                        grow(m, Paddles(6, 6., 3., ROUND), ph - 1., h * 0.8, i + 3);
                    }
                });
            }
            return;
        }
        let z = pot(m, kind, r, ph);
        grow(m, g, z, h, row.index);
        if n.contains("Red Yucca") {
            for i in 0..4 {
                let a = i as f64 * 1.7;
                let q = [
                    at(0., 0., z),
                    at(a.cos() * 3., a.sin() * 3., 32.),
                    at(a.cos() * 8., a.sin() * 8., 48. - i as f64 * 2.),
                ];
                m.tube("bloom", &q, 0.22, 5);
                for k in 0..5 {
                    let t = 0.35 + k as f64 * 0.15;
                    let p: P3 = std::array::from_fn(|d| lerp(q[1][d], q[2][d], t));
                    m.tube(
                        "bloom",
                        &[p, at(p[0] + 0.3, p[1] + 0.3, p[2] - 1.3)],
                        0.36,
                        5,
                    );
                }
            }
        }
    });
}

// Hardware, structure, furniture and rendering helpers

fn standing(m: &mut Mesh, h: f64, long_hair: bool) {
    let k = h / 70.;
    scaled(m, [k, k, k], |m| {
        let ring =
            |a: f64, b: f64, y: f64, z: f64| lift(&oval(&rays(1.6, 1., 3), [0., y], a, b, 2.4), z);
        for s in [-1., 1.] {
            // Shoe, trouser leg and arm on each side.
            m.soft(
                "shoe",
                [s * 3.4 - 1.8, s * 3.4 + 1.8],
                [-3.4, 7.],
                [0., 3.],
                1.4,
            );
            m.pipe(
                "pants",
                &[
                    at(s * 3.4, 0., 2.6),
                    at(s * 3.5, 0.6, 19.),
                    at(s * 3., 0., 37.),
                ],
                |i| [2.3, 2.7, 3.7][i],
                10,
                false,
            );
            let arm = if long_hair {
                at(s * 9.4, 3.4, 42.)
            } else {
                at(s * 10.6, 1.4, 40.)
            };
            let elbow = at(s * 9.8, -0.6, 47.);
            m.pipe(
                "shirt",
                &[at(s * 7., 0., 57.), elbow],
                |i| [2.2, 1.7][i],
                8,
                false,
            );
            m.pipe(
                "skin",
                &[
                    at(s * 9.7, -0.5, 47.6),
                    arm,
                    at(arm[0], arm[1] + 0.6, arm[2] - 4.),
                ],
                |i| [1.4, 1.1, 1.2][i],
                8,
                false,
            );
        }
        let waist = if long_hair { 5. } else { 6. };
        m.loft(
            "shirt",
            &[
                ring(6.6, 4.4, 0., 34.),
                ring(waist, 4., 0., 43.),
                ring(7.4, 4.6, 0., 53.),
                ring(7.6, 3.6, 0., 57.5),
                ring(2.6, 2.4, 0., 59.6),
            ],
            false,
        );
        m.tube("skin", &[at(0., 0., 58.6), at(0., 0.4, 62.)], 2.1, 10);
        m.loft(
            "skin",
            &[
                ring(2., 2.2, 1., 60.4),
                ring(2.9, 3.4, 0.6, 62.6),
                ring(3.1, 3.8, 0.3, 65.6),
                ring(2.7, 3.4, 0., 68.4),
                ring(1., 1.4, 0., 69.6),
            ],
            false,
        );
        if long_hair {
            m.loft(
                "hair",
                &[
                    ring(3.4, 1.4, -3.2, 55.),
                    ring(3.8, 2.2, -2.4, 62.),
                    ring(3.6, 3.6, -0.8, 66.6),
                    ring(3.2, 3.8, -0.4, 69.),
                    ring(1., 1.4, -0.4, 70.),
                ],
                false,
            );
        } else {
            m.loft(
                "hair",
                &[
                    ring(3., 1.6, -2.4, 63.6),
                    ring(3.4, 3.8, -0.4, 66.8),
                    ring(3., 3.6, -0.2, 69.),
                    ring(1., 1.4, -0.2, 70.),
                ],
                false,
            );
        }
    });
}
/// Lounge chair on legs. Kinds: 0 track arms, 1 round bucket, 2 tufted wing,
/// 3 high back with carved legs.
fn lounge(m: &mut Mesh, kind: usize) {
    let u = "upholstery";
    match kind {
        0 => {
            m.soft(u, [-10.5, 10.5], [-10., 13.], [12., 17.5], 1.6);
            m.tilt(at(0., -9., 15.), -0.2, |m| {
                m.soft(u, [-10.5, 10.5], [-3., 2.], [0., 18.], 1.6)
            });
            for x in [-12.8, 12.8] {
                m.block("wood", [x - 0.8, x + 0.8], [-12., 13.], [21., 22.4]);
                for y in [-11., 11.6] {
                    m.tube("wood", &[at(x, y * 1.05, 0.), at(x, y, 21.2)], 0.8, 8);
                }
                m.block("wood", [x - 0.6, x + 0.6], [-11., 11.6], [10.4, 12.2]);
            }
            for y in [-9., 11.] {
                m.block("wood", [-12.8, 12.8], [y - 0.6, y + 0.6], [10.4, 12.2]);
            }
        }
        1 => {
            m.lathe(
                u,
                [0., 0.],
                &[[10., 7.], [13., 9.], [13., 16.], [11.8, 17.6], [2., 18.]],
                24,
            );
            let q = |r: f64, k: f64, z: f64| {
                lift(
                    &strip([0., 0.], 11. + k, r - k, PI * 0.96, PI * 2.04, 16),
                    z,
                )
            };
            m.loft(
                u,
                &[
                    q(14.6, 0., 9.),
                    q(15., 0., 22.),
                    q(15., 0., 27.4),
                    q(14.6, 0.7, 28.6),
                ],
                false,
            );
            legs(m, "wood", 7., [-7., 7.], 8., 0.8, 1.4);
        }
        2 => {
            m.soft(u, [-13., 13.], [-10., 13.], [10., 18.5], 2.);
            m.soft(u, [-13., 13.], [-14., -9.], [10., 38.], 2.);
            for x in [-14., 14.] {
                m.soft(u, [x - 2.2, x + 2.2], [-13., 12.], [9., 24.], 1.6);
                m.tube(u, &[at(x, -12., 24.), at(x, 12.4, 24.)], 2.8, 12);
            }
            // Buttons in offset rows on the back.
            for r in 0..4 {
                for i in 0..(4 - r % 2) {
                    let x = -8.4 + (r % 2) as f64 * 2.8 + i as f64 * 5.6;
                    let z = 22. + r as f64 * 4.;
                    m.tube("accent", &[at(x, -9.2, z), at(x, -8.7, z)], 0.55, 8);
                }
            }
            legs(m, "wood", 11., [-10., 10.], 10., 0.9, 0.8);
        }
        _ => {
            m.soft(u, [-11.5, 11.5], [-10., 12.], [14., 19.], 1.8);
            let q = |k: f64, y: f64| {
                let mut q = vec![[-10.5 + k, 20. + k], [10.5 - k, 20. + k]];
                q.extend((0..=10).map(|i| {
                    let x = lerp(1., -1., i as f64 / 10.);
                    [x * (10.5 - k), 42. - k + 3. * (1. - x * x)]
                }));
                q.iter()
                    .map(|p| at(p[0], y - (p[1] - 20.) * 0.12, p[1]))
                    .collect::<Vec<P3>>()
            };
            m.loft("wood", &[q(0., -11.), q(0., -9.4)], false);
            m.loft(u, &[q(1.4, -9.5), q(1.6, -7.8), q(2.6, -7.2)], false);
            m.block("wood", [-12., 12.], [-10.4, 12.4], [11.6, 14.3]);
            for x in [-11., 11.] {
                m.lathe(
                    "wood",
                    [x, 11.],
                    &[
                        [0.7, 0.],
                        [1.2, 0.8],
                        [0.7, 2.],
                        [1.1, 6.],
                        [1.5, 10.],
                        [1.5, 11.8],
                    ],
                    12,
                );
                m.tube(
                    "wood",
                    &[at(x, -12.6, 0.), at(x, -10., 12.), at(x * 0.93, -10.4, 21.)],
                    1.,
                    8,
                );
                m.tube(
                    "wood",
                    &bend(
                        &[at(x, 8., 14.), at(x * 1.1, 8., 25.), at(x * 1.1, -11., 26.)],
                        3.,
                    ),
                    0.9,
                    8,
                );
            }
        }
    }
}
fn closet_rod(m: &mut Mesh, l: f64, rod: bool, shelf: bool, brackets: &[f64]) {
    let a = l * 0.5;
    let z = 8.;
    if shelf {
        m.soft("case", [-a, a], [0., 12.], [z + 1.5, z + 2.25], 0.2);
        m.block("case", [-a, a], [0., 0.75], [z - 2., z + 1.5]);
    }
    if rod {
        m.rod("metal", at(-a, 11., z - 0.6), at(a, 11., z - 0.6), 0.65);
    }
    for x in brackets {
        m.block("metal", [x - 0.5, x + 0.5], [0.7, 0.95], [z - 8., z + 1.4]);
        m.block("metal", [x - 0.5, x + 0.5], [0.7, 11.4], [z + 1.2, z + 1.5]);
        m.tube(
            "metal",
            &[
                at(*x, 0.9, z - 7.),
                at(*x, 6., z - 4.),
                at(*x, 10., z + 1.2),
            ],
            0.3,
            8,
        );
        let hook = strip([11., z - 0.6], 0.7, 1., PI * 0.9, PI * 2.05, 8);
        m.run("metal", &hook, x - 0.45, x + 0.45);
        m.block(
            "metal",
            [x - 0.45, x + 0.45],
            [9.95, 10.3],
            [z - 0.7, z + 1.3],
        );
    }
}
fn quad_lock(m: &mut Mesh, end: f64) {
    // Two foam faces, a seven inch core and plastic ties.
    let (a, h) = (24., 12.);
    for y in [[-5.75, -3.5], [3.5, 5.75]] {
        m.block("foam", [-a, a], y, [0., h]);
        for i in 0..12 {
            let x = -a + 1. + i as f64 * 4.;
            m.block(
                "foam",
                [x, x + 2.],
                [y[0] + 0.5, y[1] - 0.5],
                [h - 0.05, h + 0.6],
            );
        }
    }
    let x = [
        if end < 0. { -a + 2.3 } else { -a },
        if end > 0. { a - 2.3 } else { a },
    ];
    m.block("concrete", x, [-3.45, 3.45], [0.02, h - 0.4]);
    if end != 0. {
        let q = if end < 0. {
            [-a, -a + 2.25]
        } else {
            [a - 2.25, a]
        };
        m.block("foam", q, [-3.5, 3.5], [0., h]);
    }
    for x in [-18., -6., 6., 18.] {
        m.block(
            "rubber",
            [x - 0.6, x + 0.6],
            [-5.9, 5.9],
            [h - 0.5, h - 0.1],
        );
        for y in [-5.95, 5.7] {
            m.block(
                "rubber",
                [x - 0.9, x + 0.9],
                [y, y + 0.25],
                [h - 5., h - 0.1],
            );
        }
    }
}
/// Glazed folding panel, hung from its left edge.
fn glass_panel(m: &mut Mesh, w: f64, h: f64) {
    frame(m, "frame", [0., w], [0., h], 2.4, [-0.9, 0.9]);
    m.block("glass", [2.3, w - 2.3], [-0.25, 0.25], [2.3, h - 2.3]);
}
fn light_bulb(m: &mut Mesh, long: bool, filament: bool) {
    m.lathe(
        "brass",
        [0., 0.],
        &[
            [0.25, 0.],
            [0.45, 0.2],
            [0.52, 0.3],
            [0.52, 1.1],
            [0.42, 1.2],
        ],
        16,
    );
    for z in [0.45, 0.7, 0.95] {
        m.hoop("brass", &lift(&circle(0., 0., 0.52, 16), z), 0.05, 5);
    }
    let q: &[P2] = if long {
        &[
            [0.48, 1.1],
            [0.6, 1.6],
            [1.05, 3.],
            [1.15, 4.],
            [0.9, 5.],
            [0.3, 5.5],
        ]
    } else {
        &[
            [0.48, 1.1],
            [0.6, 1.5],
            [1.1, 2.7],
            [1.2, 3.3],
            [0.9, 4.1],
            [0.2, 4.45],
        ]
    };
    m.lathe("glass", [0., 0.], q, 16);
    if filament {
        let n = if long { 5 } else { 3 };
        for i in 0..n {
            let (s, c) = (TAU * i as f64 / n as f64).sin_cos();
            m.tube(
                "bulb",
                &[
                    at(c * 0.18, s * 0.18, 1.5),
                    at(c * 0.5, s * 0.5, 2.4),
                    at(c * 0.22, s * 0.22, 3.5),
                ],
                0.035,
                5,
            );
        }
        m.tube("accent", &[at(0., 0., 1.), at(0., 0., 3.4)], 0.05, 6);
    }
}
fn wide_flange(m: &mut Mesh, d: f64, w: f64, l: f64, upright: bool) {
    // Outline of a rolled I section with even flanges.
    let (a, b, f, t) = (w * 0.5, d * 0.5, 0.45, 0.16);
    let q = [
        [-a, -b],
        [a, -b],
        [a, -b + f],
        [t, -b + f],
        [t, b - f],
        [a, b - f],
        [a, b],
        [-a, b],
        [-a, b - f],
        [-t, b - f],
        [-t, -b + f],
        [-a, -b + f],
    ];
    if upright {
        m.block("steel", [-a - 1.5, a + 1.5], [-b - 1.5, b + 1.5], [0., 0.5]);
        m.prism("steel", &q, 0.45, l - 0.4);
        m.block(
            "steel",
            [-a - 0.5, a + 0.5],
            [-b - 0.5, b + 0.5],
            [l - 0.45, l],
        );
        for x in [-a - 0.6, a + 0.6] {
            for y in [-b - 0.6, b + 0.6] {
                dot6(m, "accent", at(x, y, 0.4), at(x, y, 1.1), 0.45);
            }
        }
    } else {
        let q: Vec<P2> = q.iter().map(|p| [p[0], p[1] + b]).collect();
        m.run("steel", &q, -l * 0.5, l * 0.5);
    }
}
fn portal(m: &mut Mesh, wall: f64) {
    // Jambs and head as deep as the finished wall, open for light.
    let q = |k: f64| {
        vec![
            [-18. + k, 0.],
            [-18. + k, 48. - k],
            [18. - k, 48. - k],
            [18. - k, 0.],
        ]
    };
    let frame: Vec<P2> = q(0.).into_iter().chain(q(0.75).into_iter().rev()).collect();
    m.face("stud", &frame, 0., wall);
    m.block("stud", [-18., 18.], [0., wall], [-0.75, 0.]);
    m.block(
        "light",
        [-17.2, 17.2],
        [wall * 0.5 - 0.05, wall * 0.5 + 0.05],
        [0., 47.2],
    );
}
fn parts(c: &mut Catalog<'_>, row: Row) {
    let n = row.name;
    let it = |category: &'static str, words: &'static str, cost: f64| {
        x_item(row, category).words(words).cost(cost)
    };
    let closet = |cost: f64| {
        it(
            "Furniture/Storage & Laundry",
            "closet,rod,shelf,bracket,hanging,storage",
            cost,
        )
        .wall(60.)
    };
    let chair = |cost: f64| {
        it(
            "Furniture/Living Room/Chairs",
            "chair,lounge,armchair,seating,living room",
            cost,
        )
        .island()
    };
    let old = row.folder.contains("Z.Old");
    match n {
        "Rabs Closet Rod Bracket" => {
            put(c, closet(10.), |m| closet_rod(m, 2., false, false, &[0.]))
        }
        "Rabs Closet Rod With Shelf" if old => {
            put(c, closet(45.), |m| closet_rod(m, 36., true, true, &[]))
        }
        "Rabs Closet Rod With Shelf" => {
            put(c, closet(60.), |m| closet_rod(m, 48., true, true, &[0.]))
        }
        "Rabs Hanging Rod Bracket" => put(c, closet(12.), |m| {
            // Hangs from a shelf above, so it has no wall leg.
            m.block("metal", [-1.2, 1.2], [9.6, 12.4], [4.8, 5.]);
            m.rod("metal", at(0., 11., 0.6), at(0., 11., 4.9), 0.3);
            m.run(
                "metal",
                &strip([11., 0.], 0.7, 1., PI * 0.9, PI * 2.1, 10),
                -0.6,
                0.6,
            );
            m.block("metal", [-0.3, 0.3], [9.95, 11.2], [0.3, 0.7]);
        }),
        "Rabs Closet Rod and Shelf End to End" => put(c, closet(80.), |m| {
            closet_rod(m, 72., true, true, &[]);
            for x in [-36., 35.25] {
                m.block("case", [x, x + 0.75], [0., 12.], [5., 9.5]);
                let k = if x < 0. { x + 0.7 } else { x - 0.4 };
                coin(m, "metal", at(k, 11., 7.4), at(k + 0.45, 11., 7.4), 1.2);
            }
        }),
        "Rabs Closet Rod and shelf with Support and end" => put(c, closet(95.), |m| {
            closet_rod(m, 72., true, true, &[-12., 12.]);
            m.block("case", [-36.75, -36.], [0., 14.], [-2., 10.25]);
            coin(m, "metal", at(-36.1, 11., 7.4), at(-35.6, 11., 7.4), 1.2);
        }),
        "7 INCH CENTER COMPONENT" | "7 INCH LEFT COMPONENT" | "7 INCH RIGHT COMPONENT" => {
            let end = if n.contains("LEFT") {
                -1.
            } else if n.contains("RIGHT") {
                1.
            } else {
                0.
            };
            let i = it(
                "Structure/Foundation Components",
                "icf,insulated concrete form,foundation,foam,wall",
                25.,
            )
            .island();
            put(c, i, |m| quad_lock(m, end));
        }
        "Handle" => put(
            c,
            it(PARTS_3D, "handle,pull,hardware,cabinet", 12.).wall(34.),
            |m| pull(m, [-3., 0.4], [3., 0.4], 0.),
        ),
        "Oven Handle" => put(
            c,
            it(PARTS_3D, "handle,oven,appliance,hardware", 45.).wall(30.),
            |m| {
                m.rod("accent", at(-13., 2.4, 0.8), at(13., 2.4, 0.8), 0.55);
                for x in [-11.5, 11.5] {
                    m.soft("accent", [x - 0.6, x + 0.6], [0., 2.4], [0.2, 1.4], 0.3);
                }
            },
        ),
        "Industrial Control Panel" => {
            let i = it(
                "Electrical/Device Models",
                "control panel,industrial,switch,enclosure,electrical",
                650.,
            )
            .wall(40.)
            .paint(&[("body", "paint-gray")]);
            put(c, i, |m| {
                m.block("body", [-12., 12.], [0., 8.], [0., 30.]);
                m.soft("body", [-11.6, 11.6], [7.9, 8.7], [0.4, 29.6], 0.3);
                m.block("display", [-8., 3.], [8.6, 8.9], [20., 27.]);
                for (i, slot) in ["hot", "plant", "cold"].into_iter().enumerate() {
                    let x = -6.4 + i as f64 * 4.4;
                    m.tube("accent", &[at(x, 8.6, 15.), at(x, 9., 15.)], 1.1, 12);
                    m.tube(slot, &[at(x, 8.9, 15.), at(x, 9.6, 15.)], 0.8, 12);
                    m.tube("rubber", &[at(x, 8.6, 9.), at(x, 9.6, 9.)], 0.9, 12);
                    m.block("accent", [x - 0.15, x + 0.15], [9.5, 9.8], [9., 9.9]);
                }
                m.tube("hot", &[at(7.4, 8.6, 23.5), at(7.4, 10.4, 23.5)], 1.6, 14);
                m.block("accent", [9.8, 10.8], [8.6, 9.6], [12., 16.]);
                for i in 0..6 {
                    let z = 2. + i as f64 * 0.7;
                    m.block("hole", [-8., 8.], [8.6, 8.76], [z, z + 0.3]);
                }
            });
        }
        "Chain Link End" => put(
            c,
            it(PARTS_3D, "chain,link,end,hardware,hanging", 3.),
            |m| {
                link(m, at(0., 0., 1.5), 1.5, 3., 0.18, false, 16);
                m.tube("metal", &[at(0., 0., 2.8), at(0., 0., 3.9)], 0.22, 10);
                m.lathe(
                    "metal",
                    [0., 0.],
                    &[[0.3, 3.8], [0.6, 4.], [0.6, 4.3], [0.2, 4.6]],
                    12,
                );
            },
        ),
        // Two sizes, because the inventory lists this link twice.
        "Individual Chain Link" => {
            let first = inventory::rows()
                .find(|r| r.kind == row.kind && r.name == n)
                .unwrap()
                .index
                == row.index;
            put(c, it(PARTS_3D, "chain,link,hardware,hanging", 2.), |m| {
                if first {
                    link(m, at(0., 0., 1.5), 1.5, 3., 0.18, false, 16)
                } else {
                    link(m, at(0., 0., 1.), 1., 2., 0.13, false, 16)
                }
            });
        }
        "Inside Corner Bead (Fixture)" | "Rabs Corner Bead (Fixture)" => {
            let inside = n.starts_with("Inside");
            put(c, it(PARTS_3D, "corner bead,drywall,trim,metal", 6.), |m| {
                let q: Vec<P2> = if inside {
                    vec![
                        [0., 0.],
                        [1.25, 0.],
                        [1.25, 0.04],
                        [0.16, 0.04],
                        [0.04, 0.16],
                        [0.04, 1.25],
                        [0., 1.25],
                    ]
                } else {
                    let mut q = vec![[1.25, 0.], [1.25, 0.04], [0.1, 0.04]];
                    q.extend([[0.04, 0.1], [0.04, 1.25], [0., 1.25], [0., 0.1]]);
                    q.extend((1..6).map(|i| {
                        let (s, c) = (PI + FRAC_PI_4 * i as f64 / 3. - FRAC_PI_4 * 0.5).sin_cos();
                        [0.03 + 0.09 * c, 0.03 + 0.09 * s]
                    }));
                    q.push([0.1, 0.]);
                    q
                };
                m.prism("galv", &q, 0., 96.);
                for i in 0..12 {
                    let z = 4. + i as f64 * 8.;
                    m.tube("hole", &[at(0.75, -0.01, z), at(0.75, 0.05, z)], 0.12, 6);
                    m.tube(
                        "hole",
                        &[at(-0.01, 0.75, z + 3.), at(0.05, 0.75, z + 3.)],
                        0.12,
                        6,
                    );
                }
            });
        }
        "Light Bulb Base" => put(
            c,
            it("Lighting/Light Sources", "bulb,base,socket,screw,e26", 2.),
            |m| {
                m.lathe(
                    "brass",
                    [0., 0.],
                    &[
                        [0.2, 0.],
                        [0.45, 0.2],
                        [0.52, 0.3],
                        [0.52, 1.1],
                        [0.42, 1.2],
                    ],
                    18,
                );
                for z in [0.4, 0.6, 0.8, 1.] {
                    m.hoop("brass", &lift(&circle(0., 0., 0.53, 18), z), 0.05, 5);
                }
                m.lathe("rubber", [0., 0.], &[[0.15, -0.12], [0.3, 0.08]], 12);
            },
        ),
        "Rabs Edison Bulb" => {
            let i = it(
                "Lighting/Light Sources",
                "bulb,edison,filament,lamp,light",
                12.,
            )
            .lamp(450., at(0., 0., 3.2));
            put(c, i, |m| light_bulb(m, true, true));
        }
        "Clear Light Bulb With Filament" => {
            let i = it(
                "Lighting/Light Sources",
                "bulb,clear,filament,lamp,light",
                8.,
            )
            .lamp(800., at(0., 0., 2.8));
            put(c, i, |m| light_bulb(m, false, true));
        }
        "Vanity Mirror" => put(c, it(MIRRORS, "mirror,vanity,makeup,bathroom", 60.), |m| {
            m.lathe(
                "metal",
                [0., 0.],
                &[[3.4, 0.], [3.4, 0.4], [0.6, 0.9], [0.4, 6.]],
                20,
            );
            let ring = |r: f64, y: f64| {
                circle(0., 10.4, r, 24)
                    .iter()
                    .map(|p| at(p[0], y, p[1]))
                    .collect::<Vec<_>>()
            };
            m.loft(
                "metal",
                &[
                    ring(4.5, -0.4),
                    ring(4.5, 0.4),
                    ring(4.1, 0.4),
                    ring(4.1, -0.4),
                ],
                true,
            );
            m.loft("mirror", &[ring(4.2, -0.2), ring(4.2, 0.2)], false);
            for x in [-4.8, 4.8] {
                m.ball("metal", at(x, 0., 10.4), 0.4);
            }
            let fork: Vec<P3> = (0..=12)
                .map(|i| PI + PI * i as f64 / 12.)
                .map(|a| at(4.9 * a.cos(), 0., 10.4 + 4.9 * a.sin()))
                .collect();
            m.tube("metal", &fork, 0.2, 6);
        }),
        "Recessed Panel Tool" => put(
            c,
            it(
                "Structure/Wall Panels",
                "panel,recessed,wainscot,millwork,molding",
                60.,
            )
            .wall(32.),
            |m| {
                frame(m, "chase", [-12., 12.], [0., 30.], 2.6, [0., 0.75]);
                let q = |k: f64, y: f64| {
                    rect(-12. + k, 12. - k, k, 30. - k)
                        .iter()
                        .map(|p| at(p[0], y, p[1]))
                        .collect::<Vec<_>>()
                };
                m.loft(
                    "chase",
                    &[q(2.5, 0.), q(2.5, 0.7), q(3.4, 0.25), q(3.4, 0.)],
                    true,
                );
                m.block("chase", [-9.6, 9.6], [0., 0.2], [2.5, 27.5]);
            },
        ),
        "Rabs-Corner Nana Frame" | "Rabs Nana Frame Corner" => {
            let panels = n.starts_with("Rabs Nana");
            let i = it(
                "Structure/Opening Models/Doors and Lifts",
                "folding,glass,door,corner,wall,patio",
                6200.,
            );
            put(c, i, |m| {
                let (l, h) = (96., 96.);
                // Head and sill tracks run both ways from the open corner.
                for z in [[0., 1.2], [h - 5., h]] {
                    m.block("frame", [0., l], [0., 4.6], z);
                    m.block("frame", [0., 4.6], [4.6, l], z);
                }
                m.block("frame", [l - 3., l], [0., 4.6], [1.2, h - 5.]);
                m.block("frame", [0., 4.6], [l - 3., l], [1.2, h - 5.]);
                if panels {
                    let k = h - 6.4;
                    for i in 0..3 {
                        m.place(at(5. + i as f64 * 29.4, 2.3, 1.3), 0., |m| {
                            glass_panel(m, 29., k)
                        });
                        // The other leg is drawn partly folded.
                        let (a, s) = if i % 2 == 0 { (0.32, 0.) } else { (-0.32, 1.) };
                        let y = 6. + i as f64 * 27.8;
                        m.place(at(2.3 - s * 9.1, y, 1.3), FRAC_PI_2 + a, |m| {
                            glass_panel(m, 29., k)
                        });
                    }
                } else {
                    m.block("frame", [0., 4.6], [0., 4.6], [1.2, h - 5.]);
                }
            });
        }
        "Security Door As Shutter" => {
            let i = it(
                "Structure/Opening Models/Doors and Lifts",
                "security,door,shutter,steel,louver",
                480.,
            )
            .paint(&[("body", "metal-white")]);
            put(c, i, |m| {
                frame(m, "body", [-18., 18.], [0., 80.], 3., [0., 1.6]);
                m.block("body", [-15.2, 15.2], [0., 1.6], [38., 42.]);
                for z in spread(4., 36., 2.4)
                    .into_iter()
                    .chain(spread(43.2, 75., 2.4))
                {
                    m.run(
                        "body",
                        &[[0.2, z + 1.5], [0.4, z + 1.7], [1.4, z + 0.2], [1.2, z]],
                        -15.2,
                        15.2,
                    );
                }
                m.tube("accent", &[at(16.4, 1.5, 40.), at(16.4, 3., 40.)], 0.9, 12);
                m.tube("accent", &[at(16.4, 2.8, 40.), at(12.6, 2.8, 40.)], 0.35, 8);
                for z in [8., 40., 72.] {
                    m.tube(
                        "accent",
                        &[at(-18., 1.4, z - 1.6), at(-18., 1.4, z + 1.6)],
                        0.4,
                        8,
                    );
                }
            });
        }
        "Rolling White Board Fixture" => {
            let i = it(
                "Furniture/Office",
                "whiteboard,rolling,office,classroom,board",
                240.,
            )
            .island()
            .paint(&[("body", "porcelain-white")]);
            put(c, i, |m| {
                frame(m, "accent", [-36., 36.], [26., 74.], 1., [-0.6, 0.6]);
                m.block("body", [-35.2, 35.2], [-0.35, 0.35], [26.8, 73.2]);
                m.block("accent", [-24., 24.], [0.5, 3.], [25.4, 26.1]);
                for (i, slot) in ["hot", "cold", "rubber"].into_iter().enumerate() {
                    let x = -8. + i as f64 * 7.;
                    m.tube(slot, &[at(x, 1.8, 26.4), at(x + 5., 1.8, 26.4)], 0.32, 8);
                }
                for x in [-37., 37.] {
                    m.tube("accent", &[at(x, 0., 4.), at(x, 0., 56.)], 0.8, 8);
                    m.tube("accent", &[at(x, -11., 4.), at(x, 11., 4.)], 0.8, 8);
                    coin(
                        m,
                        "accent",
                        at(x - x.signum() * 1.2, 0., 50.),
                        at(x, 0., 50.),
                        1.2,
                    );
                    for y in [-10., 10.] {
                        coin(m, "rubber", at(x - 0.5, y, 1.6), at(x + 0.5, y, 1.6), 1.6);
                        m.tube("accent", &[at(x, y, 1.8), at(x, y, 4.)], 0.4, 6);
                    }
                }
                m.tube("accent", &[at(-37., 0., 14.), at(37., 0., 14.)], 0.6, 8);
            });
        }
        "Steal I-Column" => put(
            c,
            it(
                "Structure/Columns",
                "steel,column,i-beam,wide flange,post",
                420.,
            )
            .paint(&[("steel", "metal-gunmetal")]),
            |m| wide_flange(m, 8., 8., 96., true),
        ),
        "Steel I-Beam" => put(
            c,
            it(PARTS_3D, "steel,beam,i-beam,wide flange,header", 520.)
                .raised(86.)
                .paint(&[("steel", "metal-gunmetal")]),
            |m| wide_flange(m, 10., 5.75, 144., false),
        ),
        "Chain Swag" => put(
            c,
            it("Lighting/Components", "chain,swag,hanging,lamp,light", 20.)
                .ceiling()
                .raised(82.),
            |m| {
                chain(m, at(-14., 0., 13.), at(14., 0., 13.), 19, 8.);
                for x in [-14., 14.] {
                    coin(m, "metal", at(x, 0., 13.7), at(x, 0., 14.), 1.);
                    let hook = [at(x, 0., 13.8), at(x, 0., 13.2), at(x + 0.4, 0., 12.7)];
                    m.tube("metal", &hook, 0.12, 6);
                }
            },
        ),
        "Rabs Canopy And Stretchable Chain" => {
            put(
                c,
                it(
                    "Lighting/Components",
                    "canopy,chain,pendant,chandelier,light",
                    35.,
                )
                .ceiling()
                .raised(72.),
                |m| {
                    m.lathe(
                        "metal",
                        [0., 0.],
                        &[[0.5, 22.4], [2.2, 22.8], [2.6, 23.6], [2.6, 24.]],
                        24,
                    );
                    m.tube("metal", &[at(0., 0., 21.6), at(0., 0., 22.6)], 0.3, 8);
                    chain(m, at(0., 0., 0.2), at(0., 0., 21.8), 12, 0.);
                    hose(
                        m,
                        "rubber",
                        &[
                            at(0.1, 0.1, 0.2),
                            at(0.35, 0.3, 8.),
                            at(-0.3, -0.3, 15.),
                            at(0.1, 0.1, 22.),
                        ],
                        0.08,
                    );
                },
            );
        }
        _ if n.starts_with("infratech") => {
            let angle: f64 = if n.contains("30d") {
                30.
            } else if n.contains("45d") {
                45.
            } else {
                0.
            };
            let mut i = it(
                "Lighting/Exterior",
                "heater,infrared,patio,electric,radiant",
                520.,
            );
            i = if angle > 0. {
                i.wall(84.)
            } else {
                i.ceiling().raised(86.)
            };
            put(c, i, |m| {
                // The slim body is 39 inches long with one quartz element.
                let unit = |m: &mut Mesh| {
                    let q = [
                        [-1.8, 0.],
                        [1.8, 0.],
                        [4., 2.6],
                        [4., 3.],
                        [-4., 3.],
                        [-4., 2.6],
                    ];
                    m.run("steel", &q.map(|p: P2| [p[0], 3. - p[1]]), -19.5, 19.5);
                    m.tube("bulb", &[at(-17., 0., -0.5), at(17., 0., -0.5)], 0.35, 8);
                    for y in [-3.4, 3.4] {
                        m.block("steel", [-19.5, 19.5], [y - 0.2, y + 0.2], [-1., 0.1]);
                    }
                    for x in [-19.3, 19.3] {
                        m.block("steel", [x - 0.2, x + 0.2], [-3.6, 3.6], [-1., 0.1]);
                    }
                };
                if angle > 0. {
                    let a = angle.to_radians();
                    m.tilt(at(0., 7., 5.), a, unit);
                    for x in [-12., 12.] {
                        m.block("steel", [x - 1., x + 1.], [0., 0.25], [3., 10.]);
                        m.tube(
                            "steel",
                            &[at(x, 0.1, 8.), at(x, 7. + 3. * a.sin(), 5. + 3. * a.cos())],
                            0.35,
                            6,
                        );
                    }
                } else {
                    unit(m);
                    for x in [-12., 12.] {
                        m.tube("steel", &[at(x, 0., 2.9), at(x, 0., 9.8)], 0.3, 8);
                        m.block("steel", [x - 1., x + 1.], [-2., 2.], [9.7, 10.]);
                    }
                }
            });
        }
        "recessed light housing" => put(
            c,
            it(
                "Lighting/Components",
                "recessed,can,housing,downlight,light",
                25.,
            )
            .island()
            .raised(96.),
            |m| {
                m.lathe(
                    "galv",
                    [0., 0.],
                    &[
                        [3.1, 0.],
                        [3.1, 6.8],
                        [2.9, 7.2],
                        [2.7, 7.2],
                        [2.9, 6.6],
                        [2.9, 0.],
                    ],
                    24,
                );
                coin(m, "galv", at(0., 0., 7.), at(0., 0., 7.3), 2.9);
                frame_top(m, "galv", [-7., 7.], [-5., 5.], [0.4, 1.6], 0.15);
                m.block("galv", [-7., -3.05], [-4.9, 4.9], [0.4, 0.5]);
                m.block("galv", [3.05, 7.], [-4.9, 4.9], [0.4, 0.5]);
                m.block("galv", [4., 6.8], [-2., 2.], [0.5, 4.]);
                m.tube(
                    "galv",
                    &bend(
                        &[
                            at(5.4, 0., 3.9),
                            at(5.4, 0., 8.),
                            at(1., 0., 8.4),
                            at(1., 0., 7.2),
                        ],
                        1.4,
                    ),
                    0.4,
                    8,
                );
                for y in [-5.2, 5.2] {
                    m.block("galv", [-12., 12.], [y - 0.1, y + 0.1], [0.4, 1.5]);
                }
                m.tube("light", &[at(0., 0., 5.4), at(0., 0., 7.1)], 1.6, 14);
            },
        ),
        "Rabs Downspout 45" => put(
            c,
            it(
                "Structure/Roof Components",
                "downspout,elbow,gutter,drain,45",
                12.,
            )
            .paint(&[("body", "metal-white")]),
            |m| {
                // Corrugated rectangular elbow through 45 degrees.
                let w = 1.5;
                let ring = |y: f64, z: f64, a: f64, k: f64| -> Vec<P3> {
                    let (s, c) = a.sin_cos();
                    rounded(-w - k, w + k, -1. - k, 1. + k, 0.3, 2)
                        .iter()
                        .map(|p| at(p[0], y + p[1] * c, z - p[1] * s))
                        .collect()
                };
                let mut rings = vec![ring(0., 0., 0., 0.), ring(0., 5., 0., 0.)];
                for i in 0..=8 {
                    let a = FRAC_PI_4 * i as f64 / 8.;
                    let r = 4.;
                    rings.push(ring(
                        -r * (1. - a.cos()),
                        5.2 + r * a.sin(),
                        -a,
                        if i % 2 == 1 { -0.12 } else { 0.08 },
                    ));
                }
                let (y, z) = (-4. * (1. - FRAC_PI_4.cos()), 5.2 + 4. * FRAC_PI_4.sin());
                rings.push(ring(y - 4., z + 4., -FRAC_PI_4, 0.));
                m.loft("body", &rings, false);
                m.place(at(0., 0., -0.05), 0., |m| {
                    m.block("hole", [-1.3, 1.3], [-0.8, 0.8], [0., 0.2])
                });
            },
        ),
        "Double wall shelf-3 tier" => put(
            c,
            it(
                "Furniture/Living Room/Storage",
                "shelf,wall,tier,floating,storage",
                160.,
            )
            .wall(44.),
            |m| {
                for z in [0., 13., 26.] {
                    for x in [[-31., -1.], [1., 31.]] {
                        m.soft("wood", x, [0., 9.], [z, z + 1.4], 0.2);
                    }
                }
                for x in [-28., -4., 4., 28.] {
                    m.block("frame", [x - 0.5, x + 0.5], [0., 0.3], [-3., 31.]);
                    for z in [0., 13., 26.] {
                        m.block("frame", [x - 0.5, x + 0.5], [0.2, 8.4], [z - 0.3, z + 0.02]);
                    }
                }
            },
        ),
        "Photo Frame(Sink)" => put(
            c,
            it("Decor/Wall Decor", "photo,frame,recess,picture,wall", 35.).wall(52.),
            |m| {
                frame(m, "frame", [-9., 9.], [0., 14.], 1.1, [-1., 0.5]);
                frame(m, "case", [-8., 8.], [1., 13.], 2., [-0.7, -0.4]);
                m.block("picture", [-6.1, 6.1], [-1., -0.6], [2.9, 11.1]);
            },
        ),
        "Pulled Blinds" => put(
            c,
            it(
                "Decor/Window Treatments",
                "blinds,raised,window,shade,slats",
                70.,
            )
            .wall(72.),
            |m| {
                m.block("case", [-18., 18.], [0., 2.4], [6., 8.]);
                for i in 0..14 {
                    let z = 0.9 + i as f64 * 0.36;
                    m.run(
                        "blind",
                        &[
                            [0.2, z],
                            [1.2, z + 0.12],
                            [2.2, z],
                            [2.2, z + 0.08],
                            [1.2, z + 0.2],
                            [0.2, z + 0.08],
                        ],
                        -17.6,
                        17.6,
                    );
                }
                m.block("case", [-17.8, 17.8], [0.2, 2.2], [0., 0.8]);
                for x in [-12., 12.] {
                    m.tube("case", &[at(x, 1.2, 0.5), at(x, 1.2, 6.2)], 0.08, 6);
                }
                m.tube("glass", &[at(-15., 2.7, 6.8), at(-15., 2.9, -14.)], 0.18, 6);
                hose(
                    m,
                    "case",
                    &[at(15., 2.6, 6.8), at(15.2, 2.7, -10.), at(15., 2.7, -20.)],
                    0.08,
                );
            },
        ),
        "King Duvet Cover" => put(
            c,
            it(
                "Furniture/Bedroom",
                "duvet,cover,bedding,king,blanket",
                180.,
            )
            .raised(20.),
            |m| {
                // Quilted top that falls over three sides of a king mattress.
                let ring = |k: f64, z: f64, wave: f64| -> Vec<P3> {
                    let q = rounded(-38. - k, 38. + k, 0. - k * 0.02, 74. + k, 4., 5);
                    q.iter()
                        .enumerate()
                        .map(|(i, p)| at(p[0], p[1], z + wave * (i as f64 * 1.9).sin()))
                        .collect()
                };
                m.loft(
                    "cover",
                    &[
                        ring(3.4, 0., 0.5),
                        ring(3.2, 6., 0.2),
                        ring(2.4, 12.4, 0.),
                        ring(0.4, 14., 0.),
                        ring(-9., 14.8, 0.),
                    ],
                    false,
                );
                for y in [14., 28., 42., 56.] {
                    m.soft("cover", [-37., 37.], [y - 6., y + 6.], [13.6, 15.6], 2.);
                }
                m.soft("fabric", [-40., 40.], [0.6, 9.], [13.4, 16.4], 1.6);
            },
        ),
        "Benson Lounge Chair By West Elm" => put(
            c,
            chair(700.).paint(&[("upholstery", "leather-cognac"), ("wood", "wood-walnut")]),
            |m| lounge(m, 0),
        ),
        "Rabs Bucket Upholstered Chair" => put(
            c,
            chair(520.).paint(&[("upholstery", "fabric-linen")]),
            |m| lounge(m, 1),
        ),
        "Rabs Tufted Chair" => put(
            c,
            chair(640.).paint(&[("upholstery", "velvet-blue")]),
            |m| lounge(m, 2),
        ),
        "Regal Chair" => put(
            c,
            chair(780.).paint(&[("upholstery", "velvet-green"), ("wood", "wood-mahogany")]),
            |m| lounge(m, 3),
        ),
        "Cage Seat" => put(
            c,
            chair(420.).paint(&[("upholstery", "fabric-cream")]),
            |m| {
                // Hanging style cage on a floor ring.
                for z in [0.6, 20.] {
                    let r = if z < 1. { 13. } else { 18. };
                    m.hoop("frame", &lift(&circle(0., 0., r, 24), z), 0.6, 6);
                }
                for i in 0..16 {
                    let a = PI * 0.92 + PI * 1.16 * i as f64 / 15.;
                    let (s, c) = a.sin_cos();
                    m.tube(
                        "frame",
                        &[
                            at(c * 13., s * 13., 0.6),
                            at(c * 18., s * 18., 20.),
                            at(c * 16.6, s * 16.6, 40.),
                            at(c * 10., s * 10., 54.),
                            at(c * 2., s * 2., 59.),
                        ],
                        0.32,
                        5,
                    );
                }
                m.ball("frame", at(0., 0., 59.), 1.6);
                m.lathe(
                    "upholstery",
                    [0., 0.],
                    &[[12., 13.], [15.6, 14.4], [16., 17.], [13., 19.4], [2., 19.]],
                    20,
                );
                m.tilt(at(0., -9., 19.), -0.25, |m| {
                    m.soft("upholstery", [-9., 9.], [-2., 2.4], [0., 16.], 1.8)
                });
                for (x, y) in [(-9., 9.), (9., 9.), (-9., -9.), (9., -9.)] {
                    m.tube(
                        "frame",
                        &[at(x, y, 0.8), at(x * 1.1, y * 1.1, 13.4)],
                        0.4,
                        6,
                    );
                }
            },
        ),
        "Rabs Cross Side Table" => put(
            c,
            it(
                "Furniture/Living Room/Tables",
                "table,side,sideboard,cross,console",
                340.,
            ),
            |m| {
                m.soft("wood", [-24., 24.], [0., 16.], [28.4, 30.], 0.3);
                m.soft("wood", [-22., 22.], [1., 15.], [6., 7.2], 0.3);
                for x in [-22., 22.] {
                    for y in [1.8, 14.2] {
                        m.block("wood", [x - 1., x + 1.], [y - 1., y + 1.], [0., 28.5]);
                    }
                    for s in [1., -1.] {
                        m.tube(
                            "wood",
                            &[at(x, 8. - s * 5.6, 7.4), at(x, 8. + s * 5.6, 28.)],
                            0.8,
                            4,
                        );
                    }
                }
                for s in [1., -1.] {
                    m.tube(
                        "wood",
                        &[at(-21. * s, 1.8, 7.4), at(21. * s, 1.8, 28.)],
                        0.8,
                        4,
                    );
                }
            },
        ),
        "Decor-5" => put(
            c,
            it(COUNTER, "bathroom,decor,tray,soap,towel,counter", 45.),
            |m| {
                m.soft("wood", [-7., 7.], [-4., 4.], [0., 0.7], 0.4);
                m.lathe(
                    "soap",
                    [-4., 0.],
                    &[[1.5, 0.7], [1.6, 1.], [1.6, 5.], [0.6, 5.8], [0.5, 6.4]],
                    16,
                );
                m.tube(
                    "metal",
                    &bend(&[at(-4., 0., 6.3), at(-4., 0., 7.6), at(-4., 2., 7.6)], 0.5),
                    0.2,
                    8,
                );
                m.lathe(
                    "pot",
                    [0., 0.6],
                    &[[1.2, 0.7], [1.5, 1.], [1.4, 3.6], [1.2, 3.6], [1.2, 1.4]],
                    16,
                );
                for i in 0..6 {
                    blade(
                        m,
                        "leaf",
                        at(0., 0.6, 3.),
                        i as f64 * 1.05,
                        3.6,
                        1.1,
                        0.9,
                        0.3,
                        PADDLE,
                    );
                }
                for i in 0..2 {
                    m.tube(
                        "fabric",
                        &[
                            at(2.6 + i as f64 * 2., -3., 1.7),
                            at(2.6 + i as f64 * 2., 3., 1.7),
                        ],
                        0.98,
                        14,
                    );
                }
                m.tube("fabric", &[at(3.6, -3., 3.4), at(3.6, 3., 3.4)], 0.98, 14);
            },
        ),
        "SmythSystem Cascade Powered AV mega" => put(
            c,
            it(
                "Furniture/Office",
                "av,cabinet,credenza,powered,classroom,desk",
                1800.,
            ),
            |m| {
                for (i, x) in [-36., -12., 12.].into_iter().enumerate() {
                    m.block("cabinet", [x, x + 24.], [0., 22.], [4., 34.]);
                    if i == 1 {
                        // Rack bay with ventilated equipment.
                        for k in 0..5 {
                            let z = 6. + k as f64 * 5.4;
                            m.block("screen", [x + 2., x + 22.], [21.8, 22.6], [z, z + 4.8]);
                            m.block(
                                "display",
                                [x + 15., x + 20.],
                                [22.5, 22.7],
                                [z + 1.8, z + 3.],
                            );
                        }
                    } else {
                        m.block("cabinet", [x + 0.3, x + 23.7], [22., 22.8], [4.3, 33.7]);
                        let h = if i == 0 { x + 21. } else { x + 3. };
                        m.rod("metal", at(h, 23.6, 18.), at(h, 23.6, 26.), 0.25);
                    }
                }
                m.block("rubber", [-35., 35.], [1., 20.], [0., 4.1]);
                m.soft("top", [-37., 37.], [0., 24.], [34., 35.4], 0.4);
                m.block("rubber", [-6., 6.], [3., 6.], [35.3, 35.6]);
                for i in 0..4 {
                    let x = -4.5 + i as f64 * 3.;
                    m.block("case", [x - 0.8, x + 0.8], [3.8, 5.2], [35.5, 35.7]);
                }
                for x in [-34., 34.] {
                    for y in [3., 19.] {
                        coin(m, "rubber", at(x - 0.6, y, 1.2), at(x + 0.6, y, 1.2), 1.2);
                    }
                }
            },
        ),
        "SmythSystem Diamond Desk" => put(
            c,
            it(
                "Furniture/Office",
                "desk,diamond,student,classroom,table",
                260.,
            )
            .island(),
            |m| {
                let q = [[0., -15.], [18., -2.], [8., 13.], [-8., 13.], [-18., -2.]];
                m.prism("top", &q, 28., 29.2);
                m.prism(
                    "rubber",
                    &q.map(|p| [p[0] * 1.015, p[1] * 1.015]),
                    28.3,
                    28.9,
                );
                for p in [
                    [0., -11.],
                    [14., -1.8],
                    [6.6, 10.],
                    [-6.6, 10.],
                    [-14., -1.8],
                ] {
                    m.tube(
                        "metal",
                        &[at(p[0] * 1.08, p[1] * 1.08, 0.), at(p[0], p[1], 28.1)],
                        0.55,
                        10,
                    );
                }
                m.block("accent", [-7., 7.], [-6., 6.], [24., 24.4]);
                for x in [-7., 6.7] {
                    m.block("accent", [x, x + 0.3], [-6., 6.], [24., 28.1]);
                }
            },
        ),
        "Books and Camera" => put(
            c,
            it(
                "Decor/Books and Magazines",
                "books,camera,decor,shelf,stack",
                55.,
            ),
            |m| {
                for (i, (w, d, h, slot)) in [
                    (10., 7.6, 1.3, "fabric"),
                    (9.2, 7., 1., "leather"),
                    (8.4, 6.4, 0.9, "upholstery"),
                ]
                .into_iter()
                .enumerate()
                {
                    let z = [0., 1.3, 2.3][i];
                    m.place(at(0., 0., 0.), i as f64 * 0.09, |m| {
                        book(m, slot, w, d, z, h)
                    });
                }
                m.place(at(0.4, 0., 3.2), 0.2, |m| {
                    m.soft("rubber", [-2.7, 2.7], [-0.9, 0.9], [0., 3.1], 0.5);
                    m.block("accent", [-2.6, 2.6], [-0.8, 0.8], [2.6, 3.3]);
                    m.tube("accent", &[at(0.4, 0.8, 1.4), at(0.4, 2.2, 1.4)], 1.15, 16);
                    m.tube("glass", &[at(0.4, 2.1, 1.4), at(0.4, 2.3, 1.4)], 0.8, 14);
                    m.tube("accent", &[at(-1.8, 0., 3.2), at(-1.8, 0., 3.6)], 0.4, 10);
                    m.tube("accent", &[at(1.8, 0., 3.2), at(1.8, 0., 3.5)], 0.6, 10);
                });
            },
        ),
        "Picture on Shelf" => put(
            c,
            it(
                "Decor/Accessories",
                "picture,frame,shelf,leaning,photo",
                30.,
            ),
            |m| {
                m.tilt(at(0., 0.6, 0.), -0.18, |m| {
                    frame(m, "frame", [-5., 5.], [0., 13.], 0.6, [0., 0.8]);
                    frame(m, "case", [-4.5, 4.5], [0.5, 12.5], 1.4, [0.2, 0.5]);
                    m.block("picture", [-3.2, 3.2], [0.15, 0.4], [1.8, 11.2]);
                    m.block("rubber", [-4.7, 4.7], [-0.1, 0.18], [0.3, 12.7]);
                });
                m.tube("rubber", &[at(0., -3.4, 0.1), at(0., -0.8, 7.)], 0.2, 4);
            },
        ),
        "BOOKS- 10" => put(
            c,
            it(
                "Decor/Books and Magazines",
                "books,row,shelf,reading,decor",
                60.,
            ),
            |m| {
                // Ten books, the last one leaning on the others.
                let mut x = -8.;
                for i in 0..10 {
                    let (w, h, d) = (
                        0.8 + 0.8 * vary(i + 51),
                        8. + 2.6 * vary(i + 71),
                        5.6 + 1.4 * vary(i + 91),
                    );
                    let slot = ["fabric", "leather", "upholstery", "shirt", "cover"][i % 5];
                    let last = i == 9;
                    let f = if last {
                        let (s, c) = (-0.22_f64).sin_cos();
                        Frame {
                            m: [[c, 0., s], [0., 1., 0.], [-s, 0., c]],
                            o: at(x + 2.1, 0., 0.),
                        }
                    } else {
                        Frame {
                            m: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                            o: at(x, 0., 0.),
                        }
                    };
                    m.within(f, |m| {
                        m.block(slot, [0., 0.12], [0., d], [0., h]);
                        m.block(slot, [w - 0.12, w], [0., d], [0., h]);
                        m.block(slot, [0.1, w - 0.1], [d - 0.15, d], [0., h]);
                        m.block("pages", [0.1, w - 0.1], [0.2, d - 0.1], [0.15, h - 0.15]);
                    });
                    x += w + 0.04;
                }
            },
        ),
        "Rabs Curtain(Fixture)" => put(
            c,
            it(
                "Decor/Window Treatments",
                "curtain,drape,window,rod,fabric",
                120.,
            ),
            |m| {
                m.rod("frame", at(-34., 3., 84.), at(34., 3., 84.), 0.5);
                for x in [-34.8, 34.8] {
                    m.ball("frame", at(x, 3., 84.), 1.2);
                }
                for x in [-30., 30.] {
                    m.rod("frame", at(x, 0., 84.), at(x, 3., 84.), 0.35);
                    coin(m, "frame", at(x, 0., 84.), at(x, 0.3, 84.), 1.2);
                }
                for x in [[-32., -14.], [14., 32.]] {
                    cloth(m, "curtain", x, 3., [0.5, 83.2], 3.6, 1.3);
                }
            },
        ),
        "Vase - Concrete 1" => put(
            c,
            it("Decor/Accessories", "vase,concrete,decor,pot", 35.).paint(&[("pot", "concrete")]),
            |m| {
                m.lathe(
                    "pot",
                    [0., 0.],
                    &[
                        [2.2, 0.],
                        [2.6, 0.4],
                        [4.2, 4.],
                        [4.4, 6.4],
                        [3., 9.6],
                        [1.5, 11.4],
                        [1.7, 13.],
                        [1.3, 13.],
                        [1.1, 11.4],
                        [0.9, 10.],
                    ],
                    28,
                );
            },
        ),
        "Rabs Optimized People-Brad" => put(
            c,
            it(
                "Decor/Figures/People",
                "person,people,figure,standing,scale",
                0.,
            )
            .island(),
            |m| standing(m, 71., false),
        ),
        "Rabs Optimized People-Jules" => {
            let i = it(
                "Decor/Figures/People",
                "person,people,figure,standing,scale",
                0.,
            )
            .island()
            .paint(&[
                ("shirt", "fabric-blush"),
                ("pants", "fabric-chambray"),
                ("hair", "wood-oak"),
            ]);
            put(c, i, |m| standing(m, 66., true));
        }
        "Corner Builder" => put(
            c,
            it(
                "Structure/Building Details",
                "corner,wall,framing,stud,drywall",
                45.,
            ),
            |m| {
                let h = 96.;
                // Three stud corner with plates, sheathing and drywall.
                for (x, y) in [
                    ([0., 1.5], [0., 3.5]),
                    ([14.5, 16.], [0., 3.5]),
                    ([3.5, 5.], [0., 3.5]),
                    ([0., 3.5], [3.5, 5.]),
                    ([0., 3.5], [14.5, 16.]),
                ] {
                    m.block("stud", x, y, [1.5, h - 1.5]);
                }
                for z in [[0., 1.5], [h - 1.5, h]] {
                    m.block("stud", [0., 16.], [0., 3.5], z);
                    m.block("stud", [0., 3.5], [3.5, 16.], z);
                }
                m.block("plywood", [-0.5, 16.], [-0.5, 0.], [0., h]);
                m.block("plywood", [-0.5, 0.], [0., 16.], [0., h]);
                m.block("board", [3.5, 16.], [3.5, 4.], [0., h]);
                m.block("board", [3.5, 4.], [4., 16.], [0., h]);
            },
        ),
        "Emitter Dome" => put(
            c,
            it(
                "Lighting/Light Sources",
                "emitter,dome,light,render,studio",
                0.,
            )
            .lamp(3000., at(0., 0., 12.))
            .ceiling()
            .raised(84.),
            |m| {
                let mut q: Vec<P2> = (0..=8)
                    .map(|i| FRAC_PI_2 * i as f64 / 8.)
                    .map(|a| [18. * a.cos(), 18. * a.sin()])
                    .collect();
                q.extend(
                    (0..=8)
                        .rev()
                        .map(|i| FRAC_PI_2 * i as f64 / 8.)
                        .map(|a| [17.2 * a.cos(), 17.2 * a.sin()]),
                );
                m.lathe("light", [0., 0.], &q, 24);
            },
        ),
        "Emitter-Spotlight" => put(
            c,
            it(
                "Lighting/Light Sources",
                "emitter,spotlight,light,render,studio",
                0.,
            )
            .lamp(2500., at(0., 0., -0.5))
            .ceiling()
            .raised(84.),
            |m| {
                m.lathe(
                    "frame",
                    [0., 0.],
                    &[
                        [3.4, 0.],
                        [3.4, 1.],
                        [1.8, 6.],
                        [1.4, 8.],
                        [1.2, 8.],
                        [1.6, 5.8],
                        [3.1, 1.],
                        [3.1, 0.],
                    ],
                    24,
                );
                coin(m, "light", at(0., 0., 0.6), at(0., 0., 1.), 3.15);
                m.tube("frame", &[at(0., 0., 7.6), at(0., 0., 12.)], 0.4, 8);
            },
        ),
        "Emitter-Vertical Plane" => put(
            c,
            it(
                "Lighting/Light Sources",
                "emitter,plane,panel,light,render",
                0.,
            )
            .lamp(4000., at(0., 1.5, 24.))
            .raised(24.),
            |m| {
                m.block("light", [-24., 24.], [0.2, 0.5], [0.6, 47.4]);
                frame(m, "frame", [-24.6, 24.6], [0., 48.], 0.7, [0., 0.6]);
            },
        ),
        "Rabs 2x4 Wall Portal" | "Rabs 2x6 Wall Portal" => {
            let i = it(
                "Lighting/Light Sources",
                "portal,light,opening,wall,render",
                0.,
            )
            .lamp(1500., at(0., 2., 24.))
            .raised(36.);
            put(c, i, |m| {
                portal(m, if n.contains("2x4") { 4.5 } else { 6.5 })
            });
        }
        "Rabs Shelf Bracket" => put(
            c,
            it(
                "Furniture/Living Room/Storage",
                "shelf,bracket,support,hardware",
                9.,
            )
            .wall(54.),
            |m| {
                m.block("frame", [-0.6, 0.6], [0., 0.25], [0., 8.]);
                m.block("frame", [-0.6, 0.6], [0., 9.], [8., 8.25]);
                m.run(
                    "frame",
                    &strip([9., 0.], 8.3, 8.7, FRAC_PI_2 + 0.03, PI - 0.05, 10),
                    -0.25,
                    0.25,
                );
                for z in [1.4, 6.4] {
                    dot6(m, "hole", at(0., 0.2, z), at(0., 0.3, z), 0.16);
                }
            },
        ),
        _ => unknown(row),
    }
}
fn book(m: &mut Mesh, slot: &'static str, w: f64, d: f64, z: f64, h: f64) {
    let (a, b) = (w * 0.5, d * 0.5);
    for z in [[z, z + 0.12], [z + h - 0.12, z + h]] {
        m.block(slot, [-a, a], [-b, b], z);
    }
    m.block(slot, [-a, a], [-b, -b + 0.15], [z + 0.1, z + h - 0.1]);
    m.block(
        "pages",
        [-a + 0.2, a - 0.2],
        [-b + 0.1, b - 0.2],
        [z + 0.1, z + h - 0.1],
    );
}
