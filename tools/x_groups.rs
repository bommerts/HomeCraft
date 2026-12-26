//! Built-up groups: architectural blocks and object assemblies.
//!
//! Each public label is an independent HomeCraft design, composed from the
//! parts below. A group is one object in the plan: finishes change per part
//! name, but its cabinets, plants or chairs cannot be moved separately.
//! Names that identify nothing beyond a number are described in their note.
//!
//! Inches: x runs along the wall, y from the wall into the room, z is up.
//! Furniture faces +y unless it is turned.
use super::*;

/// Starting finishes for the part names introduced in this file.
const PARTS: &[(&str, &str)] = &[
    ("tabletop", "wood-oak"),
    ("legs", "wood-oak"),
    ("chairs", "wood-oak"),
    ("upholstery", "fabric-gray"),
    ("cushion", "fabric-cream"),
    ("pillow", "fabric-navy"),
    ("bedding", "fabric-white"),
    ("blanket", "fabric-blue"),
    ("bedframe", "wood-walnut"),
    ("carcass", "cabinet-white"),
    ("fronts", "cabinet-white"),
    ("pulls", "metal-brushed"),
    ("counter", "counter-quartz-white"),
    ("toe", "plastic-black"),
    ("panel", "cabinet-white"),
    ("steel", "metal-stainless"),
    ("cooktop", "fx-glass-ceramic"),
    ("ovenGlass", "glass-tinted"),
    ("burner", "metal-iron"),
    ("backsplash", "tile-subway-white"),
    ("hood", "metal-stainless"),
    ("shelves", "wood-oak"),
    ("dishes", "ceramic-white"),
    ("bottle", "fx-bottle"),
    ("pot", "tile-terracotta"),
    ("soil", "dirt"),
    ("leaves", "foliage-green"),
    ("leavesAlt", "foliage-dark"),
    ("stems", "bark-brown"),
    ("flowers", "flower-pink"),
    ("rug", "furn-rug-bordered"),
    ("shade", "furn-lampshade"),
    ("lampBase", "metal-brass"),
    ("bulb", "light-bulb"),
    ("books", "paint-navy"),
    ("booksAlt", "paint-terracotta"),
    ("art", "furn-art-landscape"),
    ("roofing", "roof-shingle-charcoal"),
    ("siding", "siding-board-batten-white"),
    ("windows", "glass-tinted"),
    ("door", "door-wood"),
    ("tire", "rubber-black"),
    ("rim", "metal-aluminum"),
    ("carPaint", "furn-car-paint-silver"),
    ("carGlass", "furn-car-glass"),
    ("headlight", "furn-headlight"),
    ("taillight", "furn-taillight"),
    ("skin", "paint-peach"),
    ("hair", "paint-chocolate"),
    ("clothes", "fabric-chambray"),
    ("clothesAlt", "fabric-charcoal"),
    ("shoes", "leather-black"),
    ("clay", "roof-tile-clay"),
    ("mortar", "concrete"),
    ("foam", "rigid-foam"),
    ("core", "concrete"),
    ("rebar", "metal-iron"),
    ("ties", "plastic-black"),
    ("hanger", "metal-galvanized"),
    ("bolts", "metal-galvanized"),
    ("lumber", "lumber-spf"),
    ("membrane", "paint-coral"),
    ("fleece", "fabric-white"),
    ("mulch", "mulch"),
    ("edging", "stone-fieldstone"),
    ("rocks", "stone-river-rock"),
    ("paver", "pavers-gray"),
    ("lattice", "wood-cedar"),
    ("timber", "wood-cedar"),
    ("marking", "paint-white"),
    ("pad", "paint-blue"),
    ("water", "water"),
    ("fixture", "metal-white"),
    ("chain", "metal-brass"),
    ("rope", "fabric-linen"),
    ("crystal", "glass-clear"),
    ("housing", "metal-galvanized"),
    ("spout", "metal-white"),
    ("conduit", "metal-galvanized"),
    ("wire", "rubber-black"),
    ("appliance", "metal-white"),
    ("board", "paint-red"),
    ("boardAlt", "paint-black"),
    ("canopy", "fabric-awning-stripe"),
];

const FLOWER_NOTE: &str = "simplified solid leaves, not a botanical scan";

pub(super) fn add(c: &mut Catalog<'_>, row: Row) {
    let done = bath(c, row)
        || closet(c, row)
        || kitchen(c, row)
        || garden(c, row)
        || building(c, row)
        || lighting(c, row)
        || furniture(c, row)
        || objects(c, row);
    assert!(done, "No group design for {} in {}", row.name, row.folder);
}

fn words(category: &str) -> &'static str {
    match category {
        c if c.starts_with("Plumbing") => "bath,bathroom,shower,tub,vanity,assembly,X18",
        c if c.starts_with("Kitchen") => "kitchen,cabinet,island,cooking,assembly,X18",
        c if c.starts_with("Appliances") => "appliance,kitchen,laundry,assembly,X18",
        c if c.starts_with("Cabinets") => "cabinet,built-in,closet,storage,assembly,X18",
        c if c.starts_with("Outdoor") => "garden,landscape,outdoor,exterior,assembly,X18",
        c if c.starts_with("Decor/Plants") => "plant,potted plant,planter,greenery,X18",
        c if c.starts_with("Lighting") => "light,lighting,lamp,fixture,assembly,X18",
        c if c.starts_with("Structure") => "structure,framing,foundation,construction,X18",
        c if c.starts_with("Roof") => "roof,roofing,tile,downspout,X18",
        c if c.starts_with("Fireplaces") => "fireplace,chimney,hearth,masonry,X18",
        c if c.starts_with("Mechanical") => "mechanical,equipment,utility,X18",
        c if c.starts_with("Furniture") => "furniture,arrangement,set,assembly,X18",
        _ => "assembly,architectural block,X18",
    }
}
fn made(row: Row, category: &'static str, layer: &'static str, note: &str) -> Item {
    let mut it = x_item(row, category)
        .words(words(category))
        .note(format!("HomeCraft interpretation: {note}"));
    it.layer = layer;
    it
}
/// Draws first, so shared palettes only name the parts a model really has.
fn put(c: &mut Catalog<'_>, mut it: Item, draw: impl FnOnce(&mut Mesh)) {
    let mut m = Mesh::new();
    draw(&mut m);
    it.finishes.retain(|f| m.slots.contains(&f.0));
    for f in PARTS {
        if m.slots.contains(&f.0) && !it.finishes.iter().any(|old| old.0 == f.0) {
            it.finishes.push(*f);
        }
    }
    c.add(it, |out| *out = m);
}

// Solids

/// A block centered in plan on c, standing on its z.
fn cb(m: &mut Mesh, s: &'static str, c: P3, size: P3) {
    let [a, b] = [size[0] * 0.5, size[1] * 0.5];
    m.block(
        s,
        [c[0] - a, c[0] + a],
        [c[1] - b, c[1] + b],
        [c[2], c[2] + size[2]],
    );
}
/// The same with softened top and bottom edges.
fn cush(m: &mut Mesh, s: &'static str, c: P3, size: P3) {
    let e = (size[0].min(size[1]).min(size[2]) * 0.25).min(1.2);
    let [a, b, h] = [size[0] * 0.5, size[1] * 0.5, size[2]];
    let ring = |i: f64, z: f64| {
        let q = rect(c[0] - a + i, c[0] + a - i, c[1] - b + i, c[1] + b - i);
        lift(&q, c[2] + z)
    };
    m.loft(
        s,
        &[ring(e, 0.), ring(0., e), ring(0., h - e), ring(e, h)],
        false,
    );
}
fn cyl(m: &mut Mesh, s: &'static str, c: P3, r: f64, h: f64) {
    m.prism(s, &circle(c[0], c[1], r, 12), c[2], c[2] + h);
}
fn cone(m: &mut Mesh, s: &'static str, c: P3, r0: f64, r1: f64, h: f64) {
    let ring = |r: f64, z: f64| lift(&circle(c[0], c[1], r, 12), z);
    m.loft(s, &[ring(r0, c[2]), ring(r1, c[2] + h)], false);
}
fn stick(m: &mut Mesh, s: &'static str, a: P3, b: P3, r: f64) {
    m.tube(s, &[a, b], r, 6);
}
/// A leg that narrows from t at the top to 0.6 t at the floor.
fn taper(m: &mut Mesh, s: &'static str, c: P3, t: f64, h: f64) {
    let ring = |r: f64, z: f64| lift(&rect(c[0] - r, c[0] + r, c[1] - r, c[1] + r), z);
    m.loft(s, &[ring(t * 0.3, c[2]), ring(t * 0.5, c[2] + h)], false);
}
fn legs(m: &mut Mesh, s: &'static str, w: f64, d: f64, h: f64, t: f64) {
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            taper(m, s, at(x * (w - t) * 0.5, y * (d - t) * 0.5, 0.), t, h);
        }
    }
}
/// An open-topped box with walls and floor of thickness t.
fn bin(m: &mut Mesh, s: &'static str, x: P2, y: P2, z: P2, t: f64) {
    let o = rect(x[0], x[1], y[0], y[1]);
    let i = rect(x[0] + t, x[1] - t, y[0] + t, y[1] - t);
    m.loft(
        s,
        &[
            lift(&o, z[0]),
            lift(&o, z[1]),
            lift(&i, z[1]),
            lift(&i, z[0] + t),
        ],
        false,
    );
}
/// Four walls around an open middle.
fn walls4(m: &mut Mesh, s: &'static str, x: P2, y: P2, z: P2, t: f64) {
    let o = rect(x[0], x[1], y[0], y[1]);
    let i = rect(x[0] + t, x[1] - t, y[0] + t, y[1] - t);
    m.loft(
        s,
        &[
            lift(&o, z[0]),
            lift(&o, z[1]),
            lift(&i, z[1]),
            lift(&i, z[0]),
        ],
        true,
    );
}
fn oring(c: P2, a: f64, b: f64, z: f64, n: usize) -> Vec<P3> {
    circle(0., 0., 1., n)
        .iter()
        .map(|p| at(c[0] + p[0] * a, c[1] + p[1] * b, z))
        .collect()
}
/// A faceted ellipsoid, used for clipped shrubs, crowns and stones.
fn blob(m: &mut Mesh, s: &'static str, c: P3, r: P3) {
    let rings: Vec<Vec<P3>> = (0..5)
        .map(|i| {
            let (sin, cos) = lerp(0.3, PI - 0.3, i as f64 / 4.).sin_cos();
            (0..8)
                .map(|j| {
                    let k = if (i + j) % 2 == 0 { 1. } else { 0.88 };
                    let (u, v) = (TAU * j as f64 / 8.).sin_cos();
                    at(
                        c[0] + r[0] * sin * v * k,
                        c[1] + r[1] * sin * u * k,
                        c[2] - r[2] * cos,
                    )
                })
                .collect()
        })
        .collect();
    m.loft(s, &rings, false);
}
/// Eight faces around a point: a blossom, crystal or finial.
fn gem(m: &mut Mesh, s: &'static str, c: P3, r: f64) {
    let ring = |k: f64, z: f64| lift(&circle(c[0], c[1], k, 4), c[2] + z);
    m.loft(s, &[ring(0., -r), ring(r, 0.), ring(0., r)], false);
}
/// One leaf in the vertical plane at angle a around c, from (radius, height)
/// p to q. The middle is raised to give it an arch.
fn leaf(m: &mut Mesh, s: &'static str, c: P3, a: f64, p: P2, q: P2, w: f64, arch: f64) {
    let (sin, cos) = a.sin_cos();
    let pt = |r: f64, z: f64| at(c[0] + r * cos, c[1] + r * sin, c[2] + z);
    let (from, to) = (pt(p[0], p[1]), pt(q[0], q[1]));
    let mid = pt((p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5 + arch);
    let side = at(-sin, cos, 0.);
    let up = unit(cross(unit(sub(to, from)), side));
    let off = |d: P3, k: f64| at(mid[0] + d[0] * k, mid[1] + d[1] * k, mid[2] + d[2] * k);
    let t = 0.09;
    let points = [
        from,
        to,
        off(side, w * 0.5),
        off(up, t),
        off(side, -w * 0.5),
        off(up, -t),
    ];
    let faces: Vec<[usize; 3]> = (0..4)
        .flat_map(|i| {
            let (u, v) = (2 + i, 2 + (i + 1) % 4);
            [[0, u, v], [1, v, u]]
        })
        .collect();
    m.solid(s, &points, &faces);
}
/// A long blade that rises, then droops at the tip.
fn strap(m: &mut Mesh, s: &'static str, c: P3, a: f64, reach: f64, rise: f64, droop: f64, w: f64) {
    let (sin, cos) = a.sin_cos();
    let side = at(-sin, cos, 0.);
    let path = |t: f64| {
        let z = rise * (2. * t - t * t) - droop * t * t;
        at(c[0] + reach * t * cos, c[1] + reach * t * sin, c[2] + z)
    };
    let ring = |t: f64, w: f64| -> Vec<P3> {
        let p = path(t);
        let up = unit(cross(unit(sub(path(t + 0.05), path(t - 0.05))), side));
        [(side, w * 0.5), (up, 0.09), (side, -w * 0.5), (up, -0.09)]
            .iter()
            .map(|(d, k)| at(p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k))
            .collect()
    };
    let mut points = vec![path(0.), path(1.)];
    points.extend(ring(0.4, w));
    points.extend(ring(0.75, w * 0.75));
    let mut faces = Vec::new();
    for i in 0..4 {
        let j = (i + 1) % 4;
        faces.push([0, 2 + i, 2 + j]);
        faces.push([2 + i, 6 + i, 6 + j]);
        faces.push([2 + i, 6 + j, 2 + j]);
        faces.push([1, 6 + j, 6 + i]);
    }
    m.solid(s, &points, &faces);
}
/// Replaces the outlines drawn after `from` with one rectangle in plan.
fn joined(m: &mut Mesh, from: usize, x: P2, y: P2, z: f64) {
    let q: Vec<P3> = rect(x[0], x[1], y[0], y[1])
        .iter()
        .map(|p| m.frame.point(at(p[0], p[1], z)))
        .collect();
    let pts = hull(&q.iter().map(|p| [p[0], p[1]]).collect::<Vec<P2>>());
    m.outlines.truncate(from);
    m.outlines.push(Outline {
        area: area2(&pts).abs(),
        top: q[0][2],
        glass: false,
        pts,
    });
}

// Cabinets and appliances

/// A door or drawer front at y. Pull: 0 none, 1 level, 2 left, 3 right.
fn front(m: &mut Mesh, x: P2, z: P2, y: f64, shaker: bool, pull: usize) {
    let (x, z) = ([x[0] + 0.12, x[1] - 0.12], [z[0] + 0.12, z[1] - 0.12]);
    m.block("fronts", x, [y, y + 0.55], z);
    if shaker && x[1] - x[0] > 7. && z[1] - z[0] > 7. {
        let q = |k: f64| rect(x[0] + k, x[1] - k, z[0] + k, z[1] - k);
        m.border("fronts", &q(0.), &q(2.2), y + 0.5, y + 0.85);
    }
    let (y0, y1) = (y + 0.5, y + 1.7);
    match pull {
        1 => {
            let c = (x[0] + x[1]) * 0.5;
            let l = ((x[1] - x[0]) * 0.22).min(4.);
            m.block("pulls", [c - l, c + l], [y0, y1], [z[1] - 1.9, z[1] - 1.4]);
        }
        2 | 3 => {
            let c = if pull == 2 { x[0] + 1.2 } else { x[1] - 1.2 };
            let top = if z[0] > 40. { z[0] + 7. } else { z[1] - 1.5 };
            m.block("pulls", [c - 0.25, c + 0.25], [y0, y1], [top - 5., top]);
        }
        _ => {}
    }
}
/// Base cabinets from the wall to depth d. One letter per bay: d door and
/// drawer, p pair of doors, w three drawers, s sink base, o open, x panel.
fn base(m: &mut Mesh, x: P2, d: f64, bays: &str, shaker: bool) {
    m.block("toe", [x[0] + 0.3, x[1] - 0.3], [0.5, d - 3.], [0., 4.1]);
    let l = (x[1] - x[0]) / bays.len() as f64;
    for (i, k) in bays.bytes().enumerate() {
        let a = [x[0] + l * i as f64, x[0] + l * (i + 1) as f64];
        let c = (a[0] + a[1]) * 0.5;
        match k {
            b'o' => {
                for s in [[a[0], a[0] + 0.75], [a[1] - 0.75, a[1]]] {
                    m.block("carcass", s, [0., d], [4., 34.5]);
                }
                let inside = [a[0] + 0.75, a[1] - 0.75];
                m.block("carcass", inside, [0., 0.5], [4., 34.5]);
                for z in [4., 18.5, 33.75] {
                    m.block("carcass", inside, [0.5, d], [z, z + 0.75]);
                }
                continue;
            }
            b's' => {
                m.block("carcass", a, [0., d], [4., 24.]);
                m.block("carcass", a, [d - 1., d], [24., 34.5]);
            }
            _ => m.block("carcass", a, [0., d], [4., 34.5]),
        }
        match k {
            b'w' => {
                for z in [[4.4, 15.4], [15.6, 26.6], [26.8, 34.3]] {
                    front(m, a, z, d, shaker, 1);
                }
            }
            b'x' => front(m, a, [4.4, 34.3], d, shaker, 0),
            b'd' => {
                front(m, a, [28.3, 34.3], d, shaker, 1);
                front(m, a, [4.4, 28.1], d, shaker, 3);
            }
            _ => {
                if k == b's' {
                    front(m, a, [28.3, 34.3], d, shaker, 0);
                }
                let top = if k == b's' { 28.1 } else { 34.3 };
                front(m, [a[0], c], [4.4, top], d, shaker, 3);
                front(m, [c, a[1]], [4.4, top], d, shaker, 2);
            }
        }
    }
}
/// A counter 1.5 thick from z, with a hole for each x range over y range hy.
fn counter(m: &mut Mesh, x: P2, y: P2, z: f64, holes: &[P2], hy: P2) {
    let (from, h) = (m.outlines.len(), [z, z + 1.5]);
    if holes.is_empty() {
        m.block("counter", x, y, h);
        return;
    }
    m.block("counter", x, [y[0], hy[0]], h);
    m.block("counter", x, [hy[1], y[1]], h);
    let mut a = x[0];
    for hole in holes {
        m.block("counter", [a, hole[0]], hy, h);
        a = hole[1];
    }
    m.block("counter", [a, x[1]], hy, h);
    joined(m, from, x, y, z + 1.5);
}
/// An undermounted bowl for a counter hole, with its tap behind it.
fn bowl(m: &mut Mesh, x: P2, y: P2, top: f64, deep: f64, tap_h: f64) {
    bin(
        m,
        "sink",
        [x[0] - 0.4, x[1] + 0.4],
        [y[0] - 0.4, y[1] + 0.4],
        [top - deep, top - 1.5],
        0.4,
    );
    let c = [(x[0] + x[1]) * 0.5, (y[0] + y[1]) * 0.5];
    cyl(m, "metal", at(c[0], c[1], top - deep + 0.35), 1.6, 0.2);
    m.mark(&rect(x[0], x[1], y[0], y[1]), true, false);
    tap(m, at(c[0], y[0] - 1.8, top), tap_h, (y[1] - y[0]) * 0.55);
}
/// A gooseneck tap with a side lever, reaching toward +y.
fn tap(m: &mut Mesh, p: P3, h: f64, reach: f64) {
    m.place(p, 0., |m| {
        cyl(m, "metal", at(0., 0., 0.), 1.1, 0.4);
        let path = [
            (0., 0.2),
            (0., 0.72),
            (0.16, 0.93),
            (0.5, 1.),
            (0.84, 0.93),
            (1., 0.7),
        ]
        .map(|(y, z)| at(0., y * reach, z * h));
        m.tube("metal", &path, 0.5, 6);
        stick(
            m,
            "metal",
            at(0.3, 0., h * 0.35),
            at(2.8, 0., h * 0.45),
            0.25,
        );
    });
}
/// Wall cabinets with n doors, 12 deep.
fn uppers(m: &mut Mesh, x: P2, z: P2, n: usize, shaker: bool, glass: bool) {
    m.block("carcass", x, [0., 12.], z);
    let l = (x[1] - x[0]) / n as f64;
    for i in 0..n {
        let a = [x[0] + l * i as f64, x[0] + l * (i + 1) as f64];
        if glass {
            let q = |k: f64| rect(a[0] + k, a[1] - k, z[0] + k, z[1] - k);
            m.border("fronts", &q(0.12), &q(2.), 12., 12.8);
            m.block(
                "glass",
                [a[0] + 1.8, a[1] - 1.8],
                [12.1, 12.4],
                [z[0] + 1.8, z[1] - 1.8],
            );
        } else {
            front(m, a, z, 12., shaker, if i % 2 == 0 { 3 } else { 2 });
        }
    }
}
fn open_shelves(m: &mut Mesh, x: P2, levels: &[f64], d: f64) {
    for (k, &z) in levels.iter().enumerate() {
        m.block("shelves", x, [0., d], [z, z + 1.6]);
        let n = ((x[1] - x[0]) / 8.).floor().max(1.) as usize;
        for i in 0..n {
            let a = lerp(x[0], x[1], (i as f64 + 0.5) / n as f64);
            if (i + k) % 2 == 0 {
                cone(m, "dishes", at(a, d * 0.5, z + 1.6), 1.5, 2.9, 3.);
            } else {
                cyl(m, "dishes", at(a, d * 0.5, z + 1.6), 1.6, 5.);
            }
        }
    }
}
fn burners(m: &mut Mesh, x: P2, y: P2, z: f64, n: usize) {
    m.block("cooktop", x, y, [z, z + 0.4]);
    for i in 0..n {
        for t in [0.28, 0.74] {
            let a = lerp(x[0], x[1], (i as f64 + 0.5) / n as f64);
            let c = at(a, lerp(y[0], y[1], t), z + 0.4);
            m.lathe(
                "burner",
                [c[0], c[1]],
                &[
                    [3.6, c[2]],
                    [3.6, c[2] + 0.35],
                    [2.6, c[2] + 0.35],
                    [2.6, c[2] + 0.1],
                ],
                10,
            );
        }
    }
}
fn range(m: &mut Mesh, x: f64, w: f64) {
    let a = [x - w * 0.5 + 0.1, x + w * 0.5 - 0.1];
    m.block("toe", [a[0] + 0.5, a[1] - 0.5], [1., 22.], [0., 4.1]);
    m.block("steel", a, [0., 25.], [4., 35.6]);
    let doors = if w >= 48. { 2 } else { 1 };
    let l = (a[1] - a[0]) / doors as f64;
    for i in 0..doors {
        let b = [a[0] + l * i as f64 + 0.3, a[0] + l * (i + 1) as f64 - 0.3];
        m.block("steel", b, [25., 26.2], [8., 29.]);
        m.block(
            "ovenGlass",
            [b[0] + 4., b[1] - 4.],
            [26.1, 26.4],
            [12., 23.],
        );
        m.block("steel", [b[0] + 2., b[1] - 2.], [26.8, 27.8], [26., 27.]);
        for h in [b[0] + 3., b[1] - 3.5] {
            m.block("steel", [h, h + 0.5], [26.1, 27.], [26.2, 26.8]);
        }
    }
    let n = (w / 15.).round().max(2.) as usize;
    for i in 0..n * 2 {
        let k = lerp(a[0] + 3., a[1] - 3., i as f64 / (n * 2 - 1) as f64);
        m.block("burner", [k - 0.8, k + 0.8], [25., 26.5], [31.5, 33.1]);
    }
    burners(m, a, [1., 25.], 35.6, n);
}
/// 0 steel canopy, 1 tapered wood, 2 swept plaster, 3 plain box, 4 mantel.
fn hood(m: &mut Mesh, x: f64, w: f64, kind: usize, z: P2) {
    let r = |a: f64, y: f64, h: f64| lift(&rect(x - a, x + a, 0., y), h);
    let a = w * 0.5;
    match kind {
        0 => {
            m.loft(
                "hood",
                &[
                    r(a, 20., z[0]),
                    r(a, 20., z[0] + 3.),
                    r(6., 11., z[0] + 13.),
                    r(6., 11., z[1]),
                ],
                false,
            );
        }
        1 => {
            m.block(
                "hood",
                [x - a - 0.6, x + a + 0.6],
                [0., 21.],
                [z[0], z[0] + 5.],
            );
            m.loft(
                "hood",
                &[r(a, 20., z[0] + 5.), r(a * 0.7, 14., z[1] - 3.)],
                false,
            );
            m.block(
                "hood",
                [x - a * 0.8, x + a * 0.8],
                [0., 16.],
                [z[1] - 3., z[1]],
            );
        }
        2 => {
            let t = [
                (1., 21., 0.),
                (1., 21., 0.12),
                (0.78, 17.2, 0.3),
                (0.64, 14.6, 0.55),
                (0.58, 13.2, 1.),
            ];
            let rings: Vec<_> = t
                .iter()
                .map(|k| r(a * k.0, k.1, lerp(z[0], z[1], k.2)))
                .collect();
            m.loft("hood", &rings, false);
        }
        3 => {
            m.block("hood", [x - a, x + a], [0., 19.], [z[0], z[1]]);
            m.block(
                "steel",
                [x - a - 0.2, x + a + 0.2],
                [0., 19.2],
                [z[0] + 2., z[0] + 3.4],
            );
        }
        _ => {
            m.block("hood", [x - a, x + a], [0., 16.], [z[0] + 6., z[1]]);
            m.block(
                "hood",
                [x - a - 3., x + a + 3.],
                [0., 21.],
                [z[0] + 4., z[0] + 7.],
            );
            for s in [-1., 1.] {
                let c = x + s * (a - 2.);
                m.run(
                    "hood",
                    &[
                        [0., z[0] - 8.],
                        [4., z[0] - 7.],
                        [8., z[0]],
                        [18., z[0] + 4.],
                        [0., z[0] + 4.],
                    ],
                    c - 2.,
                    c + 2.,
                );
            }
        }
    }
    m.block(
        "burner",
        [x - a + 3., x + a - 3.],
        [3., 17.],
        [z[0] - 0.3, z[0] + 0.1],
    );
}
/// Refrigerator column. 0 French doors, 1 single door, 2 paneled pair,
/// 3 paneled single door.
fn fridge(m: &mut Mesh, x: P2, h: f64, kind: usize) {
    let skin = if kind > 1 { "panel" } else { "steel" };
    let d = 25.;
    m.block("steel", x, [0., d], [3.5, h]);
    m.block("toe", [x[0] + 0.3, x[1] - 0.3], [1., d - 1.], [0., 3.6]);
    let c = (x[0] + x[1]) * 0.5;
    let split = if kind == 0 || kind == 2 { 28. } else { 3.8 };
    let mut leaf = |p: P2, z: P2, hx: Option<f64>| {
        m.block(
            skin,
            [p[0] + 0.12, p[1] - 0.12],
            [d, d + 1.6],
            [z[0] + 0.12, z[1] - 0.12],
        );
        match hx {
            Some(k) => m.block(
                "pulls",
                [k - 0.5, k + 0.5],
                [d + 1.5, d + 3.4],
                [lerp(z[0], z[1], 0.2), lerp(z[0], z[1], 0.75)],
            ),
            None => m.block(
                "pulls",
                [p[0] + 4., p[1] - 4.],
                [d + 1.5, d + 3.4],
                [z[1] - 3., z[1] - 2.],
            ),
        }
    };
    if split > 10. {
        leaf(x, [4., split], None);
        leaf([x[0], c], [split, h], Some(c - 1.4));
        leaf([c, x[1]], [split, h], Some(c + 1.4));
    } else {
        leaf(x, [4., h - 6.], Some(x[1] - 2.));
        m.block(
            "steel",
            [x[0] + 0.5, x[1] - 0.5],
            [d, d + 0.8],
            [h - 5.7, h - 0.2],
        );
    }
}
fn stool(m: &mut Mesh, h: f64, back: bool) {
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            stick(
                m,
                "chairs",
                at(x * 7.6, y * 7.2, 0.),
                at(x * 5.6, y * 5.2, h - 1.8),
                0.6,
            );
        }
        m.block(
            "chairs",
            [x * 6.8 - 0.4, x * 6.8 + 0.4],
            [-6.4, 6.4],
            [8., 8.8],
        );
    }
    m.block("chairs", [-6.8, 6.8], [6., 6.8], [9., 9.8]);
    cush(m, "upholstery", at(0., 0., h - 2.2), at(16., 15., 2.2));
    if back {
        cush(m, "upholstery", at(0., -7.2, h + 4.), at(15., 1.8, 8.));
        for x in [-5., 5.] {
            m.block("chairs", [x - 0.4, x + 0.4], [-7.6, -6.8], [h - 1., h + 5.]);
        }
    }
}

#[derive(Clone, Copy)]
struct Isl {
    w: f64,
    /// Cabinets that face the cook, and those on the other side.
    near: &'static str,
    far: &'static str,
    deep: f64,
    over: f64,
    seats: usize,
    sink: Option<f64>,
    hob: Option<f64>,
    shaker: bool,
    fall: bool,
    posts: bool,
}
const ISLAND: Isl = Isl {
    w: 72.,
    near: "dwd",
    far: "",
    deep: 24.,
    over: 12.,
    seats: 0,
    sink: None,
    hob: None,
    shaker: true,
    fall: false,
    posts: false,
};
fn island(m: &mut Mesh, i: Isl) {
    let a = i.w * 0.5;
    let c = a - if i.fall { 2. } else { 1.5 };
    base(m, [-c, c], i.deep, i.near, i.shaker);
    let mut back = 0.;
    if i.far.is_empty() {
        m.block("panel", [-c, c], [-0.75, 0.], [0., 34.5]);
    } else {
        m.place(at(0., 0., 0.), PI, |m| {
            base(m, [-c, c], 12., i.far, i.shaker)
        });
        back = 12.8;
    }
    let y = [-back - i.over, i.deep + 1.5];
    let hole = i.sink.map(|x| [x - 10., x + 10.]);
    counter(m, [-a, a], y, 34.5, hole.as_slice(), [6., 21.]);
    if let Some(h) = hole {
        bowl(m, h, [6., 21.], 36., 9., 15.);
    }
    if let Some(x) = i.hob {
        burners(m, [x - 15., x + 15.], [2., 22.], 36., 2);
    }
    if i.fall {
        for x in [[-a, -a + 1.5], [a - 1.5, a]] {
            m.block("counter", x, y, [0., 34.5]);
        }
    }
    if i.posts {
        for x in [-a + 3., a - 3.] {
            m.place(at(x, y[0] + 3., 0.), 0., |m| turned(m, "legs", 2., 34.5));
        }
    }
    let gap = (i.w - if i.posts { 10. } else { 0. }) / i.seats.max(1) as f64;
    for k in 0..i.seats {
        let x = gap * (k as f64 + 0.5 - i.seats as f64 * 0.5);
        m.place(at(x, y[0] - 1., 0.), 0., |m| stool(m, 25., i.shaker));
    }
}
/// A turned post around the origin.
fn turned(m: &mut Mesh, s: &'static str, r: f64, h: f64) {
    let q = [
        (0.7, 0.),
        (0.7, 0.06),
        (0.5, 0.09),
        (0.95, 0.3),
        (0.6, 0.62),
        (0.9, 0.68),
        (0.9, 1.),
    ];
    m.lathe(s, [0., 0.], &q.map(|(k, z)| [r * k, h * z]), 10);
}

#[derive(Clone, Copy)]
struct Cook {
    range: f64,
    hood: usize,
    left: &'static str,
    right: &'static str,
    side: f64,
    /// 0 none, 1 cabinets, 2 glass doors, 3 open shelves.
    over: usize,
    shaker: bool,
    top: f64,
}
fn cooking(m: &mut Mesh, k: Cook) {
    let r = k.range * 0.5;
    let a = r + k.side;
    base(m, [-a, -r], 24., k.left, k.shaker);
    base(m, [r, a], 24., k.right, k.shaker);
    counter(m, [-a - 0.5, -r], [0., 25.5], 34.5, &[], [0., 0.]);
    counter(m, [r, a + 0.5], [0., 25.5], 34.5, &[], [0., 0.]);
    range(m, 0., k.range);
    let hw = r + 3.;
    let splash = if k.over == 1 || k.over == 2 { 54. } else { 66. };
    m.block("backsplash", [-hw, hw], [0., 0.35], [36., 68.]);
    for s in [[-a, -hw], [hw, a]] {
        if s[1] - s[0] > 0.5 {
            m.block("backsplash", s, [0., 0.35], [36., splash]);
        }
    }
    hood(m, 0., hw * 2., k.hood, [68., k.top]);
    for s in [[-a, -hw - 1.], [hw + 1., a]] {
        let n = ((s[1] - s[0]) / 16.).round().max(1.) as usize;
        match k.over {
            1 | 2 => uppers(m, s, [54., k.top], n, k.shaker, k.over == 2),
            3 => open_shelves(m, s, &[54., 68.], 10.),
            _ => {}
        }
    }
}

// Plants

/// Returns the height of the soil. Forms: 0 tapered, 1 cylinder, 2 bowl,
/// 3 square, 4 cylinder on a stand.
fn pot(m: &mut Mesh, form: usize, r: f64, h: f64) -> f64 {
    let z = if form == 4 { 8. } else { 0. };
    let top = z + h;
    let soil = top - h * 0.14;
    match form {
        3 => {
            bin(m, "pot", [-r, r], [-r, r], [0., h], 0.9);
            cb(
                m,
                "soil",
                at(0., 0., 0.8),
                at(r * 2. - 1.9, r * 2. - 1.9, soil - 0.8),
            );
            return soil;
        }
        2 => m.lathe(
            "pot",
            [0., 0.],
            &[
                [r * 0.5, 0.],
                [r * 0.9, h * 0.45],
                [r, h],
                [r * 0.9, h],
                [r * 0.86, soil - 0.2],
            ],
            14,
        ),
        _ => {
            let foot = if form == 0 { 0.66 } else { 0.94 };
            m.lathe(
                "pot",
                [0., 0.],
                &[
                    [r * foot, z],
                    [r, top],
                    [r * 0.88, top],
                    [r * 0.85, soil - 0.2],
                ],
                14,
            );
        }
    }
    if form == 4 {
        for i in 0..4 {
            let (s, c) = (FRAC_PI_4 + FRAC_PI_2 * i as f64).sin_cos();
            stick(
                m,
                "legs",
                at(c * r * 1.05, s * r * 1.05, 0.),
                at(c * r * 0.95, s * r * 0.95, z + 3.),
                0.5,
            );
        }
        cyl(m, "legs", at(0., 0., z - 0.8), r * 0.94, 0.8);
    }
    cyl(m, "soil", at(0., 0., soil - 0.3), r * 0.84, 0.35);
    soil
}
/// A named plant growing from c. Size is its approximate height.
fn plant(m: &mut Mesh, kind: &str, c: P3, h: f64) {
    let turn = |i: usize| i as f64 * 2.399_963;
    let l = "leaves";
    match kind {
        "fern" => {
            for i in 0..16 {
                let t = i as f64 / 15.;
                strap(
                    m,
                    l,
                    c,
                    turn(i),
                    h * lerp(0.35, 0.8, t),
                    h * lerp(1., 0.75, t),
                    h * lerp(0.2, 0.75, t),
                    h * 0.12,
                );
            }
        }
        "snake" => {
            for i in 0..11 {
                let t = i as f64 / 10.;
                let s = if i % 3 == 0 { "leavesAlt" } else { l };
                leaf(
                    m,
                    s,
                    c,
                    turn(i),
                    [h * 0.05 * t, 0.],
                    [h * 0.2 * t, h * lerp(1., 0.55, t)],
                    h * 0.11,
                    0.,
                );
            }
        }
        "yucca" | "succulent" => {
            let low = kind == "succulent";
            for i in 0..24 {
                let e = lerp(1.45, if low { 0.25 } else { 0.35 }, i as f64 / 23.);
                let k = h * if low { 0.9 } else { 1. };
                leaf(
                    m,
                    l,
                    c,
                    turn(i),
                    [0.3, 0.],
                    [k * e.cos(), k * e.sin()],
                    h * if low { 0.18 } else { 0.08 },
                    0.,
                );
            }
        }
        "jade" => {
            for i in 0..7 {
                let (s, k) = turn(i).sin_cos();
                let r = h * (0.12 + 0.045 * i as f64);
                let tip = at(
                    c[0] + k * r,
                    c[1] + s * r,
                    c[2] + h * (0.95 - 0.06 * i as f64),
                );
                stick(m, "stems", c, tip, h * 0.025);
                for j in 0..5 {
                    leaf(
                        m,
                        l,
                        tip,
                        turn(j),
                        [0., -h * 0.03],
                        [h * 0.13, h * 0.06],
                        h * 0.1,
                        0.,
                    );
                }
            }
        }
        "lily" => {
            for i in 0..14 {
                strap(
                    m,
                    l,
                    c,
                    turn(i),
                    h * (0.3 + 0.025 * i as f64),
                    h * 0.75,
                    h * 0.35,
                    h * 0.13,
                );
            }
            for i in 0..4 {
                let (s, k) = turn(i + 3).sin_cos();
                let tip = at(
                    c[0] + k * h * 0.16,
                    c[1] + s * h * 0.16,
                    c[2] + h * (0.85 + 0.04 * i as f64),
                );
                stick(m, "stems", c, tip, 0.15);
                for j in 0..5 {
                    leaf(
                        m,
                        "flowers",
                        tip,
                        turn(j),
                        [0., 0.],
                        [h * 0.1, h * 0.09],
                        h * 0.07,
                        0.,
                    );
                }
            }
        }
        "monstera" | "calathea" | "rubber" => {
            let (n, wide) = match kind {
                "monstera" => (11, 0.36),
                "calathea" => (15, 0.2),
                _ => (13, 0.17),
            };
            for i in 0..n {
                let t = i as f64 / (n - 1) as f64;
                let (r, z) = if kind == "rubber" {
                    (h * 0.05, h * lerp(0.95, 0.25, t))
                } else {
                    (h * lerp(0.08, 0.32, t), h * lerp(0.85, 0.4, t))
                };
                let (s, k) = turn(i).sin_cos();
                let tip = at(c[0] + k * r, c[1] + s * r, c[2] + z);
                if kind != "rubber" {
                    stick(m, "stems", c, tip, h * 0.012);
                }
                let part = if i % 3 == 2 { "leavesAlt" } else { l };
                leaf(
                    m,
                    part,
                    tip,
                    turn(i),
                    [-h * 0.04, 0.],
                    [h * 0.3, h * lerp(0.12, -0.1, t)],
                    h * wide,
                    h * 0.04,
                );
                if kind == "monstera" {
                    // Two side lobes suggest the split leaf.
                    for d in [-0.75, 0.75] {
                        leaf(
                            m,
                            part,
                            tip,
                            turn(i) + d,
                            [0., 0.],
                            [h * 0.24, h * lerp(0.08, -0.08, t)],
                            h * 0.1,
                            h * 0.03,
                        );
                    }
                }
            }
            if kind == "rubber" {
                stick(m, "stems", c, at(c[0], c[1], c[2] + h * 0.96), h * 0.018);
            }
        }
        "zz" => {
            for i in 0..8 {
                let a = turn(i);
                let (s, k) = a.sin_cos();
                let r = h * (0.12 + 0.05 * i as f64);
                let tip = at(
                    c[0] + k * r,
                    c[1] + s * r,
                    c[2] + h * (1. - 0.05 * i as f64),
                );
                stick(m, "stems", c, tip, h * 0.013);
                for j in 0..5 {
                    let t = 0.4 + 0.14 * j as f64;
                    let p = std::array::from_fn(|q| lerp(c[q], tip[q], t));
                    for d in [-1.2, 1.2] {
                        leaf(
                            m,
                            l,
                            p,
                            a + d,
                            [0., 0.],
                            [h * 0.14, h * 0.05],
                            h * 0.065,
                            0.,
                        );
                    }
                }
            }
        }
        "palm" => {
            for i in 0..9 {
                let a = turn(i);
                let (s, k) = a.sin_cos();
                let r = h * (0.12 + 0.035 * i as f64);
                let tip = at(
                    c[0] + k * r,
                    c[1] + s * r,
                    c[2] + h * (0.82 - 0.05 * i as f64),
                );
                stick(m, "stems", c, tip, h * 0.01);
                for j in -3..=3 {
                    let d = j as f64 * 0.36;
                    leaf(
                        m,
                        l,
                        tip,
                        a + d,
                        [0., 0.],
                        [h * 0.26, h * (0.14 - 0.05 * d.abs())],
                        h * 0.05,
                        h * 0.02,
                    );
                }
            }
        }
        "dracaena" | "cane" => {
            let canes: &[(f64, f64, f64)] = if kind == "cane" {
                &[(-0.06, 0.02, 0.72), (0.07, 0.05, 0.5), (0.01, -0.07, 0.3)]
            } else {
                &[(0., 0., 0.62), (0.08, -0.05, 0.36)]
            };
            for (i, (x, y, z)) in canes.iter().enumerate() {
                let foot = at(c[0] + x * h, c[1] + y * h, c[2] - 0.1);
                let top = at(foot[0], foot[1], c[2] + z * h);
                stick(m, "stems", foot, top, h * 0.028);
                for j in 0..14 {
                    let e = lerp(1.4, 0.2, j as f64 / 13.);
                    let k = h * 0.36;
                    if kind == "cane" {
                        leaf(
                            m,
                            l,
                            top,
                            turn(j) + i as f64,
                            [0.2, -0.3],
                            [k * e.cos(), k * e.sin()],
                            h * 0.045,
                            0.,
                        );
                    } else {
                        strap(
                            m,
                            l,
                            top,
                            turn(j) + i as f64,
                            k * (0.35 + e.cos() * 0.6),
                            k * 0.9,
                            k * (1.4 - e),
                            h * 0.045,
                        );
                    }
                }
            }
        }
        "pothos" => {
            for i in 0..22 {
                let t = i as f64 / 21.;
                let r = h * lerp(0.1, 0.55, t);
                let (s, k) = turn(i).sin_cos();
                let p = at(c[0] + k * r, c[1] + s * r, c[2] + h * lerp(0.75, 0.25, t));
                let part = if i % 4 == 0 { "leavesAlt" } else { l };
                stick(m, "stems", c, p, 0.12);
                leaf(
                    m,
                    part,
                    p,
                    turn(i),
                    [-0.4, 0.2],
                    [h * 0.26, -h * 0.12],
                    h * 0.2,
                    h * 0.04,
                );
            }
        }
        "cactus" => {
            let ribbed = |m: &mut Mesh, p: P3, r: f64, z: f64| {
                let ring = |k: f64, dz: f64| -> Vec<P3> {
                    circle(0., 0., r * k, 16)
                        .iter()
                        .enumerate()
                        .map(|(i, q)| {
                            let b = if i % 2 == 0 { 1. } else { 0.8 };
                            at(p[0] + q[0] * b, p[1] + q[1] * b, p[2] + dz)
                        })
                        .collect()
                };
                m.loft(
                    l,
                    &[
                        ring(0.85, 0.),
                        ring(1., z * 0.3),
                        ring(0.95, z - r),
                        ring(0.6, z - r * 0.25),
                        ring(0.15, z),
                    ],
                    false,
                );
            };
            ribbed(m, at(c[0], c[1], c[2] - 0.1), h * 0.11, h);
            for (s, z, k) in [(-1., 0.38, 0.4), (1., 0.52, 0.3)] {
                let x = c[0] + s * h * 0.2;
                stick(
                    m,
                    l,
                    at(c[0], c[1], c[2] + h * z),
                    at(x, c[1], c[2] + h * (z + 0.03)),
                    h * 0.05,
                );
                ribbed(m, at(x, c[1], c[2] + h * (z - 0.04)), h * 0.065, h * k);
            }
            gem(m, "flowers", at(c[0], c[1], c[2] + h + 0.3), h * 0.035);
        }
        "hibiscus" => {
            for i in 0..6 {
                let a = turn(i);
                let (s, k) = a.sin_cos();
                let r = h * (0.05 + 0.055 * i as f64);
                let tip = at(
                    c[0] + k * r,
                    c[1] + s * r,
                    c[2] + h * (0.92 - 0.05 * i as f64),
                );
                stick(m, "stems", c, tip, h * 0.013);
                for j in 0..5 {
                    let t = 0.4 + 0.12 * j as f64;
                    let p = std::array::from_fn(|q| lerp(c[q], tip[q], t));
                    leaf(
                        m,
                        l,
                        p,
                        a + turn(j),
                        [0., 0.],
                        [h * 0.2, h * 0.03],
                        h * 0.12,
                        0.3,
                    );
                }
                for j in 0..5 {
                    leaf(
                        m,
                        "flowers",
                        tip,
                        TAU * j as f64 / 5.,
                        [0., 0.],
                        [h * 0.09, h * 0.05],
                        h * 0.09,
                        0.,
                    );
                }
            }
        }
        "grass" => {
            for i in 0..15 {
                let t = i as f64 / 14.;
                strap(
                    m,
                    l,
                    c,
                    turn(i),
                    h * lerp(0.12, 0.65, t),
                    h,
                    h * lerp(0.05, 0.55, t),
                    h * 0.045,
                );
            }
        }
        "hosta" => {
            for i in 0..12 {
                let t = i as f64 / 11.;
                let part = if i % 3 == 0 { "leavesAlt" } else { l };
                leaf(
                    m,
                    part,
                    c,
                    turn(i),
                    [0.2, 0.],
                    [h * lerp(0.3, 1., t), h * lerp(0.9, 0.35, t)],
                    h * 0.45,
                    h * 0.2,
                );
            }
        }
        "boxwood" => blob(
            m,
            l,
            at(c[0], c[1], c[2] + h * 0.46),
            at(h * 0.52, h * 0.52, h * 0.48),
        ),
        "bloom" => {
            blob(
                m,
                l,
                at(c[0], c[1], c[2] + h * 0.4),
                at(h * 0.6, h * 0.6, h * 0.42),
            );
            for i in 0..9 {
                let r = h * 0.5 * (i as f64 / 9.).sqrt();
                let (s, k) = turn(i).sin_cos();
                let z = h * (0.4 + 0.42 * (1. - (r / (h * 0.62)).powi(2)).sqrt());
                gem(
                    m,
                    "flowers",
                    at(c[0] + k * r, c[1] + s * r, c[2] + z),
                    h * 0.1,
                );
            }
        }
        "conifer" => {
            stick(
                m,
                "stems",
                at(c[0], c[1], c[2] - 0.1),
                at(c[0], c[1], c[2] + h * 0.2),
                h * 0.03,
            );
            for (r, z, k) in [(0.3, 0.1, 0.42), (0.23, 0.36, 0.38), (0.15, 0.62, 0.38)] {
                cone(
                    m,
                    "leavesAlt",
                    at(c[0], c[1], c[2] + h * z),
                    h * r,
                    h * 0.01,
                    h * k,
                );
            }
        }
        "tree" => {
            let top = at(c[0], c[1], c[2] + h * 0.55);
            stick(m, "stems", at(c[0], c[1], c[2] - 0.1), top, h * 0.025);
            for (x, y, z, r) in [
                (0., 0., 0.76, 0.24),
                (-0.16, 0.08, 0.6, 0.2),
                (0.16, -0.06, 0.62, 0.2),
            ] {
                blob(
                    m,
                    l,
                    at(c[0] + x * h, c[1] + y * h, c[2] + z * h),
                    at(r * h, r * h, r * h * 0.95),
                );
            }
        }
        "weed" => {
            for i in 0..9 {
                leaf(
                    m,
                    l,
                    c,
                    turn(i),
                    [0.1, 0.1],
                    [h * 0.7, h * (0.2 + 0.03 * i as f64)],
                    h * 0.16,
                    h * 0.1,
                );
            }
            for i in 0..3 {
                let (s, k) = turn(i + 1).sin_cos();
                let p = at(
                    c[0] + k * h * 0.12,
                    c[1] + s * h * 0.12,
                    c[2] + h * (0.95 - 0.12 * i as f64),
                );
                stick(m, "leavesAlt", c, p, 0.12);
                gem(m, "flowers", p, h * 0.06);
            }
        }
        _ => panic!("Unknown plant {kind}"),
    }
}
fn potted(m: &mut Mesh, form: usize, r: f64, h: f64, kind: &str, tall: f64) {
    let z = pot(m, form, r, h);
    plant(m, kind, at(0., 0., z), tall);
}
/// Mulched bed with an optional stone edge and a list of plants.
fn planting(m: &mut Mesh, q: &[P2], edge: bool, list: &[(&str, f64, f64, f64)]) {
    m.prism("mulch", q, 0., 2.5);
    if edge {
        for i in 0..q.len() {
            let (a, b) = (q[i], q[(i + 1) % q.len()]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let n = (l / 14.).round().max(1.) as usize;
            let s = l / n as f64;
            m.place(at(a[0], a[1], 0.), (b[1] - a[1]).atan2(b[0] - a[0]), |m| {
                for k in 0..n {
                    let h = if k % 2 == 0 { 4.2 } else { 3.6 };
                    m.block(
                        "edging",
                        [s * k as f64 + 0.2, s * (k + 1) as f64 - 0.2],
                        [-2.5, 2.5],
                        [0., h],
                    );
                }
            });
        }
    }
    for &(kind, x, y, h) in list {
        if kind == "rock" {
            blob(
                m,
                "rocks",
                at(x, y, h * 0.3 + 1.),
                at(h, h * 0.75, h * 0.55),
            );
        } else {
            plant(m, kind, at(x, y, 2.4), h);
        }
    }
}

// Furniture

fn chair(m: &mut Mesh, kind: &str) {
    match kind {
        "parsons" => {
            legs(m, "chairs", 17., 17., 14., 1.8);
            cush(m, "upholstery", at(0., 0., 14.), at(19., 19., 5.));
            cush(m, "upholstery", at(0., -8.6, 18.), at(19., 3., 20.));
        }
        "metal" => {
            for x in [-1., 1.] {
                stick(
                    m,
                    "steel",
                    at(x * 8.4, 8., 0.),
                    at(x * 7.2, 6.6, 17.4),
                    0.55,
                );
                m.tube(
                    "steel",
                    &[
                        at(x * 8.4, -9.4, 0.),
                        at(x * 7.2, -7.2, 17.4),
                        at(x * 7., -8.8, 33.),
                    ],
                    0.55,
                    6,
                );
                m.block(
                    "steel",
                    [x * 7.8 - 0.3, x * 7.8 + 0.3],
                    [-8., 7.2],
                    [8., 8.7],
                );
            }
            cush(m, "steel", at(0., 0., 17.), at(16.5, 16., 1.4));
            m.tube(
                "steel",
                &[
                    at(-7., -8.8, 33.),
                    at(-4., -9.6, 34.),
                    at(4., -9.6, 34.),
                    at(7., -8.8, 33.),
                ],
                0.6,
                6,
            );
            for x in [-3.2, 0., 3.2] {
                m.run(
                    "steel",
                    &[[-7.4, 18.], [-7., 18.], [-9.2, 33.8], [-9.6, 33.8]],
                    x - 0.7,
                    x + 0.7,
                );
            }
        }
        "patio" => {
            legs(m, "chairs", 22., 21., 15., 1.6);
            for x in [-10.4, 10.4] {
                m.block("chairs", [x - 0.8, x + 0.8], [-10., 10.5], [23., 24.]);
                m.block("chairs", [x - 0.7, x + 0.7], [8.5, 10.], [15., 23.]);
            }
            m.block("chairs", [-11., 11.], [-10.5, 10.5], [14.5, 15.5]);
            m.block("chairs", [-11., 11.], [-10.8, -9.6], [15.5, 34.]);
            cush(m, "cushion", at(0., 1., 15.5), at(19., 18., 3.));
        }
        "arm" => {
            legs(m, "legs", 28., 28., 7., 2.);
            cush(m, "upholstery", at(0., 0., 6.), at(30., 30., 7.));
            cush(m, "upholstery", at(0., -12.4, 12.), at(30., 6., 21.));
            for x in [-12.6, 12.6] {
                cush(m, "upholstery", at(x, 1., 10.), at(4.8, 27., 13.));
            }
            cush(m, "cushion", at(0., 2., 12.8), at(20., 23., 5.));
        }
        "office" => {
            for i in 0..5 {
                let (s, k) = (TAU * i as f64 / 5.).sin_cos();
                stick(m, "frame", at(0., 0., 4.), at(k * 11., s * 11., 2.6), 0.7);
                gem(m, "rubber", at(k * 11., s * 11., 1.4), 1.4);
            }
            cyl(m, "frame", at(0., 0., 4.), 1., 12.5);
            cush(m, "upholstery", at(0., 0., 16.), at(20., 20., 3.));
            cush(m, "upholstery", at(0., -9.6, 21.), at(18., 2.2, 21.));
            m.block("frame", [-1.2, 1.2], [-10.4, -9.6], [16., 24.]);
            for x in [-10.6, 10.6] {
                m.block("frame", [x - 0.4, x + 0.4], [-3., -1.8], [17., 25.]);
                m.block("frame", [x - 1.2, x + 1.2], [-6., 4.], [25., 26.]);
            }
        }
        _ => {
            for x in [-1., 1.] {
                taper(m, "chairs", at(x * 7.8, 7.6, 0.), 1.7, 17.);
                m.run(
                    "chairs",
                    &[
                        [-9.4, 0.],
                        [-8., 0.],
                        [-7.4, 17.],
                        [-9.2, 37.],
                        [-10.2, 37.],
                        [-8.8, 17.],
                    ],
                    x * 7.8 - 0.75,
                    x * 7.8 + 0.75,
                );
            }
            cush(m, "upholstery", at(0., 0., 16.6), at(18., 17.5, 2.));
            for z in [23., 28., 33.] {
                let y = -8.6 - (z - 17.) * 0.052;
                m.block("chairs", [-7.2, 7.2], [y - 0.4, y + 0.4], [z, z + 3.]);
            }
        }
    }
}
/// Chairs along the sides of a table of w by d. `long` counts each long side.
fn chairs(m: &mut Mesh, kind: &str, w: f64, d: f64, long: usize, ends: bool) {
    for i in 0..long {
        let x = w * ((i as f64 + 0.5) / long as f64 - 0.5);
        m.place(at(x, -d * 0.5 - 3., 0.), 0., |m| chair(m, kind));
        m.place(at(x, d * 0.5 + 3., 0.), PI, |m| chair(m, kind));
    }
    if ends {
        m.place(at(-w * 0.5 - 4., 0., 0.), -FRAC_PI_2, |m| chair(m, kind));
        m.place(at(w * 0.5 + 4., 0., 0.), FRAC_PI_2, |m| chair(m, kind));
    }
}
/// 0 four legs and apron, 1 round on a pedestal, 2 trestle, 3 thin top.
fn table(m: &mut Mesh, w: f64, d: f64, h: f64, kind: usize) {
    match kind {
        1 => {
            m.prism("tabletop", &circle(0., 0., w * 0.5, 20), h - 1.5, h);
            let q = [
                (0.42, 0.),
                (0.42, 0.04),
                (0.12, 0.12),
                (0.08, 0.5),
                (0.12, 0.85),
                (0.3, 1.),
            ];
            m.lathe(
                "legs",
                [0., 0.],
                &q.map(|(r, z)| [r * w * 0.5, z * (h - 1.5)]),
                14,
            );
        }
        2 => {
            cush(m, "tabletop", at(0., 0., h - 2.), at(w, d, 2.));
            for x in [-w * 0.32, w * 0.32] {
                cb(m, "legs", at(x, 0., 0.), at(4., d * 0.7, 3.));
                cb(m, "legs", at(x, 0., 3.), at(3., d * 0.28, h - 7.));
                cb(m, "legs", at(x, 0., h - 4.), at(4., d * 0.7, 2.));
            }
            cb(m, "legs", at(0., 0., h * 0.35), at(w * 0.62, 2., 4.));
        }
        _ => {
            let t = if kind == 3 { 1. } else { 1.6 };
            cush(m, "tabletop", at(0., 0., h - t), at(w, d, t));
            legs(
                m,
                "legs",
                w - 2.,
                d - 2.,
                h - t,
                if h > 24. { 3. } else { 2. },
            );
            if kind == 0 {
                let (a, b) = (w * 0.5 - 2.4, d * 0.5 - 2.4);
                walls4(m, "legs", [-a, a], [-b, b], [h - t - 3.5, h - t], 0.9);
            }
        }
    }
}
/// A chest of drawers or doors on short legs, its back at y = 0.
fn chest(m: &mut Mesh, w: f64, d: f64, h: f64, foot: f64, cols: usize, rows: usize) {
    let a = w * 0.5;
    m.block("carcass", [-a, a], [0., d], [foot, h - 1.]);
    m.block("tabletop", [-a - 0.6, a + 0.6], [0., d + 1.2], [h - 1., h]);
    m.place(at(0., d * 0.5, 0.), 0., |m| {
        legs(m, "legs", w - 1., d - 1., foot, 2.)
    });
    let (l, k) = (w / cols as f64, (h - 1. - foot) / rows as f64);
    for i in 0..cols {
        for j in 0..rows {
            let x = -a + l * i as f64;
            let z = foot + k * j as f64;
            front(
                m,
                [x, x + l],
                [z, z + k],
                d,
                false,
                if k > 14. { 2 + (i + 1) % 2 } else { 1 },
            );
        }
    }
}
fn lamp(m: &mut Mesh, p: P3, h: f64) {
    m.place(p, 0., |m| {
        let q = [
            (0.16, 0.),
            (0.16, 0.03),
            (0.05, 0.08),
            (0.13, 0.3),
            (0.03, 0.55),
            (0.03, 0.72),
        ];
        m.lathe("lampBase", [0., 0.], &q.map(|(r, z)| [r * h, z * h]), 10);
        let r = |k: f64, z: f64| lift(&circle(0., 0., k * h, 12), z * h);
        m.loft(
            "shade",
            &[r(0.3, 0.6), r(0.2, 1.), r(0.19, 1.), r(0.29, 0.6)],
            true,
        );
        gem(m, "bulb", at(0., 0., h * 0.76), h * 0.05);
    });
}
fn sofa(m: &mut Mesh, w: f64, d: f64, seats: usize, low: bool) {
    let (a, b) = (w * 0.5, d * 0.5);
    let (arm, back) = if low { (5., 27.) } else { (7., 34.) };
    legs(m, "legs", w - 4., d - 4., 5., 2.);
    cush(m, "upholstery", at(0., 0., 4.), at(w, d, 8.));
    cush(m, "upholstery", at(0., -b + 4., 10.), at(w, 8., back - 10.));
    for s in [-1., 1.] {
        cush(
            m,
            "upholstery",
            at(s * (a - arm * 0.5), 1., 10.),
            at(arm, d - 2., if low { 11. } else { 14. }),
        );
    }
    let l = (w - arm * 2.) / seats as f64;
    for i in 0..seats {
        let x = -a + arm + l * (i as f64 + 0.5);
        cush(m, "cushion", at(x, 3.5, 11.8), at(l - 0.3, d - 9., 5.5));
        cush(
            m,
            "cushion",
            at(x, -b + 10.5, 17.),
            at(l - 0.6, 5., back - 17.),
        );
    }
    for s in [-1., 1.] {
        cush(
            m,
            "pillow",
            at(s * (a - arm - 8.), -b + 15., 17.3),
            at(14., 4.5, 13.),
        );
    }
}
fn bed(m: &mut Mesh, w: f64, l: f64, head: f64, style: usize) {
    let (a, b) = (w * 0.5, l * 0.5);
    m.block("bedframe", [-a - 2., a + 2.], [-b, b + 1.], [6., 13.]);
    m.place(at(0., 0., 0.), 0., |m| {
        legs(m, "bedframe", w, l - 4., 6.2, 3.)
    });
    cush(m, "bedding", at(0., 0.5, 12.8), at(w, l - 1., 10.5));
    cush(
        m,
        "blanket",
        at(0., b * 0.32, 14.),
        at(w + 1.6, l * 0.66, 10.),
    );
    let half = if w > 45. {
        vec![-a * 0.5, a * 0.5]
    } else {
        vec![0.]
    };
    for x in half {
        cush(
            m,
            "bedding",
            at(x, -b + 11., 23.),
            at((w * 0.44).min(28.), 17., 5.5),
        );
        cush(m, "pillow", at(x, -b + 21., 23.), at(16., 6., 12.));
    }
    match style {
        1 => {
            cush(
                m,
                "upholstery",
                at(0., -b - 2., 6.),
                at(w + 6., 4., head - 6.),
            );
            for i in 1..4 {
                let x = lerp(-a, a, i as f64 / 4.);
                m.block(
                    "bedframe",
                    [x - 0.15, x + 0.15],
                    [-b - 0.2, -b + 0.12],
                    [24., head - 3.],
                );
            }
        }
        2 => {
            for x in [-a - 1., a + 1.] {
                m.place(at(x, -b - 1.5, 0.), 0., |m| turned(m, "bedframe", 2., head));
                m.place(at(x, b + 2., 0.), 0., |m| {
                    turned(m, "bedframe", 2., head * 0.6)
                });
            }
            m.block("bedframe", [-a, a], [-b - 2.4, -b - 0.8], [20., head - 6.]);
            m.block("bedframe", [-a, a], [b + 1.2, b + 2.8], [10., head * 0.5]);
        }
        _ => cb(m, "bedframe", at(0., -b - 1., 0.), at(w + 6., 2., head)),
    }
}
/// Books from x to x, with a repeating set of heights.
fn books(m: &mut Mesh, x: P2, y: P2, z: f64) {
    let mut a = x[0];
    for (i, (t, h)) in [(1.6, 9.), (1.1, 8.), (2., 9.8), (1.3, 7.4), (1.7, 8.8)]
        .iter()
        .cycle()
        .enumerate()
    {
        if a + t > x[1] {
            break;
        }
        m.block(
            if i % 2 == 0 { "books" } else { "booksAlt" },
            [a + 0.03, a + t - 0.03],
            y,
            [z, z + h],
        );
        a += t;
    }
}
/// Open shelving from x to x with its back at y = 0. Books on some shelves.
fn bookcase(m: &mut Mesh, x: P2, d: f64, z: P2, n: usize, filled: bool) {
    for s in [[x[0], x[0] + 1.], [x[1] - 1., x[1]]] {
        m.block("carcass", s, [0., d], z);
    }
    let inside = [x[0] + 1., x[1] - 1.];
    m.block("carcass", inside, [0., 0.5], z);
    for i in 0..=n {
        let h = lerp(z[0], z[1] - 1., i as f64 / n as f64);
        m.block("carcass", inside, [0.5, d], [h, h + 1.]);
        if filled && i < n {
            let l = (inside[1] - inside[0]) * if i % 2 == 0 { 0.62 } else { 0.4 };
            let from = if i % 2 == 0 {
                inside[0] + 0.5
            } else {
                inside[1] - l - 0.5
            };
            books(m, [from, from + l], [1., (d - 1.).min(8.)], h + 1.);
            let c = if i % 2 == 0 {
                inside[1] - 4.
            } else {
                inside[0] + 4.
            };
            cone(m, "dishes", at(c, d * 0.5, h + 1.), 1.4, 2.4, 5.);
        }
    }
}
fn framed(m: &mut Mesh, s: &'static str, x: P2, z: P2, y: f64) {
    let q = |k: f64| rect(x[0] + k, x[1] - k, z[0] + k, z[1] - k);
    m.border("frame", &q(0.), &q(1.2), y, y + 1.);
    m.block(
        s,
        [x[0] + 1., x[1] - 1.],
        [y, y + 0.4],
        [z[0] + 1., z[1] - 1.],
    );
}
fn vase(m: &mut Mesh, p: P3, h: f64) {
    let q = [
        (0.2, 0.),
        (0.34, 0.35),
        (0.16, 0.8),
        (0.24, 1.),
        (0.16, 1.),
        (0.1, 0.8),
    ];
    m.lathe(
        "dishes",
        [p[0], p[1]],
        &q.map(|(r, z)| [r * h, p[2] + z * h]),
        10,
    );
}
fn setting(m: &mut Mesh, w: f64, d: f64, z: f64, n: usize) {
    for i in 0..n {
        let x = w * ((i as f64 + 0.5) / n as f64 - 0.5);
        for s in [-1., 1.] {
            cone(m, "dishes", at(x, s * (d * 0.5 - 8.), z), 3., 5., 0.8);
            cone(
                m,
                "crystal",
                at(x + 6.5, s * (d * 0.5 - 13.), z),
                0.8,
                1.3,
                5.,
            );
        }
    }
}
fn monitor(m: &mut Mesh, p: P3, turn: f64) {
    m.place(p, turn, |m| {
        cb(m, "frame", at(0., 0., 0.), at(9., 7., 0.6));
        cb(m, "frame", at(0., -1., 0.5), at(1.6, 1., 8.));
        cb(m, "frame", at(0., 0., 6.), at(24., 1.2, 14.));
        cb(m, "screen", at(0., 0.65, 6.6), at(22.8, 0.2, 12.8));
        cb(m, "frame", at(0., 9., 0.), at(17., 5., 0.8));
    });
}

// Baths

fn corner_tub(m: &mut Mesh, s: f64) {
    let q = [[0., 0.], [s, 0.], [s, s * 0.42], [s * 0.42, s], [0., s]];
    let r = |k: f64, z: f64| lift(&inset(&q, k), z);
    m.loft(
        "tub",
        &[
            r(0.01, 0.),
            r(0.01, 19.5),
            r(0.5, 20.),
            r(5., 20.),
            r(6., 19.),
            r(9., 10.),
            r(12., 5.),
        ],
        false,
    );
    m.mark(&inset(&q, 5.), true, false);
    cyl(m, "metal", at(s * 0.4, s * 0.4, 4.8), 1.5, 0.4);
    deck_filler(m, 2.5, 2.5, 20., -FRAC_PI_4);
}
/// Mirror and a light on each side, standing against the wall.
fn over_vanity(m: &mut Mesh, x: f64, w: f64, z: P2) {
    framed(m, "mirror", [x - w * 0.5, x + w * 0.5], z, 0.);
    for s in [-1., 1.] {
        let p = x + s * (w * 0.5 + 4.);
        cb(m, "metal", at(p, 0.5, z[1] - 20.), at(3., 1., 8.));
        cyl(m, "light", at(p, 3., z[1] - 20.), 1.6, 10.);
    }
}
/// A standing vanity with a bowl centered over each sink bay.
fn vanity(m: &mut Mesh, w: f64, bays: &str, shaker: bool) {
    let a = w * 0.5;
    base(m, [-a + 0.5, a - 0.5], 20.5, bays, shaker);
    let n = bays.len() as f64;
    let holes: Vec<P2> = bays
        .bytes()
        .enumerate()
        .filter(|(_, k)| *k == b's')
        .map(|(i, _)| {
            let c = (w - 1.) * ((i as f64 + 0.5) / n - 0.5);
            [c - 8., c + 8.]
        })
        .collect();
    counter(m, [-a, a], [0., 22.], 34.5, &holes, [6., 17.5]);
    for h in holes {
        bowl(m, h, [6., 17.5], 36., 6.5, 9.);
    }
    m.block("counter", [-a, a], [0., 0.8], [36., 39.5]);
}

fn bath(c: &mut Catalog<'_>, row: Row) -> bool {
    let fixture = |note: &str| made(row, "Plumbing/Bath", "fixtures", note).water(48., 14., 2.);
    let sinks = |note: &str| {
        made(row, "Plumbing/Bath/Sinks and Vanities", "fixtures", note).water(20., 4., 1.25)
    };
    match row.name {
        "Angled Corner Shower" => put(c, fixture("42 inch neo-angle corner shower with a hinged door."), |m| {
            neo_angle(m, 42., 22., 1);
        }),
        "Corner Tub And Shower Combo" => put(c, fixture("60 inch corner tub with a 36 inch glass shower beside it. Verify rough-in and swing clearance."), |m| {
            corner_tub(m, 60.);
            m.block("walls", [-1.5, 60.], [-1.5, 0.], [0., 82.]);
            m.block("walls", [-1.5, 0.], [0., 60.], [0., 82.]);
            m.place(at(78., 28.5, 0.), 0., |m| {
                draw_shower(m, Shower { w: 36., d: 60., bench: 1, fit: 1, ..PLAIN });
            });
        }),
        "Shower and Bath Combo" => put(c, fixture("48 inch shower and a straight alcove tub under one tiled wall. Verify rough-in."), |m| {
            m.place(at(-32., 0., 0.), 0., |m| {
                draw_shower(m, Shower { w: 48., niche: 14., base: Base::Tile, front: Front::Slide, ..PLAIN });
            });
            box_tub(m, "tub", [-8., 52.], [-16.5, 18.], 20., ([0., 0.], [25., 13.], 3.), 0.);
            m.block("walls", [-8., 53.5], [-18., -16.5], [0., 82.]);
            m.block("walls", [52., 53.5], [-16.5, 18.], [0., 82.]);
            m.place(at(22., -16.5, 0.), 0., |m| tub_wall_set(m, 26.));
        }),
        "Shower and Corner Bath Combo" => put(c, fixture("curbless walk-in shower with a 54 inch corner bath at the end. Verify drainage falls."), |m| {
            m.place(at(-30., 27., 0.), 0., |m| {
                draw_shower(m, Shower { w: 60., d: 54., base: Base::Flat, fit: 2, right: true, front: Front::Screen(34.), ..PLAIN });
            });
            m.place(at(54., 0., 0.), FRAC_PI_2, |m| corner_tub(m, 54.));
            m.block("walls", [0., 55.5], [-1.5, 0.], [0., 82.]);
            m.block("walls", [54., 55.5], [0., 54.], [0., 82.]);
        }),
        "Bidet Block For Editing" => put(c, made(row, "Plumbing/Bath/Toilets and Bidets", "fixtures", "floor bidet without its service connections.").water(6., 8., 1.25), |m| {
            toilet(m, "bidet");
        }),
        "Rabs Bidet Architectural Block(Places with outlet)" => {
            put(c, made(row, "Plumbing/Bath/Toilets and Bidets", "fixtures", "bidet with stops and an outlet shown on the wall. The outlet is a visual part, not a wired device.").water(6., 8., 1.25), |m| {
                toilet(m, "bidet");
                cb(m, "fixture", at(11., 0.2, 14.), at(2.8, 0.4, 4.6));
                for z in [15., 17.] {
                    cb(m, "rubber", at(11., 0.42, z - 0.1), at(1.1, 0.1, 1.));
                }
                for x in [-8., 8.] {
                    m.disc("metal", at(x, 0., 6.), at(x, 0.3, 6.), 1.1);
                    m.tube("metal", &[at(x, 0.2, 6.), at(x, 2., 6.), at(x * 0.5, 6., 8.)], 0.3, 6);
                }
            })
        }
        "010-Rabs Bath Builder" => put(c, fixture("tub, tiled walls, niche and bypass glass as one 60 by 32 inch kit. Walls belong to the block."), |m| {
            tub_shower(m, 60., 32., 1, 1);
        }),
        "001-Rabs Shower Builder Kit-221001" => put(c, fixture("60 by 42 inch tiled kit with curb, bench, niche and hinged glass. Walls belong to the block."), |m| {
            draw_shower(m, Shower { w: 60., d: 42., base: Base::Tile, niche: 24., bench: 1, fit: 3, ..PLAIN });
        }),
        "026-Rabs Corner Shower Building Kit" => put(c, fixture("48 inch corner kit with two tiled walls and two sliding glass sides."), |m| {
            draw_shower(m, Shower { w: 48., d: 48., base: Base::Tile, right: false, fit: 1, front: Front::Corner, ..PLAIN });
        }),
        "020 - Single Sink Vanity (Arch Block)" => put(c, sinks("36 inch single vanity with mirror and lights."), |m| {
            vanity(m, 36., "s", true);
            over_vanity(m, 0., 24., [44., 76.]);
        }),
        "021- Double Sink Vanity (Arch Block)" => put(c, sinks("72 inch double vanity with center drawers. One drain is recorded for both bowls."), |m| {
            vanity(m, 72., "sws", true);
            for x in [-23.7, 23.7] {
                over_vanity(m, x, 16., [44., 76.]);
            }
        }),
        "Crestview Corner Vanity Assy (Arch Block)" => put(c, sinks("L-shaped corner vanity, 60 by 48 inches, with a makeup counter on the return.").paint(&[("fronts", "cabinet-sage"), ("carcass", "cabinet-sage")]), |m| {
            m.place(at(30., 0., 0.), 0., |m| {
                vanity(m, 60., "xsw", true);
                over_vanity(m, 0., 26., [44., 78.]);
            });
            m.block("counter", [0., 20.], [22., 48.], [28.5, 30.]);
            m.block("carcass", [0., 20.], [46.5, 48.], [0., 28.5]);
            m.block("carcass", [0., 19.], [22., 46.5], [24., 28.5]);
            m.place(at(28., 34., 0.), FRAC_PI_2, |m| {
                legs(m, "chairs", 15., 15., 15., 1.6);
                cush(m, "upholstery", at(0., 0., 15.), at(17., 17., 3.));
            });
        }),
        "Paramount Vanity Assy (Arch Block)" => put(c, sinks("84 inch double vanity with a center linen tower on the counter. One drain is recorded.").paint(&[("fronts", "cabinet-navy"), ("carcass", "cabinet-navy"), ("pulls", "metal-brass"), ("metal", "metal-brass")]), |m| {
            vanity(m, 84., "sws", true);
            m.place(at(0., 0., 0.), 0., |m| uppers(m, [-9., 9.], [36., 84.], 2, true, true));
            for x in [-27.7, 27.7] {
                over_vanity(m, x, 20., [44., 78.]);
            }
        }),
        "Rabs Custom Double Vanity" => put(c, sinks("66 inch double vanity with an open towel bay between the bowls. One drain is recorded.").paint(&[("fronts", "wood-white-oak"), ("carcass", "wood-white-oak"), ("counter", "counter-marble")]), |m| {
            vanity(m, 66., "sos", false);
            for z in [5., 19.4] {
                towels(m, [-8., 8.], [4., 17.], z, 4);
            }
            framed(m, "mirror", [-31., 31.], [44., 78.], 0.);
        }),
        "The Vantage Floating Vanity (Arch Block)" => put(c, sinks("48 inch wall-hung vanity with flat drawers and a wide mirror, top at 33 inches.").paint(&[("cabinet", "cabinet-walnut")]), |m| {
            m.place(at(0., 0., 14.), 0., |m| floating_vanity(m, 48., 1, 0));
            framed(m, "mirror", [-23., 23.], [44., 76.], 0.);
            cb(m, "light", at(0., 1.5, 77.), at(36., 2.6, 2.));
        }),
        "The Windsor Floating Vanity (Arch Block)" => put(c, sinks("60 inch wall-hung double vanity with framed drawers and paired mirrors. One drain is recorded.").paint(&[("cabinet", "cabinet-gray")]), |m| {
            m.place(at(0., 0., 14.), 0., |m| floating_vanity(m, 60., 2, 1));
            for x in [-15., 15.] {
                framed(m, "mirror", [x - 10., x + 10.], [44., 76.], 0.);
            }
            for x in [-28., 0., 28.] {
                cyl(m, "light", at(x, 3., 58.), 1.7, 10.);
                cb(m, "metal", at(x, 0.8, 60.), at(3., 1.6, 5.));
            }
        }),
        "Rabs Japanese Soaking Tub" => put(c, made(row, "Plumbing/Bath/Bathtubs", "fixtures", "round staved ofuro, 48 inches across, with a seat and step.").water(28., 24., 1.5), |m| {
            m.lathe("wood", [0., 0.], &[[23.4, 0.], [24., 30.], [22., 30.], [21.6, 3.]], 28);
            for z in [5., 24.] {
                let q = circle(0., 0., 24.2, 28).iter().map(|p| at(p[0], p[1], z)).collect::<Vec<_>>();
                m.hoop("metal", &q, 0.45, 6);
            }
            m.prism("wood", &strip([0., 0.], 10., 21.5, PI, TAU, 14), 15., 16.5);
            m.block("wood", [-14., 14.], [26., 37.], [8.6, 10.]);
            for x in [-12., 12.] {
                m.block("wood", [x - 0.8, x + 0.8], [27., 36.], [0., 8.6]);
            }
            floor_filler(m, 0., -28.);
        }),
        _ => return false,
    }
    true
}

// Closets

/// Folded linen, one thickness of 1.5 per piece.
fn towels(m: &mut Mesh, x: P2, y: P2, z: f64, n: usize) {
    let c = [(x[0] + x[1]) * 0.5, (y[0] + y[1]) * 0.5];
    for i in 0..n {
        cush(
            m,
            "fabric",
            at(c[0], c[1], z + 1.5 * i as f64),
            at(x[1] - x[0], y[1] - y[0], 1.45),
        );
    }
}
fn hangers(m: &mut Mesh, x: P2, z: f64, drop: f64) {
    m.rod("metal", at(x[0], 12., z), at(x[1], 12., z), 0.65);
    let n = ((x[1] - x[0] - 4.) / 3.4).floor().max(1.) as usize;
    for i in 0..n {
        let c = x[0] + 3. + 3.4 * i as f64;
        let l = drop - if i % 3 == 0 { 5. } else { 0. };
        let q = [
            [3.5, z - l],
            [20.5, z - l],
            [20., z - 5.],
            [12.6, z - 1.4],
            [11.4, z - 1.4],
            [4., z - 5.],
        ];
        m.run(
            if i % 2 == 0 { "clothes" } else { "clothesAlt" },
            &q,
            c - 0.5,
            c + 0.5,
        );
    }
}
/// One closet bay: 0 double hang, 1 long hang, 2 shelves, 3 drawers.
fn bay(m: &mut Mesh, x: P2, h: f64, kind: usize) {
    match kind {
        0 | 1 => {
            for s in [[x[0], x[0] + 0.75], [x[1] - 0.75, x[1]]] {
                m.block("carcass", s, [0., 14.], [0., h]);
            }
            let i = [x[0] + 0.75, x[1] - 0.75];
            m.block("carcass", i, [0., 14.], [h - 0.75, h]);
            if kind == 0 {
                hangers(m, i, h - 3., 32.);
                m.block("carcass", i, [0., 14.], [h * 0.5, h * 0.5 + 0.75]);
                hangers(m, i, h * 0.5 - 2.5, 30.);
            } else {
                hangers(m, i, h - 3., 56.);
            }
        }
        2 => {
            bookcase(m, x, 14., [0., h], 6, false);
            for k in [2, 3] {
                towels(
                    m,
                    [x[0] + 3., x[1] - 3.],
                    [2., 12.],
                    lerp(0., h - 1., k as f64 / 6.) + 1.,
                    4,
                );
            }
        }
        _ => {
            m.block("carcass", x, [0., 14.], [0., 40.]);
            for i in 0..4 {
                let z = 2. + 9.4 * i as f64;
                front(m, x, [z, z + 9.3], 14., false, 1);
            }
            m.block("counter", x, [0., 15.4], [40., 41.]);
            bookcase(m, x, 14., [54., h], 2, false);
            m.block("carcass", x, [0., 0.5], [41., 54.]);
        }
    }
}
fn closet(c: &mut Catalog<'_>, row: Row) -> bool {
    let cabinet = |note: &str| made(row, "Cabinets/Shelves and Partitions", "cabinets", note);
    match row.name {
        "Closet Rod Bracket as Solid" => put(c, cabinet("single rod cup with an angled shelf arm.").wall(66.), |m| {
            m.block("metal", [-0.6, 0.6], [0., 0.2], [0., 9.]);
            m.block("metal", [-0.6, 0.6], [0.2, 12.], [8.8, 9.]);
            stick(m, "metal", at(0., 0.1, 1.), at(0., 10.6, 8.8), 0.35);
            m.run("metal", &strip([11.4, 7.3], 0.8, 1., PI, TAU, 8), -0.6, 0.6);
            m.block("metal", [-0.6, 0.6], [10.4, 10.65], [7.2, 8.9]);
            for z in [2., 5., 7.5] {
                m.disc("bolts", at(0., 0.15, z), at(0., 0.4, z), 0.24);
            }
        }),
        "Untitled" if row.folder.contains("Closet") => put(c, cabinet("the source label is untitled. Designed as a 24 inch shelf and hanging-rod section."), |m| {
            m.block("carcass", [-12., 12.], [0., 12.], [42., 42.75]);
            for x in [-11.6, 11.6] {
                m.block("carcass", [x - 0.4, x + 0.4], [0., 12.], [0., 42.]);
            }
            hangers(m, [-11.2, 11.2], 39., 32.);
            towels(m, [-9., 0.], [1., 11.], 42.75, 3);
        }),
        "Example Display Closet With Vanity" => put(c, cabinet("display wall of 120 inches with a seated vanity in the middle.").paint(&[("carcass", "cabinet-cream"), ("fronts", "cabinet-cream"), ("counter", "counter-marble")]), |m| {
            for (x, k) in [([-60., -38.], 0), ([-38., -20.], 2), ([20., 38.], 3), ([38., 60.], 1)] {
                bay(m, x, 90., k);
            }
            m.block("counter", [-20., 20.], [0., 20.], [29., 30.5]);
            for x in [[-19.5, -6.5], [6.5, 19.5]] {
                m.block("carcass", x, [0., 18.], [22., 29.]);
                front(m, x, [22., 29.], 18., false, 1);
            }
            over_vanity(m, 0., 24., [36., 74.]);
            m.block("carcass", [-20., 20.], [0., 14.], [89., 90.]);
            m.place(at(0., 24., 0.), PI, |m| {
                legs(m, "chairs", 16., 16., 15., 1.6);
                cush(m, "upholstery", at(0., 0., 15.), at(18., 17., 3.));
            });
        }),
        "Windermere Closet Assy (Arch Block) LARGE poly" => put(c, cabinet("U-shaped dressing room, 132 by 96 inches, with a center island. Kept light, unlike the high-polygon source label.").island().paint(&[("carcass", "cabinet-walnut"), ("fronts", "cabinet-walnut")]), |m| {
            for (x, k) in [([-51., -25.], 0), ([-25., 0.], 3), ([0., 25.], 2), ([25., 51.], 0)] {
                bay(m, x, 90., k);
            }
            for (o, t) in [(at(-66., 58., 0.), -FRAC_PI_2), (at(66., 58., 0.), FRAC_PI_2)] {
                m.place(o, t, |m| {
                    bay(m, [-38., 0.], 90., 1);
                    bay(m, [0., 38.], 90., 2);
                });
            }
            m.place(at(0., 48., 0.), 0., |m| {
                m.block("carcass", [-22., 22.], [0., 22.], [0., 34.]);
                for x in [-22., 0.] {
                    for z in [2., 12.6, 23.2] {
                        front(m, [x, x + 22.], [z, z + 10.5], 22., false, 1);
                    }
                }
                m.block("counter", [-23., 23.], [-1., 23.5], [34., 35.2]);
            });
        }),
        _ => return false,
    }
    true
}

// Kitchens

fn kitchen(c: &mut Catalog<'_>, row: Row) -> bool {
    let isle = |note: &str| made(row, "Kitchen/Islands", "cabinets", note).island();
    let cook = |note: &str| made(row, "Kitchen/Cooking Walls", "cabinets", note);
    let cold = |note: &str| made(row, "Appliances/Kitchen", "fixtures", note);
    match row.name {
        "Apartment Island(Arch Block)" => put(c, isle("48 inch apartment island with two stools."), |m| {
            island(m, Isl { w: 48., near: "dd", seats: 2, shaker: false, ..ISLAND });
        }),
        "Artimis Island Assy (Arch Block)" => put(c, isle("96 inch waterfall island with a sink and four seats. Add plumbing separately.").paint(&[("fronts", "wood-white-oak"), ("carcass", "wood-white-oak"), ("panel", "wood-white-oak"), ("counter", "counter-quartz-calacatta")]), |m| {
            island(m, Isl { w: 96., near: "wspd", seats: 4, sink: Some(-12.), shaker: false, fall: true, over: 15., ..ISLAND });
        }),
        "Hampton Court Island (Arch Block)" => put(c, isle("108 inch furniture-style island with turned posts, sink and four seats. Add plumbing separately.").paint(&[("fronts", "cabinet-navy"), ("carcass", "cabinet-navy"), ("panel", "cabinet-navy"), ("legs", "cabinet-navy"), ("counter", "counter-marble")]), |m| {
            island(m, Isl { w: 108., near: "dwswd", seats: 4, sink: Some(0.), over: 16., posts: true, ..ISLAND });
        }),
        "Island Block 1" => put(c, isle("plain 72 inch storage island with cabinets on both sides."), |m| {
            island(m, Isl { near: "dwd", far: "ppp", over: 1.5, ..ISLAND });
        }),
        "Rabs Cozy Small Island" => put(c, isle("42 inch butcher-block island with open end shelves and one stool.").paint(&[("counter", "counter-butcher-block"), ("fronts", "cabinet-sage"), ("carcass", "cabinet-sage"), ("panel", "cabinet-sage")]), |m| {
            island(m, Isl { w: 42., near: "ow", seats: 1, over: 10., deep: 21., ..ISLAND });
        }),
        "Rabs Willow Creek Island (Arch Block)" => put(c, isle("84 inch island with open display bays and three seats.").paint(&[("fronts", "cabinet-green"), ("carcass", "cabinet-green"), ("panel", "cabinet-green"), ("counter", "counter-soapstone")]), |m| {
            island(m, Isl { w: 84., near: "odpo", seats: 3, posts: true, ..ISLAND });
        }),
        "Skyline Island (Arch Block)" => put(c, isle("90 inch slab-front island with a cooktop and three seats. Ventilation is separate.").paint(&[("fronts", "cabinet-black"), ("carcass", "cabinet-black"), ("panel", "cabinet-black"), ("counter", "counter-concrete")]), |m| {
            island(m, Isl { w: 90., near: "wpw", seats: 3, hob: Some(0.), shaker: false, fall: true, over: 15., ..ISLAND });
        }),
        "Sterling Island (Arch Block)" => put(c, isle("96 inch island with a sink, wall-side cabinets and three seats at the overhang. Add plumbing separately.").paint(&[("fronts", "cabinet-gray"), ("carcass", "cabinet-gray"), ("panel", "cabinet-gray")]), |m| {
            island(m, Isl { w: 96., near: "wsdd", far: "ppp", seats: 3, sink: Some(-11.), over: 13., ..ISLAND });
        }),
        "Vanguard Island (Arch Block)" => put(c, isle("120 inch island with cooktop, prep sink and five seats. Services are separate.").paint(&[("fronts", "cabinet-walnut"), ("carcass", "cabinet-walnut"), ("panel", "cabinet-walnut"), ("counter", "counter-granite-black")]), |m| {
            island(m, Isl { w: 120., near: "wsdpw", seats: 5, sink: Some(-23.4), hob: Some(23.4), shaker: false, over: 16., ..ISLAND });
        }),
        "166-Hood and Range Combo" => put(c, cold("36 inch range below a steel canopy hood."), |m| {
            range(m, 0., 36.);
            hood(m, 0., 36., 0, [66., 96.]);
        }),
        "Rabs Adjustable Hood as Molding(Explode Architectural Block)" => put(c, cold("36 inch plaster hood made as one profile. Resize the object instead of exploding it.").wall(66.).paint(&[("hood", "stucco-white")]), |m| {
            hood(m, 0., 36., 2, [0., 34.]);
        }),
        "171-Rabs Fridge Pack 1-Single Unit" => put(c, cold("36 inch French-door refrigerator in a cabinet surround."), |m| {
            fridge(m, [-18., 18.], 70., 0);
            for x in [[-19.5, -18.2], [18.2, 19.5]] {
                m.block("carcass", x, [0., 25.5], [0., 90.]);
            }
            m.block("carcass", [-18.2, 18.2], [0., 24.], [72., 90.]);
            for x in [-18.2, 0.] {
                front(m, [x, x + 18.2], [72., 90.], 24., true, 0);
            }
        }),
        "172-1 Refer with panel" => put(c, cold("36 inch paneled refrigerator with one finished end panel."), |m| {
            fridge(m, [-18., 18.], 84., 2);
            m.block("panel", [18.1, 19.6], [0., 26.6], [0., 90.]);
            m.block("panel", [-18., 18.1], [0., 24.], [84.2, 90.]);
        }),
        "Sub-Zero IC-36R IC24L" => put(c, cold("a 36 inch refrigerator and 24 inch freezer column pair, 84 inches high. Generic design; use the maker's sheet for installation sizes."), |m| {
            fridge(m, [-30., 6.], 84., 3);
            fridge(m, [6., 30.], 84., 3);
        }),
        "196 - Corner Base Fillers" => put(c, made(row, "Cabinets/Base", "cabinets", "pair of 3 inch base fillers meeting at an inside corner."), |m| {
            m.block("fronts", [0., 3.], [0., 0.75], [4., 34.5]);
            m.block("fronts", [0., 0.75], [0.75, 3.], [4., 34.5]);
            m.block("toe", [-3., 3.], [-3.6, -3.], [0., 4.]);
            m.block("toe", [-3.6, -3.], [-3.6, 3.], [0., 4.]);
            m.block("carcass", [-3.6, 0.], [-3.6, 0.], [4., 4.75]);
        }),
        "MISSION CORBEL" => put(c, made(row, "Cabinets/Hardware and Brackets", "cabinets", "flat-sided mission corbel, 3 inches wide.").wall(24.).paint(&[("carcass", "wood-oak")]), |m| {
            let q = [[0., 0.], [1.6, 0.], [2., 4.], [4.4, 7.6], [8., 9.4], [8., 11.], [0., 11.]];
            m.run("carcass", &q, -1.1, 1.1);
            m.block("carcass", [-1.5, 1.5], [0., 8.8], [11., 12.]);
            m.block("carcass", [-1.5, 1.5], [0., 0.7], [0., 11.]);
        }),
        "Rabs Banquette(Arch Block)" => put(c, made(row, "Kitchen/Banquettes", "cabinets", "L-shaped upholstered bench, 84 by 60 inches, with a pedestal table."), |m| {
            m.block("carcass", [0., 84.], [0., 20.], [0., 16.]);
            m.block("carcass", [0., 20.], [20., 60.], [0., 16.]);
            m.block("cushion", [0., 84.], [4., 21.], [16., 19.]);
            m.block("cushion", [4., 21.], [21., 60.], [16., 19.]);
            m.block("upholstery", [0., 84.], [0., 4.], [16., 36.]);
            m.block("upholstery", [0., 4.], [4., 60.], [16., 36.]);
            for (i, x) in [27., 46., 65.].into_iter().enumerate() {
                cush(m, if i == 1 { "pillow" } else { "upholstery" }, at(x, 7., 19.), at(14., 5., 13.));
            }
            m.place(at(51., 42., 0.), 0., |m| table(m, 42., 42., 30., 1));
        }),
        "Wine Rack" => put(c, made(row, "Decor/Accessories", "furniture", "countertop rack for nine bottles."), |m| {
            for y in [2., 9.] {
                for z in [0., 4.6, 9.2, 13.8] {
                    m.block("wood", [-8., 8.], [y - 0.5, y + 0.5], [z, z + 0.7]);
                }
                for x in [-7.6, -2.5, 2.5, 7.6] {
                    m.block("wood", [x - 0.4, x + 0.4], [y - 0.4, y + 0.4], [0.1, 14.4]);
                }
            }
            for i in 0..3 {
                for j in 0..3 {
                    let (x, z) = (i as f64 * 5. - 5., 2.3 + j as f64 * 4.6);
                    let q = [at(x, 0., z), at(x, 7.4, z), at(x, 8.8, z), at(x, 11.8, z)];
                    m.pipe("bottle", &q, |k| [1.5, 1.5, 0.6, 0.6][k], 8, false);
                }
            }
        }),
        "Double Faucet" => put(c, made(row, "Plumbing/Kitchen", "fixtures", "two gooseneck taps on a shared deck plate.").supply(20.), |m| {
            cush(m, "metal", at(0., 0., 0.), at(16., 2.6, 0.5));
            for x in [-5.5, 5.5] {
                tap(m, at(x, 0., 0.4), 14., 8.);
            }
        }),
        "Astoria Kitchen Corner Assembly off of furred wall(Arch Block)" => put(c, cook("L-shaped corner, 96 by 84 inches, with a sink run held off a 4 inch furred wall. Check it against the actual wall build-up.").paint(&[("fronts", "cabinet-blue-gray"), ("carcass", "cabinet-blue-gray")]), |m| {
            m.block("chase", [0., 96.], [-4., 0.], [0., 96.]);
            base(m, [24., 96.], 24., "xsd", true);
            m.block("carcass", [0., 24.], [0., 24.], [0., 34.5]);
            m.place(at(0., 54., 0.), -FRAC_PI_2, |m| {
                base(m, [-30., 30.], 24., "wp", true);
                uppers(m, [-30., 30.], [54., 90.], 4, true, false);
            });
            counter(m, [0., 96.5], [0., 25.5], 34.5, &[[50., 70.]], [6., 21.]);
            bowl(m, [50., 70.], [6., 21.], 36., 9., 15.);
            m.block("counter", [0., 25.5], [25.5, 84.5], [34.5, 36.]);
            m.block("backsplash", [0., 96.], [0., 0.35], [36., 54.]);
            open_shelves(m, [14., 44.], &[56., 70.], 10.);
            open_shelves(m, [76., 95.], &[56., 70.], 10.);
        }),
        "Forest Glen Cooking Assy (Arch Block)" => put(c, cook("36 inch range between green cabinets with a tapered wood hood.").paint(&[("fronts", "cabinet-green"), ("carcass", "cabinet-green"), ("hood", "wood-oak"), ("counter", "counter-soapstone")]), |m| {
            cooking(m, Cook { range: 36., hood: 1, left: "wd", right: "dw", side: 36., over: 1, shaker: true, top: 96. });
        }),
        "Forest Glen Washing Assy (Arch Block)" => put(c, cook("matching sink run with dishwasher, 96 inches. Add plumbing and power separately.").paint(&[("fronts", "cabinet-green"), ("carcass", "cabinet-green"), ("counter", "counter-soapstone")]), |m| {
            base(m, [-48., -16.], 24., "wd", true);
            base(m, [-16., 20.], 24., "s", true);
            m.block("steel", [20.1, 43.9], [0., 25.], [4., 34.4]);
            m.block("pulls", [23., 41.], [25., 26.6], [30., 31.]);
            m.block("toe", [20., 44.], [0., 21.], [0., 4.]);
            m.block("carcass", [44., 48.], [0., 24.8], [0., 34.5]);
            counter(m, [-48.5, 48.5], [0., 25.5], 34.5, &[[-13., 17.]], [6., 21.]);
            bowl(m, [-13., 17.], [6., 21.], 36., 9., 16.);
            m.block("backsplash", [-48., 48.], [0., 0.35], [36., 54.]);
            uppers(m, [-48., -20.], [54., 96.], 2, true, false);
            uppers(m, [24., 48.], [54., 96.], 2, true, false);
            framed(m, "windows", [-18., 22.], [54., 92.], 0.);
        }),
        "Malibu Crest Cooking Assy (Arch Block)" => put(c, cook("48 inch range, swept plaster hood and open oak shelves.").paint(&[("fronts", "wood-white-oak"), ("carcass", "wood-white-oak"), ("hood", "stucco-white"), ("backsplash", "tile-zellige-white")]), |m| {
            cooking(m, Cook { range: 48., hood: 2, left: "ww", right: "ww", side: 42., over: 3, shaker: false, top: 100. });
        }),
        "Sterling Cooking Assy (Arch Block)" => put(c, cook("36 inch range, steel canopy and glass wall cabinets.").paint(&[("fronts", "cabinet-gray"), ("carcass", "cabinet-gray"), ("backsplash", "tile-marble")]), |m| {
            cooking(m, Cook { range: 36., hood: 0, left: "wp", right: "pw", side: 42., over: 2, shaker: true, top: 96. });
        }),
        "The Meridian Cooking Assy (Arch Block)" => put(c, cook("30 inch range, box hood and flat wall cabinets.").paint(&[("fronts", "cabinet-navy"), ("carcass", "cabinet-navy"), ("hood", "cabinet-navy"), ("pulls", "metal-brass"), ("steel", "metal-stainless")]), |m| {
            cooking(m, Cook { range: 30., hood: 3, left: "wd", right: "dw", side: 33., over: 1, shaker: false, top: 90. });
        }),
        "The Opus Cooking Assy (Arch Block)" => put(c, cook("60 inch range under a mantel hood with glass cabinets.").paint(&[("fronts", "cabinet-cream"), ("carcass", "cabinet-cream"), ("hood", "cabinet-cream"), ("counter", "counter-marble")]), |m| {
            cooking(m, Cook { range: 60., hood: 4, left: "wdd", right: "ddw", side: 54., over: 2, shaker: true, top: 108. });
        }),
        "The Vantage Cooking Assy (Arch Block)" => put(c, cook("36 inch range on a low modern run with a box hood and no wall cabinets.").paint(&[("fronts", "cabinet-walnut"), ("carcass", "cabinet-walnut"), ("hood", "cabinet-walnut"), ("counter", "counter-concrete")]), |m| {
            cooking(m, Cook { range: 36., hood: 3, left: "www", right: "www", side: 60., over: 0, shaker: false, top: 96. });
        }),
        "Rabs AJ Peninsula(Arch Block)" => put(c, cook("96 inch peninsula with a waterfall end, sink and three seats. Its left end meets the wall run."), |m| {
            base(m, [0., 94.], 24., "xswd", true);
            m.block("panel", [0., 94.], [-0.75, 0.], [0., 34.5]);
            counter(m, [0., 96.], [-14., 25.5], 34.5, &[[24.5, 46.]], [6., 21.]);
            bowl(m, [24.5, 46.], [6., 21.], 36., 9., 15.);
            m.block("counter", [94.5, 96.], [-14., 25.5], [0., 34.5]);
            for x in [24., 48., 72.] {
                m.place(at(x, -15., 0.), 0., |m| stool(m, 25., true));
            }
        }),
        _ => return false,
    }
    true
}

// Gardens

/// The numbered pots carry no plant name, so each key has a fixed planting.
const POTS: [(&str, &str); 28] = [
    ("18b6a0a9", "snake"),
    ("7e33647f", "fern"),
    ("8af0613d", "calathea"),
    ("9d8d5e94", "rubber"),
    ("014f52e8", "monstera"),
    ("60f78d27", "zz"),
    ("98ec6604", "palm"),
    ("a1d8cd15", "dracaena"),
    ("a7e6b4a3", "pothos"),
    ("ae8f8890", "snake"),
    ("b3512af2", "lily"),
    ("bd825e24", "grass"),
    ("bebd3d88", "cane"),
    ("bf4eb378", "fern"),
    ("ec7c6c46", "hibiscus"),
    ("fc0a082f", "yucca"),
    ("193aea87", "succulent"),
    ("39958668", "jade"),
    ("6b15d257", "cactus"),
    ("794de444", "hosta"),
    ("809d3500", "bloom"),
    ("899d14de", "boxwood"),
    ("a4f47dad", "grass"),
    ("c116ecf2", "fern"),
    ("c873c46c", "pothos"),
    ("c8a7a82b", "calathea"),
    ("e5d10777", "yucca"),
    ("ea01fb12", "lily"),
];

fn lattice(m: &mut Mesh, w: f64, h: f64, step: f64) {
    for (x, z) in [
        ([0., 2.], [0., h]),
        ([w - 2., w], [0., h]),
        ([2., w - 2.], [0., 2.]),
        ([2., w - 2.], [h - 2., h]),
    ] {
        m.block("lattice", x, [0., 1.5], z);
    }
    let (t, i) = (0.55, 1.0_f64);
    for side in [false, true] {
        for k in spread(-h, w, step) {
            let (x0, x1) = (i.max(k), (w - i).min(h + k));
            let (x0, x1) = (x0.max(k + i), x1.min(h + k - i));
            if x1 - x0 < 3. {
                continue;
            }
            let q = [
                [x0 - t, x0 - k + t],
                [x0 + t, x0 - k - t],
                [x1 + t, x1 - k - t],
                [x1 - t, x1 - k + t],
            ]
            .map(|p| if side { [w - p[0], p[1]] } else { p });
            let y = if side { 0.4 } else { 0.75 };
            m.face("lattice", &q, y, y + 0.35);
        }
    }
}
fn garden(c: &mut Catalog<'_>, row: Row) -> bool {
    let green = |note: &str| made(row, "Decor/Plants", "furniture", note);
    let yard = |note: &str| made(row, "Outdoor/Yard and Garden", "site", note).island();
    let plain = |kind: &str| format!("{kind}, {FLOWER_NOTE}.");
    match row.name {
        "Pot-003" | "Pot-004" | "Pot-005" => {
            let key = row.uuid.split('-').next().unwrap_or("");
            let kind = POTS.iter().find(|p| p.0 == key).unwrap_or_else(|| panic!("No planting for {key}")).1;
            let (form, r, h, finish, text) = match row.name {
                "Pot-003" => (0, 6.5, 11., "tile-terracotta", "tapered terracotta pot"),
                "Pot-004" => (1, 5.5, 12., "ceramic-white", "white cylinder pot"),
                _ => (2, 8., 8., "stone-limestone", "stone bowl"),
            };
            let tall = match kind {
                "succulent" | "jade" | "hosta" | "bloom" | "boxwood" => 13.,
                "cactus" | "pothos" | "calathea" => 18.,
                "dracaena" | "cane" | "palm" | "rubber" => 36.,
                _ => 24.,
            };
            let it = green(&format!("{text} with {kind}. The source gives no plant name; this planting was chosen for HomeCraft. {FLOWER_NOTE}."))
                .paint(&[("pot", finish), ("flowers", if kind == "lily" { "flower-white" } else { "flower-pink" })]);
            put(c, it, |m| potted(m, form, r, h, kind, tall));
        }
        "Potted Abelmoschus" => put(c, green(&plain("yellow hibiscus-like abelmoschus in a tapered pot")).paint(&[("flowers", "flower-yellow")]), |m| potted(m, 0, 8., 13., "hibiscus", 32.)),
        "Potted Fern" => put(c, green(&plain("arching fern in a low bowl")), |m| potted(m, 2, 9., 9., "fern", 22.)),
        "Potted Jade Plant" => put(c, green(&plain("branched jade plant in a square pot")).paint(&[("pot", "ceramic-black")]), |m| potted(m, 3, 5.5, 7., "jade", 16.)),
        "Potted Lilly" => put(c, green(&plain("lily with white blooms in a cylinder")).paint(&[("flowers", "flower-white"), ("pot", "ceramic-white")]), |m| potted(m, 1, 6.5, 11., "lily", 28.)),
        "Potted Yucca Succulent" => put(c, green(&plain("stemless yucca rosette in a square planter")).paint(&[("leaves", "foliage-blue"), ("pot", "concrete-polished")]), |m| potted(m, 3, 8., 12., "yucca", 20.)),
        "Pottated Dracaena(Arch Block)" => put(c, green(&plain("two-cane dracaena in a tall cylinder")).paint(&[("pot", "ceramic-black")]), |m| potted(m, 1, 8., 16., "dracaena", 54.)),
        "Rabs Cactus in Mustard Elevated Pot(Arch Block)" => put(c, green(&plain("ribbed cactus in a mustard pot on a wood stand")).paint(&[("pot", "paint-mustard"), ("leaves", "foliage-dark")]), |m| potted(m, 4, 8., 11., "cactus", 28.)),
        "Rabs Potted Calathea" => put(c, green(&plain("calathea with two leaf tones")).paint(&[("pot", "paint-taupe")]), |m| potted(m, 1, 7.5, 11., "calathea", 26.)),
        "Rabs Potted Fan Palm" => put(c, green(&plain("fan palm in a wide tapered pot")).paint(&[("pot", "stone-limestone")]), |m| potted(m, 0, 10., 15., "palm", 58.)),
        "Rabs Potted Golden Pathos" => put(c, green(&plain("trailing golden pothos in a bowl")).paint(&[("leavesAlt", "foliage-yellow"), ("pot", "ceramic-white")]), |m| potted(m, 2, 7., 8., "pothos", 18.)),
        "Rabs Potted Large Yucca Cane (Arch Block)" => put(c, green(&plain("three-cane yucca in a square planter")).paint(&[("pot", "concrete-polished")]), |m| potted(m, 3, 9., 17., "cane", 66.)),
        "Rabs Potted Monstera(Arch Block)" => put(c, green(&plain("monstera with lobed leaves on a stand")).paint(&[("pot", "ceramic-white")]), |m| potted(m, 4, 9., 12., "monstera", 40.)),
        "Rabs Potted ZZ Plant (Arch Block)" => put(c, green(&plain("ZZ plant with paired leaflets")).paint(&[("pot", "ceramic-black"), ("leaves", "foliage-dark")]), |m| potted(m, 1, 7., 12., "zz", 30.)),
        "Poolside Planter Fountain (Arch Block)" => put(c, made(row, "Outdoor/Water Features", "site", "raised planter with a sheet spillway into a basin. No pump or plumbing is modeled.").island(), |m| {
            bin(m, "stone", [-30., 30.], [-14., 14.], [0., 30.], 2.5);
            m.block("soil", [-27.6, 27.6], [-11.6, 11.6], [2., 27.]);
            bin(m, "stone", [-24., 24.], [14., 36.], [0., 12.], 2.5);
            m.block("water", [-21.6, 21.6], [16.4, 33.6], [2., 9.5]);
            m.block("metal", [-13., 13.], [12., 18.], [22., 23.]);
            m.block("water", [-12., 12.], [17.4, 17.9], [9., 22.4]);
            for x in [-18., 0., 18.] {
                plant(m, "grass", at(x, 0., 26.9), 24.);
            }
        }),
        "Plant Base" => put(c, green("empty planter filled with soil, ready to go under a separate plant."), |m| {
            pot(m, 0, 9., 14.);
        }),
        "Boxwood (arch Block)" => put(c, yard("clipped 30 inch boxwood. It does not use the growth planner."), |m| {
            blob(m, "leaves", at(0., 0., 15.), at(15., 15., 15.));
            blob(m, "leavesAlt", at(-6., 5., 11.), at(11., 11., 11.));
            blob(m, "leavesAlt", at(6., -5., 11.), at(11., 11., 11.));
            stick(m, "stems", at(0., 0., 0.), at(0., 0., 6.), 1.);
        }),
        "Weeds(Arch Block)" => put(c, yard("patch of three low weeds."), |m| {
            for (x, y, h) in [(0., 0., 9.), (8., 4., 6.), (-6., 7., 7.)] {
                plant(m, "weed", at(x, y, 0.), h);
            }
        }),
        "Rabs Weeds(Arch Block)" => put(c, yard("larger mixed patch of weeds and grass tufts."), |m| {
            for (k, x, y, h) in [("weed", 0., 0., 12.), ("grass", 14., 5., 14.), ("weed", -13., 8., 9.), ("grass", -7., -10., 11.), ("weed", 11., -11., 8.), ("hosta", 1., 14., 7.)] {
                plant(m, k, at(x, y, 0.), h);
            }
        }),
        "Garden Bed 1" => put(c, yard("raised cedar bed, 72 by 36 inches, planted in rows."), |m| {
            walls4(m, "timber", [-36., 36.], [-18., 18.], [0., 14.], 1.5);
            m.block("soil", [-34.6, 34.6], [-16.6, 16.6], [0., 12.]);
            for x in [-36., 36.] {
                for y in [-18., 18.] {
                    cb(m, "timber", at(x * 0.945, y * 0.89, 0.), at(3.5, 3.5, 16.));
                }
            }
            for i in 0..5 {
                let x = i as f64 * 13. - 26.;
                plant(m, "hosta", at(x, -8., 11.9), 8.);
                plant(m, if i % 2 == 0 { "bloom" } else { "grass" }, at(x, 8., 11.9), 11.);
            }
        }),
        "Rabs Bushes as Distribution Lines(Arch Block)Assy" => put(c, yard("a straight 120 inch hedge of evenly spaced shrubs. Copy it along a line; it is not a live distribution."), |m| {
            for i in 0..6 {
                let x = i as f64 * 20. - 50.;
                blob(m, if i % 2 == 0 { "leaves" } else { "leavesAlt" }, at(x, 0., 13.), at(12., 12., 13.5));
            }
            m.block("mulch", [-60., 60.], [-14., 14.], [0., 1.5]);
        }),
        "Rabs Front Yard Landscape Group 1(Arch Block)" => put(c, yard("120 by 48 inch foundation bed with a small tree at one end."), |m| {
            planting(m, &rect(-60., 60., -24., 24.), true, &[("tree", -40., -4., 96.), ("boxwood", -8., -8., 26.), ("boxwood", 20., -8., 26.), ("boxwood", 46., -8., 26.), ("bloom", -14., 14., 13.), ("bloom", 4., 14., 13.), ("bloom", 22., 14., 13.), ("hosta", 44., 14., 12.)]);
        }),
        "Rabs Front Yard Landscape Group 2(Arch Block)" => put(c, yard("curved bed with conifers, grasses and stones.").paint(&[("flowers", "flower-purple")]), |m| {
            planting(m, &strip([0., -40.], 50., 100., 0.35, PI - 0.35, 12), false, &[("conifer", -58., 6., 70.), ("conifer", 0., 38., 84.), ("grass", 34., 28., 30.), ("grass", -32., 30., 30.), ("bloom", 58., 6., 15.), ("bloom", 74., 0., 13.), ("rock", 16., 22., 9.), ("rock", -16., 20., 7.)]);
        }),
        "Rabs Front Yard Landscape Group 3(Arch Block)" => put(c, yard("L-shaped corner bed, 108 inches each way, with a stone edge.").paint(&[("flowers", "flower-white")]), |m| {
            let q = [[0., 0.], [108., 0.], [108., 40.], [40., 40.], [40., 108.], [0., 108.]];
            planting(m, &q, true, &[("tree", 22., 22., 110.), ("boxwood", 58., 16., 24.), ("boxwood", 84., 16., 24.), ("boxwood", 16., 58., 24.), ("boxwood", 16., 84., 24.), ("bloom", 60., 33., 10.), ("bloom", 92., 33., 10.), ("bloom", 33., 60., 10.), ("bloom", 33., 92., 10.)]);
        }),
        "Rabs Front Yard Landscape Group 5(Arch Block)" => put(c, yard("round island bed, 108 inches across, layered around one conifer.").paint(&[("flowers", "flower-red")]), |m| {
            let mut list = vec![("conifer", 0., 0., 102.)];
            for i in 0..6 {
                let (s, k) = (TAU * i as f64 / 6.).sin_cos();
                list.push((if i % 2 == 0 { "boxwood" } else { "grass" }, k * 29., s * 29., 22.));
                let (s, k) = (TAU * (i as f64 + 0.5) / 6.).sin_cos();
                list.push(("bloom", k * 42., s * 42., 12.));
            }
            planting(m, &circle(0., 0., 54., 24), true, &list);
        }),
        "Rabs Garden 1 (Arch Block)" => put(c, yard("flower garden with a paver walk through the middle, 120 by 84 inches."), |m| {
            for (y, k) in [([-42., -14.], -1.), ([14., 42.], 1.)] {
                let list: Vec<_> = (0..6)
                    .map(|i| (["bloom", "hosta", "grass"][i % 3], i as f64 * 19. - 47.5, k * if i % 2 == 0 { 24. } else { 32. }, 15.))
                    .collect();
                planting(m, &rect(-60., 60., y[0], y[1]), false, &list);
            }
            for i in 0..7 {
                cb(m, "paver", at(i as f64 * 17. - 51., 0., 0.), at(15., 22., 2.));
            }
        }),
        "Rabs Garden 2 (Arch Block)" => put(c, yard("four square beds around a stone birdbath, 108 inches each way.").paint(&[("flowers", "flower-blue")]), |m| {
            for (i, (x, y)) in [(-32., -32.), (32., -32.), (32., 32.), (-32., 32.)].into_iter().enumerate() {
                let main = ["boxwood", "bloom", "grass", "hosta"][i];
                planting(m, &rect(x - 21., x + 21., y - 21., y + 21.), true, &[(main, x, y, 22.), ("bloom", x - 12., y - 12., 9.), ("bloom", x + 12., y - 12., 9.), ("bloom", x + 12., y + 12., 9.), ("bloom", x - 12., y + 12., 9.)]);
            }
            m.lathe("stone", [0., 0.], &[[8., 0.], [7., 3.], [3., 6.], [3., 22.], [11., 27.], [10., 27.], [2., 25.]], 16);
            cyl(m, "water", at(0., 0., 25.4), 6.5, 0.7);
        }),
        "Rabs Lattice With Ivy(arch Block)" => put(c, yard("48 by 84 inch cedar lattice with fixed ivy leaves."), |m| {
            lattice(m, 48., 84., 9.);
            for (x, top) in [(9., 74.), (24., 58.), (38., 79.)] {
                let n = (top / 7.) as usize;
                let path: Vec<P3> = (0..=n).map(|i| at(x + if i % 2 == 0 { -2.5 } else { 2.5 }, 1.7, top * i as f64 / n as f64)).collect();
                m.tube("stems", &path, 0.25, 5);
                for (i, p) in path.iter().enumerate().skip(1) {
                    for a in [0.3, 1.5, 2.8] {
                        let part = if i % 3 == 0 { "leavesAlt" } else { "leaves" };
                        leaf(m, part, *p, a, [0., 0.], [5., -1.5], 4., 1.);
                    }
                }
            }
        }),
        "Paver(Arch Block) For distribution region" => put(c, made(row, "Outdoor/Yard and Garden", "site", "one 9 by 6 inch chamfered paver. Copy or array it to cover an area.").island(), |m| {
            cush(m, "paver", at(0., 0., 0.), at(8.9, 5.9, 2.4));
        }),
        _ => return false,
    }
    true
}

// Building parts

fn icf(m: &mut Mesh, l: f64, courses: usize, core: f64) {
    // Panels are 2.25 inches of foam on each side of the core.
    let (a, t) = (core * 0.5, 2.25);
    for i in 0..courses {
        let z = i as f64 * 12.;
        for y in [[-a - t, -a], [a, a + t]] {
            m.block("foam", [0., l], y, [z + 0.03, z + 11.97]);
        }
        let n = (l / 12.).round().max(1.) as usize;
        for k in 0..n {
            let x = l * (k as f64 + 0.5) / n as f64;
            m.block(
                "ties",
                [x - 1., x + 1.],
                [-a - 1., a + 1.],
                [z + 5.4, z + 6.6],
            );
        }
    }
}
fn nubs(m: &mut Mesh, l: f64, y: f64, z: f64) {
    let n = (l / 6.).floor() as usize;
    for i in 0..n {
        cb(
            m,
            "foam",
            at(l * (i as f64 + 0.5) / n as f64, y, z),
            at(1.6, 1.1, 0.7),
        );
    }
}
/// A metal joist or beam hanger. Its opening is w wide.
fn hanger(m: &mut Mesh, w: f64, h: f64, d: f64, hidden: bool) {
    let (a, t) = (w * 0.5, 0.09);
    m.block("hanger", [-a - t, a + t], [0., d], [0., t]);
    for s in [-1., 1.] {
        let x = [s * a, s * (a + t)];
        let x = [x[0].min(x[1]), x[0].max(x[1])];
        m.run(
            "hanger",
            &[[0., t], [d, t], [d, h * 0.62], [d * 0.45, h], [0., h]],
            x[0],
            x[1],
        );
        let f = if hidden {
            [s * a, s * (a - 1.2)]
        } else {
            [s * (a + t), s * (a + 1.4)]
        };
        let f = [f[0].min(f[1]), f[0].max(f[1])];
        m.block("hanger", f, [0., t], [t, h]);
        for k in 0..4 {
            let z = h * (0.16 + 0.22 * k as f64);
            let c = (f[0] + f[1]) * 0.5;
            m.tube("bolts", &[at(c, t * 0.5, z), at(c, t + 0.12, z)], 0.16, 8);
            if k < 3 {
                let q = s * (a + t * 0.5);
                m.tube(
                    "bolts",
                    &[at(q, d * 0.6, z), at(q + s * 0.2, d * 0.6, z)],
                    0.16,
                    8,
                );
            }
        }
    }
}
/// One clay barrel from y = 0 to l, tapering from r0 to r1.
fn barrel(m: &mut Mesh, p: P3, l: f64, r0: f64, r1: f64, pan: bool) {
    let t = 0.55;
    let ring = |r: f64, y: f64, z: f64| -> Vec<P3> {
        let (a, dz) = if pan {
            ([PI, TAU], r0.max(r1))
        } else {
            ([0., PI], 0.)
        };
        strip([0., 0.], r - t, r, a[0], a[1], 8)
            .iter()
            .map(|q| at(p[0] + q[0], p[1] + y, p[2] + z + dz + q[1]))
            .collect()
    };
    m.loft("clay", &[ring(r0, 0., 0.), ring(r1, l, 0.8)], false);
}
/// A rake tile. The flange hangs on the side given by s.
fn rake(m: &mut Mesh, y: f64, z: f64, s: f64) {
    m.place(at(0., y, z), 0., |m| {
        let mut q = strip([0., 0.], 3.45, 4., 0., PI, 8);
        for p in &mut q {
            p[0] *= -s;
        }
        let ring = |y: f64, k: f64, dz: f64| -> Vec<P3> {
            q.iter()
                .map(|p| at(p[0] * k, y, p[1] * k + dz + 6.))
                .collect()
        };
        m.loft("clay", &[ring(0., 1., 0.), ring(18., 0.9, 0.7)], false);
        let x = [s * 3.45, s * 4.];
        m.block(
            "clay",
            [x[0].min(x[1]), x[0].max(x[1])],
            [0., 17.8],
            [0., 6.2],
        );
    });
}
fn gable(m: &mut Mesh, w: f64, d: P2, z: f64, rise: f64, over: f64) {
    let (a, t) = (w * 0.5, 3.5);
    let k = rise / a;
    let e = a + over;
    let low = z - over * k;
    m.face(
        "roofing",
        &[
            [-e, low],
            [0., z + rise],
            [e, low],
            [e, low + t],
            [0., z + rise + t],
            [-e, low + t],
        ],
        d[0] - over,
        d[1] + over,
    );
    for y in [[d[0], d[0] + 3.], [d[1] - 3., d[1]]] {
        m.face("siding", &[[-a, z], [a, z], [0., z + rise]], y[0], y[1]);
    }
}
fn window(m: &mut Mesh, x: P2, z: P2, y: f64) {
    let q = |k: f64| rect(x[0] - k, x[1] + k, z[0] - k, z[1] + k);
    m.border("chase", &q(2.5), &q(0.), y, y + 1.);
    m.block("windows", x, [y, y + 0.4], z);
    let c = (x[0] + x[1]) * 0.5;
    m.block("chase", [c - 0.4, c + 0.4], [y + 0.3, y + 0.8], z);
}
fn panel_door(m: &mut Mesh, x: P2, h: f64, z: f64, y: f64) {
    m.block(
        "chase",
        [x[0] - 3., x[1] + 3.],
        [y, y + 0.8],
        [z, z + h + 3.],
    );
    m.block("door", x, [y + 0.7, y + 1.6], [z, z + h]);
    for t in [[0.08, 0.42], [0.5, 0.92]] {
        let q = |k: f64| {
            rect(
                x[0] + 4. + k,
                x[1] - 4. - k,
                z + h * t[0] + k,
                z + h * t[1] - k,
            )
        };
        m.border("door", &q(0.), &q(1.), y + 1.5, y + 2.);
    }
    gem(m, "metal", at(x[1] - 2.5, y + 2.4, z + 36.), 1.1);
}
/// A service mast through the roof, with a weatherhead on top.
fn mast(m: &mut Mesh, z: P2) {
    stick(m, "conduit", at(0., 0., z[0]), at(0., 0., z[1]), 1.2);
    m.tube(
        "conduit",
        &[
            at(0., 0., z[1] - 1.),
            at(0., 0., z[1] + 3.),
            at(0., 3., z[1] + 5.),
            at(0., 6., z[1] + 3.),
        ],
        1.9,
        8,
    );
    for x in [-0.9, 0., 0.9] {
        m.tube(
            "wire",
            &[
                at(x, 5., z[1] + 3.4),
                at(x * 1.5, 8., z[1]),
                at(x * 3., 14., z[1] + 2.),
            ],
            0.25,
            5,
        );
    }
}
fn roof_jack(m: &mut Mesh, z: f64) {
    m.run(
        "housing",
        &[[-9., z - 3.], [9., z + 3.], [9., z + 3.3], [-9., z - 2.7]],
        -8.,
        8.,
    );
    cone(m, "housing", at(0., 0., z - 0.6), 4.5, 1.7, 6.);
    cone(m, "rubber", at(0., 0., z + 5.2), 2., 1.4, 1.2);
}

fn building(c: &mut Catalog<'_>, row: Row) -> bool {
    let part = |note: &str| made(row, "Structure/Building Parts", "framing", note).island();
    let base_part = |note: &str| made(row, "Structure/Foundation", "foundation", note).island();
    let roof = |note: &str| made(row, "Roof/Components", "roof", note).island();
    match row.name {
        "Column Builder(Arch Block)" => put(c, made(row, "Structure/Columns", "beams", "96 inch boxed column with plinth, recessed panels and cap. A decorative cover, not a sized post.").island().paint(&[("trim", "trim-white")]), |m| {
            let steps = [(6., 0., 8.), (5.2, 8., 9.5), (5.2, 86., 88.), (5.8, 88., 90.), (6.6, 90., 93.), (7.2, 93., 96.)];
            for (r, z0, z1) in steps {
                m.block("trim", [-r, r], [-r, r], [z0, z1]);
            }
            m.block("trim", [-4., 4.], [-4., 4.], [9.4, 86.1]);
            for i in 0..4 {
                m.place(at(0., 0., 0.), FRAC_PI_2 * i as f64, |m| {
                    for z in [[12., 38.], [41., 83.]] {
                        let q = |k: f64| rect(-3.9 + k, 3.9 - k, z[0] + k, z[1] - k);
                        m.border("trim", &q(0.), &q(1.2), 3.9, 4.5);
                    }
                });
            }
        }),
        "124-Rabs Dynamic Fireplace Stack" => {
            let tall = row.folder.starts_with("Fireplace");
            let note = if tall {
                "fireplace, tiled breast, mantel and chase, 108 inches high. Fixed size; it does not follow the roof."
            } else {
                "compact fireplace stack, 96 inches high, with a screen niche. Fixed size; it does not follow the ceiling."
            };
            put(c, made(row, "Fireplaces/Traditional and Masonry", "fireplaces", note).paint(&[("trim", "trim-white")]), |m| {
                let (w, h) = if tall { (72., 108.) } else { (60., 96.) };
                let o = Opening { w, h: 44., d: 20., ow: 36., oh: 26., sill: 12., arch: 0 };
                m.place(at(0., 20., 0.), 0., |m| {
                    o.draw(m, "surround", 17.);
                    embers(m, at(0., -8., 12.4), 20., 9.);
                    grate(m, at(0., -8., 12.4), 20., 9., 2.);
                    logs(m, at(0., -8., 14.6), 19., 9., 1240);
                });
                m.soft("hearth", [-w * 0.5, w * 0.5], [20., 36.], [0., 12.], 0.5);
                m.block("mantel", [-w * 0.5 - 2., w * 0.5 + 2.], [0., 27.], [44., 48.]);
                if tall {
                    m.block("chase", [-30., 30.], [0., 16.], [48., h]);
                    for x in [[-33., -30.], [30., 33.]] {
                        m.block("trim", x, [0., 14.], [48., h]);
                    }
                    framed(m, "art", [-20., 20.], [58., 88.], 16.);
                } else {
                    for x in [[-30., -26.], [26., 30.]] {
                        m.block("chase", x, [0., 18.], [48., h]);
                    }
                    m.block("chase", [-26., 26.], [0., 12.], [48., h]);
                    m.block("chase", [-26., 26.], [12., 18.], [82., h]);
                    m.block("screen", [-24., 24.], [12.5, 14.], [52., 79.]);
                }
            })
        }
        "Fuller Reeded Masonry Fireplace (Arch Block)" => put(c, made(row, "Fireplaces/Traditional and Masonry", "fireplaces", "66 inch reeded surround with an arched masonry opening and logs. Not a rated firebox drawing."), |m| {
            let o = Opening { w: 48., h: 40., d: 20., ow: 34., oh: 30., sill: 0., arch: 1 };
            m.place(at(0., 20., 0.), 0., |m| {
                o.draw(m, "masonry", 17.);
                embers(m, at(0., -8., 0.4), 20., 9.);
                grate(m, at(0., -8., 0.4), 20., 9., 2.);
                logs(m, at(0., -8., 2.6), 19., 9., 66);
            });
            for s in [-1., 1.] {
                m.block("surround", [s * 28.5 - 4.5, s * 28.5 + 4.5], [0., 20.], [0., 46.]);
                for i in 0..5 {
                    let x = s * 28.5 + (i as f64 - 2.) * 1.8;
                    m.prism("surround", &circle(x, 20., 0.9, 8), 5., 44.);
                }
                m.block("surround", [s * 28.5 - 4.8, s * 28.5 + 4.8], [0., 21.6], [0., 5.]);
            }
            m.block("surround", [-24., 24.], [0., 20.], [40., 46.]);
            m.soft("mantel", [-36., 36.], [0., 26.], [46., 49.], 0.5);
            m.soft("hearth", [-36., 36.], [20., 38.], [0., 1.5], 0.3);
        }),
        "Rabs Lattice Generator" => put(c, made(row, "Outdoor/Garden Structures", "site", "framed 48 by 96 inch diagonal lattice. Fixed spacing; use copies for longer runs.").island(), |m| {
            lattice(m, 48., 96., 7.);
        }),
        "7\" QUAD LOCK ASSY BY RAB" => put(c, base_part("generic insulated form with a 7 inch core: four courses on a footing. Not an engineered detail."), |m| {
            m.block("core", [0., 48.], [-11., 11.], [-10., 0.]);
            icf(m, 48., 4, 7.);
            for y in [-4.6, 4.6] {
                nubs(m, 48., y, 47.9);
            }
            m.block("core", [0., 47.9], [-3.5, 3.5], [0., 40.]);
            for x in [8., 24., 40.] {
                stick(m, "rebar", at(x, 0., -6.), at(x, 0., 60.), 0.31);
            }
            stick(m, "rebar", at(-3., 1., 34.), at(51., 1., 34.), 0.31);
        }),
        "RABS 7 INCH QUAD LOCK ASSY" => put(c, base_part("generic insulated form corner with a 7 inch core, three courses. Not an engineered detail."), |m| {
            icf(m, 48., 3, 7.);
            m.block("core", [0., 48.], [-3.5, 3.5], [0., 30.]);
            m.place(at(-5.75, -5.75, 0.), FRAC_PI_2, |m| {
                m.place(at(11.5, 0., 0.), 0., |m| {
                    icf(m, 36., 3, 7.);
                    m.block("core", [0., 36.], [-3.5, 3.5], [0., 30.]);
                });
            });
            for i in 0..3 {
                let z = [i as f64 * 12. + 0.03, i as f64 * 12. + 11.97];
                m.block("foam", [-11.5, 0.], [-5.75, -3.5], z);
                m.block("foam", [-11.5, -9.25], [-3.5, 5.75], z);
            }
            m.block("core", [-9.2, 0.], [-3.45, 5.7], [0., 30.]);
            for (x, y) in [(-5.75, 0.), (24., 0.), (-5.75, 28.)] {
                stick(m, "rebar", at(x, y, 28.), at(x, y, 48.), 0.31);
            }
        }),
        "FOX BLOCKS BASIC SHAPES" => put(c, base_part("generic form samples: straight, 90 degree corner, 45 degree corner and tee. Sizes are for illustration, not ordering."), |m| {
            icf(m, 48., 1, 6.);
            for y in [-4.1, 4.1] {
                nubs(m, 48., y, 11.9);
            }
            let shapes: [(f64, &[P2]); 3] = [
                (62., &[[0., 0.], [36., 0.], [36., 2.25], [2.25, 2.25], [2.25, 30.], [0., 30.]]),
                (114., &[[0., 0.], [26., 0.], [44.4, 18.4], [42.8, 20.], [25.1, 2.25], [0., 2.25]]),
                (170., &[[0., 0.], [48., 0.], [48., 2.25], [0., 2.25]]),
            ];
            for (x, q) in shapes {
                let q: Vec<P2> = q.iter().map(|p| [p[0] + x, p[1] - 5.]).collect();
                m.prism("foam", &q, 0., 12.);
            }
            m.prism("foam", &[[70.25, 3.25], [98., 3.25], [98., 5.5], [72.5, 5.5], [72.5, 25.], [70.25, 25.]], 0., 12.);
            m.prism("foam", &[[114., 3.25], [136.7, 3.25], [151.1, 17.6], [149.5, 19.2], [135.8, 5.5], [114., 5.5]], 0., 12.);
            m.prism("foam", &[[170., 3.25], [190., 3.25], [190., 25.], [187.75, 25.], [187.75, 5.5], [170., 5.5]], 0., 12.);
            m.prism("foam", &[[198., 3.25], [218., 3.25], [218., 5.5], [200.25, 5.5], [200.25, 25.], [198., 25.]], 0., 12.);
            for x in [84., 122., 178., 210.] {
                m.block("ties", [x - 1., x + 1.], [-3.8, 4.4], [5.4, 6.6]);
            }
        }),
        "Rabs Beam Flange" => put(c, part("bolted steel beam end flange, 8 by 12 inches. Generic; connection must be engineered.").paint(&[("steel", "metal-black")]), |m| {
            m.block("steel", [-4., 4.], [0., 0.5], [0., 12.]);
            m.block("steel", [-0.25, 0.25], [0.5, 14.], [1., 11.]);
            for z in [[1., 1.5], [10.5, 11.]] {
                m.block("steel", [-3., 3.], [0.5, 14.], z);
            }
            for x in [-2.7, 2.7] {
                for z in [3., 6., 9.] {
                    m.tube("bolts", &[at(x, 0.4, z), at(x, 1., z)], 0.6, 6);
                }
            }
        }),
        "Rabs Beam Saddle" => put(c, part("U-shaped saddle for a 6 inch beam on a 6 inch post. Generic; connection must be engineered.").paint(&[("steel", "metal-black")]), |m| {
            m.block("steel", [-3.2, 3.2], [-5., 5.], [8., 8.3]);
            for s in [-1.0_f64, 1.] {
                let x = [s * 2.9, s * 3.2];
                let x = [x[0].min(x[1]), x[0].max(x[1])];
                m.block("steel", x, [-5., 5.], [8.3, 16.]);
                m.block("steel", x, [-2.5, 2.5], [0., 8.]);
                for (y, z) in [(-3., 13.), (3., 13.), (0., 2.5), (0., 5.5)] {
                    m.tube("bolts", &[at(s * 3.1, y, z), at(s * 3.7, y, z)], 0.55, 6);
                }
            }
        }),
        "Simpson HUC48" => put(c, part("concealed-flange hanger shape for a 4x8. Generic geometry; use the maker's data for sizes, fasteners and loads."), |m| hanger(m, 3.56, 6.8, 2.5, true)),
        "Simpson LUS28" => put(c, part("face-mount hanger shape for a 2x8. Generic geometry; use the maker's data for sizes, fasteners and loads."), |m| hanger(m, 1.56, 6.6, 1.75, false)),
        "Corner Bead (Arch Block)" => put(c, part("96 inch outside corner bead with 1.25 inch legs."), |m| {
            m.prism("hanger", &[[-0.06, -0.06], [0.1, -0.1], [1.25, 0.], [1.25, 0.05], [0.09, 0.09], [0.05, 1.25], [0., 1.25], [-0.1, 0.1]], 0., 96.);
        }),
        "Ditra" => put(c, part("12 inch sample of a square-cavity uncoupling membrane. Generic pattern, not a product drawing."), |m| {
            m.block("fleece", [0., 12.], [0., 12.], [0., 0.03]);
            m.block("membrane", [0., 12.], [0., 12.], [0.03, 0.06]);
            for i in 0..7 {
                let a = i as f64 * 1.95;
                m.block("membrane", [a, a + 0.3], [0., 12.], [0.06, 0.18]);
                for j in 0..6 {
                    let b = j as f64 * 1.95 + 0.3;
                    m.block("membrane", [b, b + 1.65], [a, a + 0.3], [0.06, 0.18]);
                }
            }
        }),
        "TROBA XL" => put(c, part("12 inch sample of a studded drainage mat under fleece. Generic pattern, not a product drawing.").paint(&[("membrane", "plastic-gray")]), |m| {
            m.block("membrane", [0., 12.], [0., 12.], [0., 0.06]);
            for i in 0..5 {
                for j in 0..5 {
                    let p = [1.2 + 2.4 * i as f64, 1.2 + 2.4 * j as f64];
                    m.loft("membrane", &[lift(&circle(p[0], p[1], 0.8, 6), 0.05), lift(&circle(p[0], p[1], 0.55, 6), 0.8)], false);
                }
            }
            m.block("fleece", [0., 12.], [0., 8.4], [0.8, 0.86]);
        }),
        "Carriage Door (Arch Block)" => put(c, made(row, "Exterior/Garage Doors", "doors", "108 by 84 inch carriage door face with glazed tops. It does not cut or bind to a wall opening."), |m| {
            m.block("door", [-54., 54.], [0., 1.75], [0., 84.]);
            for s in [-54., 0.] {
                let (a, b) = (s + 0.3, s + 53.7);
                for x in [[a, a + 5.], [b - 5., b]] {
                    m.block("chase", x, [1.7, 2.6], [0., 84.]);
                }
                for z in [[0., 7.], [52., 57.], [79., 84.]] {
                    m.block("chase", [a + 5., b - 5.], [1.7, 2.6], z);
                }
                for (p, q) in [([a + 5., 7.], [b - 5., 52.]), ([b - 5., 7.], [a + 5., 52.])] {
                    let l = (q[0] - p[0]).hypot(q[1] - p[1]);
                    let n = [-(q[1] - p[1]) / l * 1.8, (q[0] - p[0]) / l * 1.8];
                    m.face("chase", &[[p[0] - n[0], p[1] - n[1]], [q[0] - n[0], q[1] - n[1]], [q[0] + n[0], q[1] + n[1]], [p[0] + n[0], p[1] + n[1]]], 1.7, 2.3);
                }
                m.block("windows", [a + 5., b - 5.], [1.7, 2.], [57., 79.]);
                for x in [1., 2.] {
                    let c = lerp(a + 5., b - 5., x / 3.);
                    m.block("chase", [c - 0.6, c + 0.6], [1.9, 2.4], [57., 79.]);
                }
                let outer = s < -1.;
                for z in [3.5, 81.] {
                    let x = if outer { [a, a + 18.] } else { [b - 18., b] };
                    m.block("frame", x, [2.5, 2.9], [z - 1., z + 1.]);
                }
                let h = if outer { -2.6 } else { 2.6 };
                m.block("frame", [h - 0.5, h + 0.5], [2.5, 4.], [38., 48.]);
            }
        }),
        "Backsplash for Batten Distribution" => put(c, made(row, "Cabinets/Panels", "cabinets", "48 by 18 inch panel with vertical battens 4 inches apart. Copy it along a counter; spacing is fixed.").wall(36.).paint(&[("panel", "paint-sage")]), |m| {
            m.block("panel", [-24., 24.], [0., 0.5], [0., 18.]);
            for i in 0..12 {
                let x = i as f64 * 4. - 22.;
                m.block("panel", [x - 0.6, x + 0.6], [0.5, 1.], [1.5, 17.]);
            }
            for z in [[0., 1.5], [17., 18.]] {
                m.block("panel", [-24., 24.], [0.5, 1.1], z);
            }
        }),
        "Rabs Adjustable Downspout-V2" => put(c, roof("complete 108 inch downspout with offset elbows, straps and kick-out. Stretching also stretches the elbows."), |m| {
            let path = [at(0., 14., 108.), at(0., 14., 102.), at(0., 3., 92.), at(0., 3., 7.), at(0., 12., 1.6)];
            m.tube("spout", &path, 1.9, 4);
            cb(m, "spout", at(0., 14., 106.), at(4.4, 4.4, 2.));
            for z in [24., 54., 82.] {
                m.block("hanger", [-3.4, 3.4], [0., 0.2], [z, z + 1.2]);
                for x in [-2.2, 2.2] {
                    m.block("hanger", [x - 0.1, x + 0.1], [0.1, 5.], [z, z + 1.2]);
                }
                m.block("hanger", [-2.3, 2.3], [4.9, 5.1], [z, z + 1.2]);
            }
        }),
        "Rabs Downspout Components For Adjustable Downspouts" => put(c, roof("separate outlet, straight, two elbows and strap laid out side by side for reference."), |m| {
            m.tube("spout", &[at(0., 0., 0.), at(0., 0., 36.)], 1.9, 4);
            m.tube("spout", &[at(10., 0., 0.), at(10., 0., 7.), at(10., 6., 12.)], 1.9, 4);
            m.tube("spout", &[at(20., 0., 0.), at(20., 0., 7.), at(26., 0., 12.)], 1.9, 4);
            cb(m, "spout", at(34., 0., 5.), at(7., 6., 0.3));
            walls4(m, "spout", [32., 36.], [-1.5, 1.5], [0., 5.], 0.2);
            m.block("hanger", [42., 49.], [-0.1, 0.1], [0., 1.2]);
            for x in [43.4, 47.4] {
                m.block("hanger", [x, x + 0.2], [0., 4.], [0., 1.2]);
            }
            m.block("hanger", [43.4, 47.6], [3.9, 4.1], [0., 1.2]);
        }),
        "Mission Tile Block" => put(c, roof("one tapered barrel cover tile, 18 inches long."), |m| barrel(m, at(0., 0., 0.), 18., 4., 3.4, false)),
        "Mission Tile Inverted Block" => put(c, roof("one tapered pan tile, turned channel-up."), |m| barrel(m, at(0., 0., 0.), 18., 3.6, 4.1, true)),
        "Mission Tile Field Block" => put(c, roof("two courses of three pans and covers. Flat sample; tilt is not applied."), |m| {
            for j in 0..2 {
                let (y, z) = (15. * j as f64, 1.2 * j as f64);
                for i in 0..3 {
                    let x = i as f64 * 9.;
                    barrel(m, at(x, y, z), 18., 3.6, 4.1, true);
                    barrel(m, at(x + 4.5, y, z + 3.6), 18., 4., 3.4, false);
                }
            }
        }),
        "Mission Tile Layer Test" => put(c, roof("cutaway sample: deck, underlayment, one pan and one cover."), |m| {
            m.block("lumber", [-9., 9.], [0., 24.], [-0.8, -0.2]);
            m.block("rubber", [-9., 9.], [0., 20.], [-0.2, 0.]);
            for x in [-4.5, 4.5] {
                barrel(m, at(x, 0., 0.), 18., 3.6, 4.1, true);
            }
            barrel(m, at(0., 0., 3.6), 18., 4., 3.4, false);
        }),
        "3 Field Tiles" => put(c, roof("three barrel covers side by side."), |m| {
            for i in 0..3 {
                barrel(m, at(i as f64 * 8.6, 0., 0.), 18., 4., 3.4, false);
            }
        }),
        "Mission Tile Rake Left Blk" => put(c, roof("one left rake tile with its side flange."), |m| rake(m, 0., 0., -1.)),
        "Mission Tile Rake Right Blk" => put(c, roof("one right rake tile with its side flange. Two source entries have this same name and use the same design."), |m| rake(m, 0., 0., 1.)),
        "Mission Tile Rake Left Block" => put(c, roof("two lapped left rake tiles."), |m| {
            rake(m, 0., 0., -1.);
            rake(m, 15., 1.2, -1.);
        }),
        "Mission Tile Rake Right Block" => put(c, roof("two lapped right rake tiles."), |m| {
            rake(m, 0., 0., 1.);
            rake(m, 15., 1.2, 1.);
        }),
        "Mission Tile Rake Assembly" => put(c, roof("three lapped right rake tiles on a rake board with the first field course."), |m| {
            for i in 0..3 {
                let (y, z) = (15. * i as f64, 1.2 * i as f64);
                rake(m, y, z, 1.);
                barrel(m, at(-7., y, z + 2.), 18., 3.6, 4.1, true);
            }
            m.block("lumber", [1.7, 3.2], [0., 46.], [0., 5.]);
        }),
        "Mission Tile Ridge Open Block" => put(c, roof("ridge tile, open at both ends."), |m| barrel(m, at(0., 0., 0.), 18., 5., 4.4, false)),
        "Mission Tile Ridge Solid Block" => put(c, roof("ridge tile with a mortar-filled end."), |m| {
            barrel(m, at(0., 0., 0.), 18., 5., 4.4, false);
            let q: Vec<P2> = (0..=8).map(|i| {
                let (s, k) = (PI * i as f64 / 8.).sin_cos();
                [4.6 * k, 4.6 * s]
            }).collect();
            m.face("mortar", &q, -0.4, 2.5);
        }),
        "Rabs Main Feeder To House With Roof Jack" => put(c, made(row, "Electrical/Service", "electrical", "service mast with roof jack, weatherhead and meter box. Visual only; it has no circuit or load data."), |m| {
            m.block("housing", [-5.5, 5.5], [-3., 3.], [0., 16.]);
            m.lathe("glass", [0., 0.], &[[3.4, 16.], [3.4, 17.], [2.4, 18.6]], 12);
            m.disc("housing", at(0., 2.9, 9.), at(0., 3.8, 9.), 3.6);
            m.disc("windows", at(0., 3.7, 9.), at(0., 6.4, 9.), 2.9);
            mast(m, [15.8, 96.]);
            roof_jack(m, 66.);
            for z in [32., 52.] {
                m.block("hanger", [-2.6, 2.6], [-1.6, -1.2], [z, z + 1.]);
                m.block("hanger", [-1.5, 1.5], [-1.4, 1.5], [z, z + 1.]);
            }
        }),
        "Rabs Main Feeder with Roof Connection" => put(c, made(row, "Electrical/Service", "electrical", "short mast above a roof patch with a brace and drop bracket. Visual only; it has no circuit or load data.").island(), |m| {
            m.run("roofing", &[[-24., -8.], [24., 8.], [24., 9.], [-24., -7.]], -24., 24.);
            roof_jack(m, 0.8);
            mast(m, [-12., 42.]);
            stick(m, "conduit", at(0., 0., 30.), at(0., -20., -5.8), 0.6);
            cb(m, "hanger", at(0., 0., 35.), at(3.2, 3.2, 1.2));
            stick(m, "hanger", at(0., 1.4, 35.6), at(0., 6., 36.), 0.4);
            gem(m, "dishes", at(0., 7., 36.), 1.4);
        }),
        "AC + DISCONNECT + GFCI/WP 220V" => put(c, made(row, "Mechanical/HVAC", "hvac", "condenser, wall disconnect and weatherproof outlet. Visual only; size the circuits separately."), |m| {
            cb(m, "core", at(0., 24., 0.), at(36., 36., 3.));
            walls4(m, "appliance", [-15., 15.], [9., 39.], [3., 33.], 1.);
            m.block("frame", [-14., 14.], [10., 38.], [3., 31.]);
            for z in spread(6., 30., 3.) {
                walls4(m, "frame", [-15.2, 15.2], [8.8, 39.2], [z, z + 0.7], 0.5);
            }
            for r in [5., 9., 13.] {
                let q: Vec<P3> = circle(0., 24., r, 16).iter().map(|p| at(p[0], p[1], 33.2)).collect();
                m.hoop("frame", &q, 0.25, 4);
            }
            cyl(m, "frame", at(0., 24., 31.), 3., 2.6);
            m.block("housing", [20., 28.], [0., 4.], [44., 56.]);
            m.block("housing", [31., 34.], [0., 3.], [44., 49.]);
            m.tube("conduit", &[at(24., 2., 44.2), at(24., 3., 24.), at(20., 12., 14.), at(14.8, 18., 14.)], 0.6, 6);
        }),
        "W/H ELECTRIC STORAGE 240 V" => put(c, made(row, "Mechanical/Plumbing", "plumbing", "50 gallon class storage water heater, 22 by 60 inches, with pan and disconnect. Visual only; verify rating.").water(60., 11., 0.75), |m| {
            m.lathe("housing", [0., 14.], &[[13., 0.], [13., 2.5], [12.6, 2.5], [12.4, 0.4]], 16);
            m.lathe("appliance", [0., 14.], &[[10., 0.4], [11., 1.5], [11., 58.], [9., 60.]], 20);
            for z in [14., 42.] {
                cb(m, "housing", at(0., 24.9, z), at(6., 0.8, 9.));
            }
            for (x, s) in [(-4., "conduit"), (4., "metal")] {
                stick(m, s, at(x, 14., 59.), at(x, 14., 72.), 0.55);
            }
            m.tube("metal", &[at(10.8, 14., 52.), at(13., 14., 52.), at(13., 14., 8.)], 0.5, 6);
            m.block("housing", [16., 23.], [0., 3.5], [50., 60.]);
            m.tube("conduit", &[at(19.5, 2., 59.8), at(19.5, 4., 68.), at(6., 14., 66.), at(2., 14., 59.5)], 0.45, 6);
        }),
        "Handicap Road Marking-Terrain Feature" => put(c, made(row, "Outdoor/Site Markings", "site", "48 inch painted access symbol. A thin object on flat ground; it does not drape over terrain.").island(), |m| {
            m.block("pad", [-24., 24.], [-24., 24.], [0., 0.04]);
            let z = [0.03, 0.08];
            m.prism("marking", &strip([1., -6.], 9.5, 12., -2.75, 0.35, 16), z[0], z[1]);
            m.prism("marking", &circle(-4., 17., 3.2, 14), z[0], z[1]);
            m.prism("marking", &[[-5.8, 13.], [-4.5, -1.], [9., -1.], [15., -13.], [19., -11.], [11.5, 3.], [-1.2, 3.], [-1.5, 5.4], [7., 5.4], [7., 8.], [-1.8, 8.], [-2.2, 13.]], z[0], z[1]);
        }),
        "Dynamic Pergola" => put(c, made(row, "Outdoor/Garden Structures", "site", "144 by 120 inch timber pergola. Fixed layout; member sizes are not engineered.").island(), |m| {
            for x in [-60., 60.] {
                for y in [-48., 48.] {
                    cb(m, "timber", at(x, y, 0.), at(6., 6., 90.));
                    for s in [-1., 1.] {
                        if s * x < 0. {
                            m.face("timber", &[[x + s * 2., 68.], [x + s * 2., 73.], [x + s * 19., 90.], [x + s * 24., 90.]], y - 1.5, y + 1.5);
                        }
                    }
                }
            }
            for y in [-48., 48.] {
                m.block("timber", [-72., 72.], [y - 2., y + 2.], [90., 98.]);
            }
            for i in 0..9 {
                let x = i as f64 * 16.5 - 66.;
                m.run("timber", &[[-60., 100.], [-55., 97.5], [55., 97.5], [60., 100.], [60., 104.], [-60., 104.]], x - 0.8, x + 0.8);
            }
            for i in 0..8 {
                let y = i as f64 * 15. - 52.5;
                m.block("timber", [-72., 72.], [y - 0.75, y + 0.75], [104., 105.5]);
            }
        }),
        "Clubhouse Pavilion" => put(c, made(row, "Outdoor/Garden Structures", "site", "open 336 by 240 inch pavilion with stone piers, hip roof and cupola. Concept massing, not structural design.").island(), |m| {
            m.block("concrete", [-168., 168.], [-120., 120.], [0., 6.]);
            for x in [-150., -50., 50., 150.] {
                for y in [-102., 102.] {
                    cb(m, "stone", at(x, y, 6.), at(20., 20., 36.));
                    cb(m, "timber", at(x, y, 42.), at(10., 10., 78.));
                }
            }
            walls4(m, "timber", [-158., 158.], [-110., 110.], [120., 132.], 14.);
            let r = |a: f64, b: f64, z: f64| lift(&rect(-a, a, -b, b), z);
            m.loft("roofing", &[r(186., 138., 130.), r(186., 138., 134.), r(60., 14., 206.)], false);
            m.block("siding", [-20., 20.], [-20., 20.], [196., 226.]);
            for i in 0..4 {
                m.place(at(0., 0., 0.), FRAC_PI_2 * i as f64, |m| window(m, [-11., 11.], [208., 222.], 20.));
            }
            m.loft("roofing", &[r(27., 27., 225.), r(27., 27., 227.), r(1., 1., 248.)], false);
        }),
        "Rabs Bruno Accessory House" => put(c, made(row, "Outdoor/Garden Structures", "site", "modern 144 by 108 inch studio with a single-slope roof. One exterior object, not editable walls or doors.").island().paint(&[("siding", "siding-board-batten-black"), ("roofing", "roof-metal-black")]), |m| {
            m.block("concrete", [-74., 74.], [-56., 56.], [0., 4.]);
            walls4(m, "siding", [-72., 72.], [-54., 54.], [4., 92.], 5.);
            for x in [[-72., -67.], [67., 72.]] {
                m.run("siding", &[[-54., 92.], [54., 92.], [54., 118.]], x[0], x[1]);
            }
            m.block("siding", [-67., 67.], [49., 54.], [92., 116.]);
            m.run("roofing", &[[-66., 88.], [66., 120.], [66., 125.], [-66., 93.]], -80., 80.);
            window(m, [-62., -6.], [14., 84.], 54.);
            panel_door(m, [14., 50.], 80., 4., 54.);
            m.block("timber", [4., 60.], [55., 84.], [0., 3.]);
        }),
        "Rabs Contra Costa Accessory House" => put(c, made(row, "Outdoor/Garden Structures", "site", "192 by 144 inch cottage with a gable roof and front porch. One exterior object, not editable walls or doors.").island(), |m| {
            m.block("concrete", [-98., 98.], [-74., 122.], [0., 6.]);
            walls4(m, "siding", [-96., 96.], [-72., 72.], [6., 102.], 5.);
            gable(m, 192., [-72., 72.], 102., 64., 12.);
            panel_door(m, [-18., 18.], 80., 6., 72.);
            for x in [-62., 62.] {
                window(m, [x - 17., x + 17.], [38., 84.], 72.);
            }
            for x in [-90., -30., 30., 90.] {
                cb(m, "chase", at(x, 114., 6.), at(6., 6., 80.));
            }
            m.block("chase", [-94., 94.], [111., 117.], [86., 94.]);
            m.run("roofing", &[[72., 98.], [126., 88.], [126., 92.], [72., 102.]], -100., 100.);
        }),
        "Rabs Walnut Creek Accessory House" => put(c, made(row, "Outdoor/Garden Structures", "site", "168 by 120 inch barn-style building with a gambrel roof and double doors. One exterior object, not editable walls or doors.").island().paint(&[("siding", "siding-lap-red"), ("roofing", "roof-shingle-gray")]), |m| {
            m.block("concrete", [-86., 86.], [-62., 62.], [0., 5.]);
            walls4(m, "siding", [-84., 84.], [-60., 60.], [5., 90.], 5.);
            for y in [[-60., -56.], [56., 60.]] {
                m.face("siding", &[[-84., 90.], [84., 90.], [54., 138.], [0., 164.], [-54., 138.]], y[0], y[1]);
            }
            m.face("roofing", &[[-92., 80.], [-56., 139.], [0., 166.], [56., 139.], [92., 80.], [96., 82.], [58., 143.], [0., 171.], [-58., 143.], [-96., 82.]], -70., 70.);
            for x in [[-36., -0.3], [0.3, 36.]] {
                panel_door(m, x, 78., 5., 60.);
            }
            window(m, [-14., 14.], [106., 132.], 60.);
            for x in [-60., 60.] {
                window(m, [x - 11., x + 11.], [38., 76.], 60.);
            }
        }),
        _ => return false,
    }
    true
}

// Lighting

fn spot(m: &mut Mesh, x: f64, z: f64, tip: f64, square: bool) {
    stick(m, "fixture", at(x, 0., z), at(x, 0., z - 3.), 0.4);
    m.tilt(at(x, 0., z - 3.), tip, |m| {
        if square {
            cb(m, "fixture", at(0., 0., -6.), at(3.6, 3.6, 6.));
            cb(m, "light", at(0., 0., -6.15), at(2.8, 2.8, 0.2));
        } else {
            cone(m, "fixture", at(0., 0., -6.), 2.2, 1.5, 6.);
            cyl(m, "light", at(0., 0., -6.15), 1.7, 0.2);
        }
    });
}
/// Recessed can. The ceiling is at z = 0; only the trim hangs below it.
fn can(m: &mut Mesh, x: f64, y: f64, box_too: bool) {
    let q = |r: f64, z: f64| lift(&circle(x, y, r, 16), z);
    m.loft(
        "fixture",
        &[
            q(3.8, -0.25),
            q(3.8, 0.),
            q(3.05, 0.),
            q(3., 7.),
            q(2.8, 7.),
            q(2.8, -0.25),
        ],
        true,
    );
    m.prism("light", &circle(x, y, 2.85, 16), 2.5, 3.);
    if box_too {
        m.prism("housing", &circle(x, y, 3.05, 16), 6.9, 7.5);
        cb(m, "housing", at(x + 6., y, 0.6), at(4., 4., 4.));
        m.tube(
            "conduit",
            &[
                at(x + 6., y, 4.5),
                at(x + 5., y, 8.6),
                at(x + 1., y, 8.6),
                at(x + 1., y, 7.3),
            ],
            0.4,
            6,
        );
        for s in [-4.4, 4.4] {
            cb(m, "housing", at(x, y + s, 0.3), at(24., 0.4, 1.2));
        }
        cb(m, "housing", at(x + 1.5, y, 0.1), at(14., 8.6, 0.25));
    }
}
/// Oval links of wire r hanging down from z, turned alternately.
fn links(m: &mut Mesh, s: &'static str, p: P3, n: usize, size: f64, r: f64) {
    for i in 0..n {
        let z = p[2] - size * (0.5 + i as f64 * 0.78);
        m.place(
            at(p[0], p[1], z),
            if i % 2 == 0 { 0. } else { FRAC_PI_2 },
            |m| {
                let q: Vec<P3> = (0..8)
                    .map(|k| {
                        let (s, c) = (TAU * (k as f64 + 0.5) / 8.).sin_cos();
                        at(c * size * 0.3, 0., s * (size * 0.5 - r))
                    })
                    .collect();
                m.hoop(s, &q, r, 4);
            },
        );
    }
}
fn lighting(c: &mut Catalog<'_>, row: Row) -> bool {
    let lamp_item = |note: &str, lumens: f64, p: P3| {
        made(row, "Lighting/Ceiling", "electrical", note)
            .ceiling()
            .lamp(lumens, p)
    };
    let hardware = |note: &str| made(row, "Lighting/Parts", "electrical", note).ceiling();
    match row.name {
        "Rabs Viviana Chandelier(Arch Block)" => put(c, lamp_item("eight-arm chandelier with shades and crystal drops. One combined light source.", 3200., at(0., 0., 18.)).paint(&[("chain", "metal-gold")]), |m| {
            m.lathe("chain", [0., 0.], &[[0.4, 2.], [2., 5.], [1., 9.], [2.6, 14.], [0.9, 20.], [1.6, 25.], [0.5, 30.]], 12);
            links(m, "chain", at(0., 0., 44.), 7, 2.4, 0.16);
            cone(m, "chain", at(0., 0., 43.6), 3., 2.6, 1.4);
            gem(m, "crystal", at(0., 0., 1.), 1.4);
            for i in 0..8 {
                m.place(at(0., 0., 0.), TAU * i as f64 / 8., |m| {
                    m.tube("chain", &[at(1.8, 0., 14.), at(6., 0., 9.), at(11., 0., 9.5), at(13.5, 0., 14.)], 0.3, 6);
                    cone(m, "chain", at(13.5, 0., 13.6), 0.6, 1.7, 0.9);
                    stick(m, "shell", at(13.5, 0., 14.4), at(13.5, 0., 18.), 0.45);
                    cone(m, "shade", at(13.5, 0., 17.5), 2.8, 1.6, 4.);
                    gem(m, "crystal", at(13.5, 0., 12.2), 0.9);
                    gem(m, "crystal", at(7.5, 0., 6.9), 0.9);
                });
            }
        }),
        "Rabs Swag Fixture Parts in Block" => put(c, hardware("canopy, chain, ceiling hook, socket and shade laid out apart for reference. It is not a wired light."), |m| {
            m.lathe("chain", [0., 0.], &[[2.8, 10.], [2.8, 10.4], [1., 11.6], [0.3, 12.]], 14);
            links(m, "chain", at(9., 0., 12.), 7, 2., 0.14);
            m.tube("chain", &[at(16., 0., 12.), at(16., 0., 9.), at(17.2, 0., 8.), at(18.2, 0., 9.), at(18., 0., 10.)], 0.2, 6);
            cyl(m, "lampBase", at(24., 0., 8.4), 0.9, 2.6);
            gem(m, "bulb", at(24., 0., 7.), 1.5);
            let r = |k: f64, z: f64| lift(&circle(35., 0., k, 14), z);
            m.loft("shade", &[r(7., 3.), r(4., 12.), r(3.8, 12.), r(6.8, 3.)], true);
        }),
        "Rabs Ultra Low Poly Chain Link as a Block-Explode and edit" => put(c, hardware("one 2 inch link. Change its size and finish directly."), |m| links(m, "chain", at(0., 0., 2.), 1, 2., 0.16)),
        "Rabs Ultra Low Poly Chain Block" => put(c, hardware("24 inch run of alternating links."), |m| links(m, "chain", at(0., 0., 24.), 15, 2., 0.16)),
        "Rabs Ultra Low Poly Chain With Rope(Distribution Path)-Unblock and edit" => put(c, hardware("24 inch chain with a rope woven through it. Fixed run, not a distribution path."), |m| {
            links(m, "chain", at(0., 0., 24.), 15, 2., 0.16);
            let q: Vec<P3> = (0..=15)
                .map(|i| at(if i % 2 == 0 { 0.32 } else { -0.32 }, if i % 4 < 2 { 0.32 } else { -0.32 }, i as f64 * 1.6))
                .collect();
            m.tube("rope", &q, 0.2, 5);
        }),
        "Rabs Track Lighting Assembly" => put(c, lamp_item("72 inch track with four round heads. One combined light source.", 2600., at(0., 0., 2.)), |m| {
            m.block("fixture", [-36., 36.], [-0.7, 0.7], [11., 12.]);
            for (i, x) in [-27., -9., 9., 27.].into_iter().enumerate() {
                spot(m, x, 11.1, if i % 2 == 0 { 0.4 } else { -0.4 }, false);
            }
        }),
        "TRACK LIGHT ASSEMBLY" => put(c, lamp_item("48 inch track with a center canopy and three square heads. One combined light source.", 2000., at(0., 0., 2.)).paint(&[("fixture", "metal-black")]), |m| {
            m.block("fixture", [-24., 24.], [-0.6, 0.6], [11., 11.9]);
            cyl(m, "fixture", at(0., 0., 11.8), 2.6, 0.8);
            for x in [-18., 0., 18.] {
                spot(m, x, 11.1, 0.5, true);
            }
        }),
        "45 degree LED bar" => put(c, made(row, "Lighting/Ceiling", "electrical", "48 inch corner channel with the lens at 45 degrees.").ceiling().lamp(1800., at(0., 0.6, 0.6)).paint(&[("light", "light-led-cool"), ("fixture", "metal-aluminum")]), |m| {
            m.run("fixture", &[[0., 0.], [0.12, 0.], [0.12, 1.08], [1.2, 1.08], [1.2, 1.2], [0., 1.2]], -24., 24.);
            m.run("light", &[[0.13, 0.12], [1.08, 1.07], [0.13, 1.07]], -23.9, 23.9);
            for x in [-24.0_f64, 24.] {
                let s = x / 24.;
                let q = [x, x + s * 0.15];
                m.run("fixture", &[[0., 0.], [1.2, 1.2], [0., 1.2]], q[0].min(q[1]), q[0].max(q[1]));
            }
        }),
        "RIGHT 45 DEGREE 36 INCH LED" => put(c, made(row, "Lighting/Ceiling", "electrical", "36 inch flat LED bar with a 45 degree miter on the right end. The miter direction is an interpretation of the name.").ceiling().lamp(1350., at(0., 0., 0.)).paint(&[("light", "light-led-cool"), ("fixture", "metal-aluminum")]), |m| {
            m.prism("fixture", &[[-18., -1.], [16., -1.], [18., 1.], [-18., 1.]], 0.25, 1.);
            m.prism("light", &[[-17.7, -0.75], [15.8, -0.75], [17.3, 0.75], [-17.7, 0.75]], 0., 0.26);
        }),
        "recessed light housing" => put(c, lamp_item("6 inch housing with junction box and bar hangers. Mostly above the ceiling.", 900., at(0., 0., 2.)), |m| can(m, 0., 0., true)),
        "Can Light Alternate Distribution Region" => put(c, lamp_item("one recessed trim and can, ready to copy into an area. It is not a live distribution.", 900., at(0., 0., 2.)), |m| can(m, 0., 0., false)),
        "RECESSED LIGHT GROUPING" => put(c, lamp_item("four recessed lights in a 36 inch square. One combined light source.", 3600., at(0., 0., 2.)), |m| {
            for x in [-18., 18.] {
                for y in [-18., 18.] {
                    can(m, x, y, false);
                }
            }
        }),
        "Untitled" if row.folder.contains("Commercial Lights") => put(c, lamp_item("the source label is untitled. Designed as a 48 by 24 inch troffer.", 4000., at(0., 0., 0.)), |m| {
            walls4(m, "fixture", [-24., 24.], [-12., 12.], [0., 3.5], 1.);
            m.block("fixture", [-23., 23.], [-11., 11.], [3., 3.5]);
            m.block("fixture", [-23., 23.], [-0.7, 0.7], [0.2, 1.]);
            for y in [-5.8, 5.8] {
                m.run("light", &[[y - 5., 0.8], [y + 5., 0.8], [y + 3.5, 0.2], [y - 3.5, 0.2]], -23., 23.);
            }
        }),
        "Untitled" if row.folder.contains("Sconces") => put(c, made(row, "Lighting/Wall", "electrical", "the source label is untitled. Designed as an up and down sconce.").wall(66.).lamp(800., at(0., 4., 7.)), |m| {
            m.disc("fixture", at(0., 0., 7.), at(0., 0.8, 7.), 2.6);
            stick(m, "fixture", at(0., 0.7, 7.), at(0., 4., 7.), 0.5);
            for (z, l) in [([0., 6.5], 0.1), ([7.5, 14.], 13.7)] {
                let q = |r: f64, z: f64| lift(&circle(0., 4., r, 14), z);
                m.loft("fixture", &[q(2.2, z[0]), q(2.2, z[1]), q(1.9, z[1]), q(1.9, z[0])], true);
                m.prism("light", &circle(0., 4., 1.92, 14), l, l + 0.2);
            }
            cyl(m, "fixture", at(0., 4., 6.4), 1.2, 1.2);
        }),
        _ => return false,
    }
    true
}

// Furniture groups

fn washer(m: &mut Mesh, x: f64, dryer: bool) {
    m.block("appliance", [x - 13.5, x + 13.5], [2., 30.], [0.5, 38.]);
    m.block("toe", [x - 13., x + 13.], [3., 29.5], [0., 0.6]);
    let q: Vec<P3> = circle(x, 19., 8.6, 18)
        .iter()
        .map(|p| at(p[0], 30.4, p[1]))
        .collect();
    m.hoop("steel", &q, 1., 6);
    m.disc("windows", at(x, 30., 19.), at(x, 30.9, 19.), 7.9);
    m.block("screen", [x + 2., x + 11.], [30., 30.3], [33., 36.]);
    if !dryer {
        m.block("steel", [x - 11.5, x - 1.], [30., 30.4], [32.6, 36.4]);
    }
}
fn umbrella(m: &mut Mesh, h: f64, r: f64) {
    stick(m, "frame", at(0., 0., 0.), at(0., 0., h), 0.9);
    let q = |k: f64, z: f64| lift(&circle(0., 0., r * k, 8), z);
    m.loft(
        "canopy",
        &[
            q(1., h - 14.),
            q(1., h - 13.4),
            q(0.03, h),
            q(0.03, h - 0.8),
        ],
        true,
    );
}
fn desk(m: &mut Mesh, w: f64, d: f64) {
    let a = w * 0.5;
    for (x, rows) in [([-a + 1., -a + 17.], 3), ([a - 17., a - 1.], 2)] {
        m.block("carcass", x, [1., d - 1.6], [2., 28.5]);
        m.block("toe", [x[0] + 0.5, x[1] - 0.5], [2., d - 3.], [0., 2.]);
        let k = 26.5 / rows as f64;
        for i in 0..rows {
            let z = 2. + k * i as f64;
            front(m, x, [z, z + k], d - 1.6, false, 1);
        }
    }
    m.block("carcass", [-a + 17., a - 17.], [1., 1.8], [10., 28.5]);
    m.block("carcass", [-a + 17., a - 17.], [1.8, d - 1.6], [25., 28.5]);
    m.block("tabletop", [-a, a], [0., d], [28.5, 30.]);
}
fn nightstands(m: &mut Mesh, x: f64, y: f64, w: f64) {
    for s in [-1., 1.] {
        m.place(at(s * x, y, 0.), 0., |m| {
            chest(m, w, 16., 24., 5., 1, 2);
            lamp(m, at(0., 7., 24.), 22.);
        });
    }
}

fn furniture(c: &mut Catalog<'_>, row: Row) -> bool {
    let living = |note: &str| made(row, "Furniture/Living Room", "furniture", note);
    let dining = |note: &str| made(row, "Furniture/Dining", "furniture", note).island();
    let sleeping = |note: &str| made(row, "Furniture/Bedroom", "furniture", note);
    let office = |note: &str| made(row, "Furniture/Office", "furniture", note);
    let patio = |note: &str| made(row, "Outdoor/Patio", "furniture", note).island();
    match row.name {
        "Bench Assy" => put(c, made(row, "Furniture/Entry", "furniture", "60 inch entry bench with cubbies, paneled back, hooks and shelf."), |m| {
            m.block("carcass", [-30., 30.], [0., 1.], [0., 72.]);
            for x in [-29.4, -10., 10., 29.4] {
                m.block("carcass", [x - 0.6, x + 0.6], [1., 16.], [0., 16.5]);
            }
            m.block("tabletop", [-30.5, 30.5], [1., 17.5], [16.5, 18.]);
            m.block("carcass", [-28.8, 28.8], [1., 16.], [1., 1.8]);
            cush(m, "cushion", at(0., 9.5, 18.), at(58., 15., 3.));
            for x in [-20., 0., 20.] {
                m.block("carcass", [x - 0.8, x + 0.8], [1., 1.7], [21., 64.]);
                bin(m, "cushion", [x - 8., x + 8.], [2.5, 15.5], [1.9, 11.], 0.6);
            }
            m.block("carcass", [-30., 30.], [1., 2.], [54., 59.]);
            for i in 0..6 {
                let x = i as f64 * 9.6 - 24.;
                m.tube("frame", &[at(x, 1.9, 57.), at(x, 4., 55.4), at(x, 4.6, 57.6)], 0.32, 6);
            }
            m.block("tabletop", [-31., 31.], [0., 12.], [72., 73.5]);
        }),
        "Rabs Pre-Configured Laundry Assy" => put(c, made(row, "Appliances/Laundry", "fixtures", "washer, dryer, folding counter, sink base and wall cabinets, 87 inches wide. Add hookups and venting separately.").water(42., 6., 2.), |m| {
            washer(m, -29., false);
            washer(m, -1., true);
            m.block("carcass", [-44., -43.], [0., 30.], [0., 40.]);
            m.block("counter", [-44., 13.], [0., 31.], [40., 41.5]);
            base(m, [13., 43.], 24., "s", true);
            counter(m, [13., 43.5], [0., 25.5], 34.5, &[[18., 38.]], [6., 21.]);
            bowl(m, [18., 38.], [6., 21.], 36., 11., 13.);
            uppers(m, [-44., 43.], [58., 88.], 6, true, false);
            bin(m, "cushion", [-10., 8.], [6., 20.], [41.5, 51.], 0.6);
            towels(m, [-34., -22.], [6., 18.], 41.5, 4);
        }),
        "JACKIES BAR" => put(c, dining("L-shaped home bar, 96 by 60 inches, with back shelves and three stools."), |m| {
            m.block("panel", [-48., 48.], [30., 36.], [0., 40.5]);
            m.block("panel", [42., 48.], [-6., 30.], [0., 40.5]);
            m.block("tabletop", [-50., 50.], [26., 44.], [40.5, 42.]);
            m.block("tabletop", [38., 50.], [-8., 26.], [40.5, 42.]);
            for i in 0..6 {
                let x = i as f64 * 15. - 37.5;
                let q = |k: f64| rect(x - 6.6 + k, x + 6.6 - k, 6. + k, 36. - k);
                m.border("panel", &q(0.), &q(1.4), 35.9, 36.7);
            }
            stick(m, "lampBase", at(-46., 41., 7.), at(46., 41., 7.), 0.8);
            for x in [-40., 0., 40.] {
                stick(m, "lampBase", at(x, 36., 7.), at(x, 41., 7.), 0.5);
            }
            m.place(at(0., -24., 0.), 0., |m| {
                base(m, [-44., 28.], 18., "ppw", true);
                m.block("tabletop", [-45., 29.], [0., 19.5], [34.5, 36.]);
                for z in [50., 64.] {
                    m.block("shelves", [-42., 26.], [0., 8.], [z, z + 1.5]);
                    for i in 0..8 {
                        let x = i as f64 * 8. - 36.;
                        m.lathe("bottle", [x, 4.], &[[1.4, z + 1.5], [1.4, z + 8.], [0.5, z + 10.], [0.5, z + 12.]], 8);
                    }
                }
                m.block("mirror", [-42., 26.], [0., 0.4], [38., 78.]);
            });
            for x in [-30., 0., 30.] {
                m.place(at(x, 52., 0.), PI, |m| stool(m, 30., true));
            }
        }),
        "Rabbitts Tanker" => put(c, office("60 by 30 inch steel tanker desk with pedestals and a rubber top.").paint(&[("carcass", "paint-ext-gray"), ("fronts", "paint-ext-gray"), ("tabletop", "rubber-black")]), |m| {
            desk(m, 60., 30.);
            for x in [[-30.2, 30.2]] {
                m.block("steel", x, [30., 30.4], [28.4, 30.1]);
            }
            for x in [-21., 21.] {
                cb(m, "steel", at(x, 28.9, 9.), at(5., 0.9, 1.6));
            }
        }),
        "Rabs Nightstand Arrangement" => put(c, sleeping("24 inch nightstand with lamp, books, frame and vase."), |m| {
            chest(m, 24., 17., 26., 5., 1, 2);
            lamp(m, at(-6., 8., 26.), 22.);
            cb(m, "books", at(5., 11., 26.), at(8., 6., 1.4));
            cb(m, "booksAlt", at(5.4, 11., 27.4), at(7., 5.4, 1.1));
            m.place(at(3., 2., 26.), 0., |m| framed(m, "art", [-4., 4.], [0., 10.], 0.));
            vase(m, at(9.6, 5., 26.), 6.);
        }),
        "Rabs Din Rm Set Assy" => put(c, dining("78 inch trestle table with six slat-back chairs and place settings."), |m| {
            table(m, 78., 40., 30., 2);
            chairs(m, "wood", 66., 40., 2, true);
            setting(m, 66., 40., 30., 2);
            vase(m, at(0., 0., 30.), 10.);
        }),
        "The Ascot Dining Room Set(Arch Block)" => put(c, dining("96 inch formal table with eight upholstered chairs on a rug.").paint(&[("tabletop", "wood-mahogany"), ("legs", "wood-mahogany"), ("chairs", "wood-mahogany"), ("upholstery", "fabric-cream")]), |m| {
            m.block("rug", [-72., 72.], [-54., 54.], [0., 0.3]);
            table(m, 96., 44., 30., 0);
            chairs(m, "parsons", 84., 44., 3, true);
            setting(m, 84., 44., 30., 3);
            for x in [-9., 9.] {
                stick(m, "lampBase", at(x, 0., 30.), at(x, 0., 41.), 0.6);
                cone(m, "lampBase", at(x, 0., 30.), 2.4, 0.8, 1.4);
            }
            vase(m, at(0., 0., 30.), 9.);
        }),
        "Din Rm Assy 2" => put(c, dining("54 inch round pedestal table with four chairs."), |m| {
            m.prism("rug", &circle(0., 0., 52., 24), 0., 0.3);
            table(m, 54., 54., 30., 1);
            chairs(m, "parsons", 46., 46., 1, true);
            vase(m, at(0., 0., 30.), 11.);
        }),
        "Rabs Custom Victorian Console (Arch Block)" => put(c, dining("54 inch console with turned legs, marble top and arched mirror.").paint(&[("carcass", "wood-mahogany"), ("legs", "wood-mahogany"), ("fronts", "wood-mahogany"), ("counter", "counter-marble"), ("frame", "metal-gold"), ("pulls", "metal-brass")]), |m| {
            for x in [-24., 24.] {
                for y in [3., 15.] {
                    m.place(at(x, y, 0.), 0., |m| turned(m, "legs", 1.8, 28.));
                }
            }
            m.block("carcass", [-26., 26.], [1., 17.], [27.9, 34.]);
            for x in [-26., -8.67, 8.66] {
                front(m, [x, x + 17.33], [28., 34.], 17., false, 1);
            }
            m.block("carcass", [-24., 24.], [3., 15.], [6., 7.2]);
            m.soft("counter", [-27.5, 27.5], [0., 19.], [34., 35.4], 0.8);
            let arch = |k: f64| -> Vec<P2> {
                let mut q = vec![[-15. + k, 37. + k], [15. - k, 37. + k]];
                q.extend((0..=10).map(|i| {
                    let (s, c) = (PI * i as f64 / 10.).sin_cos();
                    [(15. - k) * c, 62. + (15. - k) * s]
                }));
                q
            };
            m.border("frame", &arch(0.), &arch(2.), 0., 1.4);
            m.face("mirror", &arch(1.8), 0., 0.6);
            lamp(m, at(-21., 9., 35.4), 20.);
            vase(m, at(21., 9., 35.4), 11.);
        }),
        "Rabs Vanity Dresser From Cabinet" => put(c, sleeping("54 inch kneehole dresser with mirror and upholstered stool."), |m| {
            desk(m, 54., 20.);
            framed(m, "mirror", [-15., 15.], [31., 62.], 1.);
            m.place(at(0., 27., 0.), PI, |m| {
                legs(m, "legs", 16., 14., 15., 1.6);
                cush(m, "upholstery", at(0., 0., 15.), at(18., 15., 3.));
            });
        }),
        "Coffee With Items" => put(c, living("48 inch coffee table with books, tray, cups and a small plant.").island(), |m| {
            table(m, 48., 26., 17., 0);
            m.block("tabletop", [-20., 20.], [-9., 9.], [5., 6.]);
            cb(m, "books", at(-14., 2., 17.), at(11., 8., 1.4));
            cb(m, "booksAlt", at(-13.6, 2., 18.4), at(9.6, 7., 1.2));
            bin(m, "legs", [-4., 12.], [-7., 5.], [17., 18.6], 0.5);
            for x in [0., 7.] {
                cone(m, "dishes", at(x, -1., 17.5), 1.2, 1.7, 3.2);
            }
            m.place(at(18., 4., 17.), 0., |m| potted(m, 1, 2.6, 4., "succulent", 5.));
        }),
        "Ackworth Living Room Assy (Arch Block)" => put(c, living("sofa, two armchairs, coffee and end tables on a 120 by 96 inch rug.").island(), |m| {
            m.block("rug", [-60., 60.], [-44., 52.], [0., 0.3]);
            m.place(at(0., -38., 0.), 0., |m| sofa(m, 86., 37., 3, false));
            m.place(at(-22., 46., 0.), PI, |m| chair(m, "arm"));
            m.place(at(22., 46., 0.), PI, |m| chair(m, "arm"));
            m.place(at(0., 6., 0.), 0., |m| {
                table(m, 48., 26., 17., 0);
                vase(m, at(0., 0., 17.), 8.);
            });
            for x in [-56., 56.] {
                m.place(at(x, -42., 0.), 0., |m| {
                    table(m, 20., 20., 23., 0);
                    lamp(m, at(0., 0., 23.), 24.);
                });
            }
        }),
        "Liv Rm Assy 1" => put(c, living("sectional-style layout: sofa facing a media console, with a chair and round table.").island(), |m| {
            m.block("rug", [-54., 54.], [-34., 48.], [0., 0.3]);
            m.place(at(0., -38., 0.), 0., |m| sofa(m, 84., 36., 2, true));
            m.place(at(-58., 10., 0.), -FRAC_PI_2, |m| chair(m, "arm"));
            m.place(at(4., 10., 0.), 0., |m| table(m, 34., 34., 16., 1));
            m.place(at(0., 82., 0.), PI, |m| {
                chest(m, 66., 17., 22., 4., 3, 1);
                cb(m, "frame", at(0., 7., 22.), at(20., 7., 0.8));
                cb(m, "frame", at(0., 6., 22.7), at(52., 1.6, 30.));
                cb(m, "screen", at(0., 6.9, 23.6), at(50.4, 0.3, 28.4));
            });
        }),
        "End Table" => put(c, living("22 inch end table with a drawer and lower shelf."), |m| {
            m.place(at(0., 11., 0.), 0., |m| table(m, 22., 22., 24., 0));
            front(m, [-7., 7.], [19.2, 22.2], 19.8, false, 1);
            m.block("tabletop", [-9., 9.], [2., 20.], [7., 8.]);
        }),
        "LOW SQUARE SIDE TABLE" => put(c, living("low 22 inch square table with thick block legs, 18 inches high."), |m| {
            for x in [-9.5, 9.5] {
                for y in [-9.5, 9.5] {
                    cb(m, "tabletop", at(x, y, 0.), at(2.4, 2.4, 16.));
                }
            }
            cb(m, "tabletop", at(0., 0., 16.), at(21.6, 21.6, 2.));
        }),
        "TROLLSTA Sideboard" => put(c, living("bright compact sideboard, 48 by 18 inches, with rounded ends. Generic interpretation of the named piece.").paint(&[("carcass", "paint-yellow"), ("fronts", "paint-yellow"), ("legs", "metal-black")]), |m| {
            m.soft("carcass", [-24., 24.], [0., 18.], [8., 29.], 6.);
            for x in [-15., 0.] {
                front(m, [x, x + 15.], [10., 27.], 18., false, if x < -1. { 3 } else { 2 });
            }
            for x in [-17., 17.] {
                m.tube("legs", &[at(x, 3., 8.5), at(x, 2., 0.6), at(x, 16., 0.6), at(x, 15., 8.5)], 0.6, 6);
            }
        }),
        "Nested Table 1" => put(c, living("three nesting side tables, pulled partly open.").island(), |m| {
            for (i, (w, h)) in [(24., 24.), (19., 20.5), (14., 17.)].into_iter().enumerate() {
                m.place(at(i as f64 * 7., i as f64 * 5., 0.), 0., |m| {
                    cb(m, "tabletop", at(0., 0., h - 1.), at(w, 15., 1.));
                    for x in [-1., 1.] {
                        cb(m, "legs", at(x * (w * 0.5 - 0.6), 0., 0.), at(1.2, 14., h - 1.));
                    }
                });
            }
        }),
        "Kris Sectional Sofa(Arch Block)" => put(c, living("L-shaped sectional, 108 by 84 inches."), |m| {
            m.place(at(54., 19., 0.), 0., |m| {
                cush(m, "upholstery", at(0., 0., 2.), at(108., 38., 10.));
                cush(m, "upholstery", at(0., -15., 11.), at(108., 8., 21.));
                cush(m, "upholstery", at(51., 2., 11.), at(6., 34., 13.));
                for x in [-2., 32.] {
                    cush(m, "cushion", at(x, 4., 11.8), at(33.6, 29., 5.5));
                    cush(m, "cushion", at(x, -8., 17.), at(33., 5., 15.));
                }
                cush(m, "pillow", at(40., -4., 17.3), at(15., 4.5, 14.));
            });
            cush(m, "upholstery", at(17., 61., 2.), at(34., 46., 10.));
            cush(m, "upholstery", at(4., 57., 11.), at(8., 54., 21.));
            cush(m, "cushion", at(21., 60., 11.8), at(26., 47., 5.5));
            cush(m, "cushion", at(10.5, 60., 17.), at(5., 46., 15.));
            cush(m, "cushion", at(21., 20., 11.8), at(26., 31., 5.5));
            cush(m, "pillow", at(15., 72., 17.3), at(4.5, 15., 14.));
            for (x, y) in [(4., 4.), (104., 4.), (104., 34.), (4., 80.), (30., 80.)] {
                cb(m, "legs", at(x, y, 0.), at(2.4, 2.4, 2.4));
            }
        }),
        "Rabs Modern Sofa(Architectural Block)" => put(c, living("low 90 inch three-seat sofa with slim arms."), |m| sofa(m, 90., 38., 3, true)),
        "Stella Couch Section" => put(c, living("one armless 34 inch seat section. Place copies side by side."), |m| {
            legs(m, "legs", 31., 33., 5., 2.);
            cush(m, "upholstery", at(0., 0., 4.), at(34., 37., 8.));
            cush(m, "upholstery", at(0., -14.5, 10.), at(34., 8., 22.));
            cush(m, "cushion", at(0., 4., 11.8), at(33.4, 28., 6.));
            cush(m, "cushion", at(0., -8., 17.5), at(32., 5.5, 15.));
        }),
        "Office Bookshelf Assy (Arch Block)" => put(c, office("three-bay bookcase wall, 96 by 90 inches, with base doors and books."), |m| {
            for i in 0..3 {
                let x = i as f64 * 32. - 48.;
                m.block("carcass", [x, x + 32.], [0., 16.], [3., 28.]);
                for k in [0., 16.] {
                    front(m, [x + k, x + k + 16.], [3., 28.], 16., true, if k < 1. { 3 } else { 2 });
                }
                bookcase(m, [x, x + 32.], 12., [29.2, 88.], 4, true);
            }
            m.block("toe", [-47., 47.], [0., 14.], [0., 3.]);
            m.block("carcass", [-48.5, 48.5], [0., 17.4], [28., 29.2]);
            m.block("carcass", [-49., 49.], [0., 14.], [88., 91.]);
        }),
        "Bedroom Set" => put(c, sleeping("queen bed with panel headboard, two nightstands and lamps."), |m| {
            m.place(at(0., 43., 0.), 0., |m| bed(m, 60., 80., 46., 0));
            nightstands(m, 45., 0., 22.);
        }),
        "Bedroom Set 2" => put(c, sleeping("king bed with upholstered headboard, nightstands, bench and rug.").paint(&[("blanket", "fabric-gray"), ("pillow", "fabric-teal")]), |m| {
            m.block("rug", [-66., 66.], [28., 112.], [0., 0.3]);
            m.place(at(0., 44., 0.), 0., |m| bed(m, 76., 80., 56., 1));
            nightstands(m, 54., 0., 24.);
            m.place(at(0., 97., 0.), 0., |m| {
                legs(m, "legs", 50., 15., 14., 2.);
                cush(m, "upholstery", at(0., 0., 14.), at(54., 17., 4.));
            });
        }),
        "Bedroom Set 4" => put(c, sleeping("full bed with turned posts, one nightstand, dresser and mirror. The dresser stands beside the bed.").paint(&[("bedframe", "wood-cherry"), ("blanket", "fabric-red")]), |m| {
            m.place(at(0., 42., 0.), 0., |m| bed(m, 54., 75., 60., 2));
            m.place(at(42., 0., 0.), 0., |m| {
                chest(m, 20., 16., 25., 5., 1, 2);
                lamp(m, at(0., 7., 25.), 21.);
            });
            m.place(at(-60., 0., 0.), 0., |m| {
                chest(m, 48., 19., 34., 4., 2, 3);
                framed(m, "mirror", [-16., 16.], [36., 70.], 0.);
            });
        }),
        "Entry Table" => put(c, made(row, "Furniture/Entry", "furniture", "42 inch hall table with lamp, bowl and framed mirror."), |m| {
            m.place(at(0., 7.5, 0.), 0., |m| table(m, 42., 14., 32., 0));
            m.block("tabletop", [-18., 18.], [2., 13.], [7., 8.]);
            lamp(m, at(-15., 7., 32.), 22.);
            m.lathe("dishes", [11., 7.5], &[[2., 32.], [4.6, 34.4], [4.2, 34.4], [1.6, 32.6]], 12);
            framed(m, "mirror", [-12., 14.], [42., 72.], 0.);
        }),
        "Outdoor Patio Set" => put(c, patio("60 inch table with umbrella and six chairs."), |m| {
            table(m, 60., 38., 29., 3);
            chairs(m, "patio", 54., 40., 2, true);
            umbrella(m, 94., 54.);
        }),
        "Overview Patio Furniture" => put(c, patio("outdoor sofa, two chairs, low table and planter.").paint(&[("upholstery", "wood-teak"), ("legs", "wood-teak"), ("tabletop", "wood-teak"), ("chairs", "wood-teak")]), |m| {
            m.place(at(0., -32., 0.), 0., |m| sofa(m, 74., 34., 2, true));
            for x in [-20., 20.] {
                m.place(at(x, 38., 0.), PI, |m| chair(m, "patio"));
            }
            table(m, 40., 24., 16., 0);
            m.place(at(50., -36., 0.), 0., |m| potted(m, 3, 8., 16., "grass", 28.));
        }),
        "Desk Assy 1" => put(c, office("54 inch desk with chair, monitor and lamp."), |m| {
            m.place(at(0., 0., 0.), 0., |m| table_desk(m, 54.));
            monitor(m, at(0., 7., 30.), 0.);
            lamp(m, at(-21., 7., 30.), 18.);
            m.place(at(0., 35., 0.), PI, |m| chair(m, "office"));
        }),
        "Office Built-in Assy 1" => put(c, office("108 inch built-in desk between two bookcases with wall cabinets above."), |m| {
            for s in [-54., 26.] {
                m.block("carcass", [s, s + 28.], [0., 20.], [3., 28.]);
                for k in [0., 14.] {
                    front(m, [s + k, s + k + 14.], [3., 28.], 20., true, if k < 1. { 3 } else { 2 });
                }
                m.block("toe", [s, s + 28.], [0., 17.], [0., 3.]);
                bookcase(m, [s, s + 28.], 12., [29.5, 90.], 4, true);
            }
            m.block("tabletop", [-54.5, 54.5], [0., 23.], [28., 29.5]);
            uppers(m, [-26., 26.], [62., 90.], 3, true, false);
            monitor(m, at(0., 8., 29.5), 0.);
            m.place(at(0., 36., 0.), PI, |m| chair(m, "office"));
        }),
        "Office Set 1" => put(c, office("executive desk with chair, two guest chairs and a credenza.").island(), |m| {
            m.place(at(0., -58., 0.), 0., |m| chest(m, 66., 18., 30., 3., 4, 1));
            m.place(at(0., 30., 0.), PI, |m| {
                desk(m, 68., 32.);
                monitor(m, at(8., 10., 30.), 0.);
            });
            m.place(at(0., -14., 0.), 0., |m| chair(m, "office"));
            for x in [-17., 17.] {
                m.place(at(x, 46., 0.), PI, |m| chair(m, "parsons"));
            }
        }),
        "EMECO CHAIR" => {
            let kitchen = row.folder.starts_with("Kitchen");
            let note = if kitchen {
                "counter-height version, 24 inch seat, of a generic brushed-metal slat chair."
            } else {
                "generic brushed-metal chair with an 18 inch seat and three back slats."
            };
            put(c, dining(note).paint(&[("steel", "metal-brushed")]), |m| {
                if kitchen {
                    m.place(at(0., 0., 6.), 0., |m| chair(m, "metal"));
                    for x in [-8.4, 8.4] {
                        for y in [-9.4, 8.] {
                            stick(m, "steel", at(x * 1.03, y * 1.03, 0.), at(x, y, 6.4), 0.55);
                        }
                    }
                    m.block("steel", [-8.4, 8.4], [7.6, 8.3], [7., 7.8]);
                } else {
                    chair(m, "metal");
                }
            })
        }
        "LOW CHAIR" => put(c, living("low wood lounge chair with a sling-angle seat and pads."), |m| {
            for x in [-11.5, 11.5] {
                m.run("chairs", &[[-14., 0.], [-12., 0.], [-8., 12.], [13., 15.], [13., 17.], [-9., 14.]], x - 0.7, x + 0.7);
                m.block("chairs", [x - 0.7, x + 0.7], [10.5, 12.5], [0., 15.2]);
            }
            m.run("chairs", &[[-10., 10.4], [13., 13.4], [13., 14.4], [-10., 11.4]], -10.8, 10.8);
            m.run("cushion", &[[-9.6, 11.4], [12.6, 14.3], [12.6, 17.3], [-9.6, 14.4]], -10.4, 10.4);
            m.run("cushion", &[[-9.6, 13.5], [-6.6, 14.], [-13., 32.], [-16., 31.5]], -10.4, 10.4);
            m.run("chairs", &[[-10.6, 10.5], [-9.7, 10.5], [-16., 32.], [-17., 32.]], -10.8, 10.8);
        }),
        "Chesterfield Lounge Chair" => put(c, living("tufted club chair with rolled arms, 40 inches wide.").paint(&[("upholstery", "leather-brown"), ("cushion", "leather-brown")]), |m| {
            legs(m, "legs", 34., 32., 5., 2.6);
            cush(m, "upholstery", at(0., 0., 4.), at(38., 36., 9.));
            for x in [-16., 16.] {
                m.block("upholstery", [x - 3., x + 3.], [-16., 17.], [12., 24.]);
                m.tube("upholstery", &[at(x, -17., 25.), at(x, 18., 25.)], 4., 10);
            }
            m.block("upholstery", [-14., 14.], [-17., -11.], [12., 25.]);
            m.tube("upholstery", &[at(-17., -14., 25.), at(17., -14., 25.)], 4., 10);
            cush(m, "cushion", at(0., 3., 12.8), at(25., 28., 5.5));
            for z in [19., 23.] {
                for x in [-9., -3., 3., 9.] {
                    gem(m, "legs", at(x, -10.9, z), 0.5);
                }
            }
        }),
        "KELLEY Adirondack Chair" => put(c, patio("fan-back Adirondack chair, 30 inches wide.").paint(&[("chairs", "paint-ext-white")]), |m| {
            for x in [-10.5, 10.5] {
                m.run("chairs", &[[16., 0.], [18.4, 0.], [18.4, 15.], [-16., 3.], [-18., 0.], [-13., 0.], [16., 10.5]], x - 0.6, x + 0.6);
                m.block("chairs", [x * 1.22 - 2.6, x * 1.22 + 2.6], [-11., 20.], [21., 22.]);
                m.block("chairs", [x * 1.12 - 0.6, x * 1.12 + 0.6], [14., 17.6], [0., 21.]);
            }
            for i in 0..6 {
                let y = 17. - i as f64 * 4.;
                m.run("chairs", &[[y - 3.5, 15.2 - (17.4 - y) * 0.35], [y, 16.4 - (17.4 - y) * 0.35], [y, 15.4 - (17.4 - y) * 0.35], [y - 3.5, 14.2 - (17.4 - y) * 0.35]], -11.2, 11.2);
            }
            m.block("chairs", [-13., 13.], [-13., -11.5], [18., 21.]);
            for i in -2..=2 {
                let k = i as f64;
                let top = 38. - k * k * 1.6;
                let r = |x: f64, w: f64, y: f64, z: f64| lift(&rect(x - w, x + w, y - 0.4, y + 0.4), z);
                m.loft("chairs", &[r(k * 3.7, 1.7, -5.8, 7.), r(k * 4.9, 2.2, -16.4, top)], false);
            }
        }),
        "Picnic Table with Benches" => put(c, patio("72 inch picnic table with attached benches."), |m| {
            for i in 0..5 {
                let y = (i as f64 - 2.) * 6.;
                m.block("timber", [-36., 36.], [y - 2.8, y + 2.8], [28., 29.5]);
            }
            for s in [-1., 1.] {
                for y in [24., 30.] {
                    m.block("timber", [-36., 36.], [s * y - 2.8, s * y + 2.8], [16., 17.5]);
                }
            }
            for x in [-25., 25.] {
                m.block("timber", [x - 0.75, x + 0.75], [-32., 32.], [12.5, 16.]);
                m.block("timber", [x - 0.75, x + 0.75], [-14., 14.], [24.5, 28.]);
                for s in [-1., 1.] {
                    m.run("timber", &[[s * 22., 0.], [s * 26., 0.], [s * 12., 28.], [s * 8., 28.]], x + 0.75, x + 2.25);
                }
            }
        }),
        "Rabs Uv Mapped Day Bed 2" => put(c, patio("round-back outdoor day bed with canopy frame and pillows, 78 by 60 inches."), |m| {
            m.block("wood", [-39., 39.], [-30., 30.], [6., 12.]);
            legs(m, "wood", 76., 58., 6.2, 3.);
            cush(m, "cushion", at(0., 1., 12.), at(76., 57., 7.));
            for x in [-37.5, 37.5] {
                for y in [-28.5, 28.5] {
                    cb(m, "wood", at(x, y, 12.), at(2.5, 2.5, 66.));
                }
            }
            walls4(m, "wood", [-39., 39.], [-30., 30.], [78., 81.], 2.5);
            m.block("canopy", [-36.6, 36.6], [-27.6, 27.6], [79., 79.5]);
            m.block("wood", [-36., 36.], [-29.4, -27.8], [12., 32.]);
            for x in [-24., 0., 24.] {
                cush(m, "pillow", at(x, -23., 19.), at(21., 7., 15.));
            }
        }),
        _ => return false,
    }
    true
}
/// A light open desk with one hanging drawer, 24 deep.
fn table_desk(m: &mut Mesh, w: f64) {
    m.place(at(0., 12., 0.), 0., |m| table(m, w, 24., 30., 3));
    let x = [w * 0.5 - 18., w * 0.5 - 4.];
    m.block("carcass", x, [2., 22.], [23., 29.]);
    front(m, x, [23., 29.], 22., false, 1);
}

// People, vehicles and equipment

/// A generic standing figure. Hands reach forward when `work` is set.
fn person(m: &mut Mesh, h: f64, woman: bool, work: bool) {
    let k = h / 70.;
    m.within(
        Frame {
            m: [[k, 0., 0.], [0., k, 0.], [0., 0., k]],
            o: [0.; 3],
        },
        |m| {
            for s in [-1., 1.] {
                cush(m, "shoes", at(s * 3.6, 1.6, 0.), at(3.8, 10.5, 3.2));
                let q = |r: f64, z: f64, x: f64| oring([s * x, 0.], r, r * 1.05, z, 8);
                m.loft(
                    "clothesAlt",
                    &[q(2., 2.6, 3.6), q(2.5, 18., 3.6), q(3.4, 35., 3.3)],
                    false,
                );
                let shoulder = at(s * if woman { 7. } else { 8.2 }, 0., 55.5);
                let (elbow, hand) = if work {
                    (at(s * 9.4, 1.5, 44.), at(s * 4.2, 11., 40.))
                } else {
                    (at(s * 10.4, -0.4, 44.), at(s * 10., 2., 33.5))
                };
                m.tube("clothes", &[shoulder, elbow], 1.9, 8);
                m.tube("skin", &[elbow, hand], 1.35, 8);
                m.ball("skin", hand, 1.8);
            }
            let q = |a: f64, b: f64, z: f64| oring([0., 0.], a, b, z, 12);
            let (hip, waist, chest) = if woman {
                (7., 5.2, 6.6)
            } else {
                (6.6, 6.2, 8.)
            };
            m.loft(
                "clothesAlt",
                &[q(hip * 0.9, 4., 32.), q(hip, 4.6, 36.), q(waist, 4., 41.)],
                false,
            );
            m.loft(
                "clothes",
                &[
                    q(waist * 1.03, 4.1, 39.),
                    q(waist * 1.02, 4.1, 43.),
                    q(chest, 4.9, 51.),
                    q(chest, 4.2, 56.),
                    q(3., 2.6, 58.6),
                ],
                false,
            );
            m.tube("skin", &[at(0., 0., 58.), at(0., 0.3, 62.)], 1.9, 8);
            m.loft(
                "skin",
                &[
                    oring([0., 0.6], 1.8, 2., 60., 10),
                    oring([0., 0.5], 2.9, 3.6, 63., 10),
                    oring([0., 0.4], 3.1, 3.8, 66.5, 10),
                    oring([0., 0.2], 1.8, 2.3, 69.6, 10),
                ],
                false,
            );
            gem(m, "skin", at(0., 4.2, 64.4), 0.7);
            m.loft(
                "hair",
                &[
                    oring([0., -1.2], 3.2, 3.4, if woman { 58. } else { 64. }, 10),
                    oring([0., -0.8], 3.5, 3.6, 67., 10),
                    oring([0., -0.2], 2.6, 3., 70., 10),
                ],
                false,
            );
        },
    );
}
fn wheel(m: &mut Mesh, x: f64, y: f64, r: f64, wide: f64) {
    let s = x.signum();
    m.tube("tire", &[at(x - s * wide, y, r), at(x, y, r)], r, 16);
    m.tube(
        "rim",
        &[at(x - s * 0.5, y, r), at(x + s * 0.3, y, r)],
        r * 0.62,
        10,
    );
}
/// Side profile with two wheel arches, front toward +y. `top` runs from the
/// front bumper to the back.
fn body(m: &mut Mesh, w: f64, z: f64, axles: P2, r: f64, top: &[P2]) {
    let mut q = Vec::new();
    for y in axles {
        q.extend((0..=6).map(|i| {
            let (s, c) = (PI - PI * i as f64 / 6.).sin_cos();
            [y + (r + 2.) * c, z + (r * 2. + 1.5 - z) * s]
        }));
    }
    q.extend_from_slice(top);
    m.run("carPaint", &q, -w * 0.5, w * 0.5);
}
fn car_lights(m: &mut Mesh, w: f64, f: P2, b: P2) {
    for s in [-1., 1.] {
        cb(
            m,
            "headlight",
            at(s * (w * 0.5 - 8.), f[0], f[1]),
            at(11., 1.6, 4.),
        );
        cb(
            m,
            "taillight",
            at(s * (w * 0.5 - 7.), b[0], b[1]),
            at(9., 1.6, 4.),
        );
    }
}
/// Glass house from the belt to the roof, with a painted roof panel.
fn cabin(m: &mut Mesh, belt: (f64, P2, f64), roof: (f64, P2, f64)) {
    let r = |k: (f64, P2, f64), dz: f64| lift(&rect(-k.0, k.0, k.1[0], k.1[1]), k.2 + dz);
    m.loft("carGlass", &[r(belt, -1.), r(roof, 0.)], false);
    m.loft(
        "carPaint",
        &[
            r(roof, -0.4),
            r(roof, 1.),
            r((roof.0 - 4., [roof.1[0] + 5., roof.1[1] - 5.], roof.2), 2.2),
        ],
        false,
    );
    for s in [-1., 1.] {
        for i in 0..2 {
            stick(
                m,
                "carPaint",
                at(s * belt.0, belt.1[i], belt.2 - 1.),
                at(s * roof.0, roof.1[i], roof.2),
                1.2,
            );
        }
        let y = (belt.1[0] + belt.1[1]) * 0.5;
        stick(
            m,
            "carPaint",
            at(s * belt.0, y, belt.2 - 1.),
            at(s * roof.0, y, roof.2),
            1.,
        );
    }
}
/// A capsule board outline in elevation, standing on z = 0.
fn deck_shape(w: f64, l: f64) -> Vec<P2> {
    rounded(-w * 0.5, w * 0.5, 0., l, w * 0.48, 5)
}
fn snowboard(m: &mut Mesh, s: &'static str, w: f64, l: f64) {
    m.face(s, &deck_shape(w, l), 0., 0.45);
    for z in [l * 0.34, l * 0.66] {
        cb(m, "rubber", at(0., 1., z - 4.), at(9., 1.2, 8.));
        cb(m, "rubber", at(0., 3.2, z - 5.), at(8.4, 3.6, 1.6));
        for x in [-4.1, 4.1] {
            cb(m, "rubber", at(x, 3., z - 4.), at(0.5, 3., 3.));
        }
    }
}

fn objects(c: &mut Catalog<'_>, row: Row) -> bool {
    let thing = |cat: &'static str, note: &str| made(row, cat, "furniture", note).island();
    match row.name {
        "Rab V-1" => put(c, thing("Decor/People", "generic 70 inch standing figure for scale. It is not a likeness of anyone."), |m| person(m, 70., false, false)),
        "Woman With Chopping Block" => put(c, thing("Decor/People", "generic 65 inch figure working at a chopping block, for scale. It is not a likeness of anyone."), |m| {
            person(m, 65., true, true);
            m.place(at(0., 15., 0.), 0., |m| {
                legs(m, "legs", 24., 16., 31., 3.);
                m.block("top", [-13., 13.], [-9., 9.], [31., 35.]);
                m.block("tabletop", [-8., 8.], [-6., 5.], [35., 36.]);
                for x in [-4., 0., 4.] {
                    gem(m, "leaves", at(x, 1., 37.), 1.4);
                }
                m.block("steel", [4.6, 5.], [-5., 2.], [36.2, 37.8]);
            });
        }),
        "Construction Level Rack for Shop" => put(c, thing("Furniture/Garage", "wall rack with four spirit levels from 42 to 72 inches."), |m| {
            for x in [-18., 18.] {
                m.block("lumber", [x - 1.75, x + 1.75], [0., 1.5], [0., 36.]);
                for i in 0..4 {
                    let z = 3. + 8.5 * i as f64;
                    m.block("lumber", [x - 0.75, x + 0.75], [1.5, 5.5], [z, z + 1.5]);
                    m.block("lumber", [x - 0.75, x + 0.75], [4.8, 5.5], [z + 1.5, z + 3.]);
                }
            }
            for (i, l) in [72., 60., 48., 42.].into_iter().enumerate() {
                let z = 4.5 + 8.5 * i as f64;
                m.block("board", [-l * 0.5, l * 0.5], [2.2, 3.3], [z, z + 4.6]);
                for x in [-l * 0.38, 0., l * 0.38] {
                    m.block("light", [x - 1.3, x + 1.3], [2.1, 3.4], [z + 1.5, z + 3.1]);
                }
            }
        }),
        "Cloth Canopy" => put(c, made(row, "Outdoor/Garden Structures", "site", "120 inch square fabric shade on four posts, drawn with a fixed sag.").island(), |m| {
            for x in [-58., 58.] {
                for y in [-58., 58.] {
                    stick(m, "frame", at(x, y, 0.), at(x, y, 96.), 1.5);
                    cb(m, "frame", at(x, y, 0.), at(8., 8., 0.5));
                }
            }
            let sheet = |t: f64| -> Vec<Vec<P3>> {
                (0..=6)
                    .map(|i| {
                        let y = lerp(-60., 60., i as f64 / 6.);
                        let z = |x: f64| 90. + 6. * (x * x + y * y) / 7200. + 4. * (1. - x * x / 3600.) * (y / 60.).powi(2);
                        let up = (0..=6).map(|j| lerp(-60., 60., j as f64 / 6.));
                        let down = up.clone().rev();
                        up.map(|x| at(x, y, z(x))).chain(down.map(|x| at(x, y, z(x) + t))).collect()
                    })
                    .collect()
            };
            m.loft("canopy", &sheet(0.4), false);
        }),
        "Rabs Rubicon" => put(c, thing("Furniture/Garage", "generic boxy open-top off-road vehicle, 72 by 164 inches. Not a scale model of a real vehicle.").paint(&[("carPaint", "furn-car-paint-red")]), |m| {
            body(m, 60., 18., [-48., 48.], 16., &[[76., 22.], [76., 44.], [22., 48.], [22., 50.], [-74., 50.], [-74., 22.]]);
            for x in [-33., 33.] {
                for y in [-48., 48.] {
                    wheel(m, x, y, 16., 10.);
                    m.block("ties", [x - 5., x + 5.], [y - 21., y + 21.], [35.2, 37.]);
                }
            }
            for y in [[75., 82.], [-80., -73.]] {
                m.block("ties", [-34., 34.], y, [22., 28.]);
            }
            for i in 0..7 {
                let x = (i as f64 - 3.) * 4.4;
                m.block("ties", [x - 1.2, x + 1.2], [75.8, 76.5], [30., 41.]);
            }
            for s in [-1., 1.] {
                m.disc("headlight", at(s * 22., 75.8, 37.), at(s * 22., 76.8, 37.), 4.);
                cb(m, "taillight", at(s * 26., -74.2, 38.), at(4., 1., 7.));
                m.tube("ties", &[at(s * 25., -66., 49.), at(s * 24., -62., 72.), at(s * 24., -8., 73.), at(s * 26., 18., 71.)], 1.3, 6);
                m.run("ties", &[[20., 49.], [22., 49.], [19., 71.], [17., 71.]], s * 27. - 1., s * 27. + 1.);
                for y in [2., -34.] {
                    m.place(at(s * 13., y, 34.), 0., |m| {
                        cush(m, "upholstery", at(0., 0., 16.4), at(19., 19., 5.));
                        cush(m, "upholstery", at(0., -9., 20.), at(18., 4., 20.));
                    });
                }
            }
            m.run("carGlass", &[[20.6, 50.], [21.2, 50.], [18.4, 70.], [17.8, 70.]], -26., 26.);
            m.block("ties", [-28., 28.], [17., 19.4], [70., 72.]);
            m.disc("tire", at(0., -74., 42.), at(0., -84., 42.), 15.);
            m.disc("rim", at(0., -83.9, 42.), at(0., -84.6, 42.), 8.);
        }),
        "Small SUV" => put(c, thing("Furniture/Garage", "generic compact SUV, 72 by 174 inches. Not a scale model of a real vehicle.").paint(&[("carPaint", "furn-car-paint-blue")]), |m| {
            body(m, 70., 10., [-52., 53.], 14., &[[85., 14.], [87., 24.], [84., 36.], [40., 41.], [30., 42.], [-84., 42.], [-87., 30.], [-86., 14.]]);
            cabin(m, (33., [-82., 34.], 42.), (27., [-72., 8.], 64.));
            for x in [-35.4, 35.4] {
                for y in [-52., 53.] {
                    wheel(m, x, y, 14., 9.);
                }
                cb(m, "carPaint", at(x * 1.08, 24., 41.), at(5., 4., 5.));
            }
            car_lights(m, 70., [84.6, 30.], [-85.6, 34.]);
            m.block("ties", [-20., 20.], [85.5, 87.6], [19., 27.]);
            m.block("ties", [-34., 34.], [-88., -84.], [13., 20.]);
        }),
        "Sports Car" => put(c, thing("Furniture/Garage", "generic low two-seat coupe, 74 by 176 inches. Not a scale model of a real vehicle.").paint(&[("carPaint", "furn-car-paint-red")]), |m| {
            body(m, 72., 6., [-50., 52.], 13., &[[84., 8.], [88., 14.], [82., 23.], [52., 31.], [18., 34.], [-40., 35.], [-82., 36.], [-88., 30.], [-86., 9.]]);
            cabin(m, (31., [-66., 24.], 35.), (22., [-32., -4.], 48.));
            for x in [-36.4, 36.4] {
                for y in [-50., 52.] {
                    wheel(m, x, y, 13., 10.);
                }
            }
            car_lights(m, 70., [80.5, 21.], [-86.8, 28.]);
            m.block("ties", [-24., 24.], [86., 88.4], [9., 13.]);
            m.block("carPaint", [-32., 32.], [-90., -80.], [42., 43.4]);
            for x in [-22., 22.] {
                m.block("carPaint", [x - 1., x + 1.], [-87., -82.], [34., 42.2]);
            }
            for x in [-14., 14.] {
                m.tube("rim", &[at(x, -84., 12.), at(x, -89., 12.)], 2., 10);
            }
        }),
        "Ski Racks" => put(c, thing("Furniture/Garage", "72 inch wall rack with four pairs of skis and poles."), |m| {
            for z in [18., 62.] {
                m.block("lumber", [-36., 36.], [0., 1.5], [z, z + 5.5]);
            }
            for i in 0..4 {
                let x = i as f64 * 17. - 25.5;
                for d in [-2.4, 2.4] {
                    let s = if i % 2 == 0 { "board" } else { "boardAlt" };
                    m.run(s, &[[2., 0.], [2.5, 0.], [2.5, 62.], [5., 70.], [4.6, 70.4], [2., 62.4]], x + d - 1.6, x + d + 1.6);
                    cb(m, "rubber", at(x + d, 3.7, 28.), at(2.6, 2.4, 9.));
                    stick(m, "metal", at(x + 6.4 + d * 0.3, 3., 4.), at(x + 6.4 + d * 0.3, 3., 50.), 0.3);
                    m.block("lumber", [x + d * 2. - 0.5, x + d * 2. + 0.5], [1.5, 6.], [64., 65.2]);
                }
            }
        }),
        "Snowboard" => put(c, thing("Decor/Sports Equipment", "61 inch snowboard with bindings, shown standing."), |m| snowboard(m, "board", 10.4, 61.)),
        "Rabs Rolling Snowboard Rack" => put(c, thing("Furniture/Garage", "48 inch rolling rack holding five boards on edge."), |m| {
            for x in [-24., 24.] {
                m.block("lumber", [x - 0.75, x + 0.75], [-14., 14.], [4., 7.5]);
                for y in [-12., 12.] {
                    m.tube("rubber", &[at(x - 0.6, y, 2.), at(x + 0.6, y, 2.)], 2., 10);
                    m.block("housing", [x - 0.9, x + 0.9], [y - 0.8, y + 0.8], [3., 4.1]);
                }
                m.block("lumber", [x - 0.75, x + 0.75], [-1.75, 1.75], [7.5, 48.]);
            }
            for y in [-10., 10.] {
                m.block("lumber", [-23.3, 23.3], [y - 1.75, y + 1.75], [6., 7.5]);
            }
            m.block("lumber", [-23.3, 23.3], [-0.75, 0.75], [40., 43.5]);
            for i in 0..6 {
                let x = i as f64 * 8. - 20.;
                m.block("lumber", [x - 0.5, x + 0.5], [0.7, 12.], [41., 42.2]);
            }
            for i in 0..5 {
                let x = i as f64 * 8. - 16.;
                m.place(at(x, 6., 7.5), FRAC_PI_2, |m| m.face(if i % 2 == 0 { "board" } else { "boardAlt" }, &deck_shape(10., 56. + 1.5 * i as f64), -0.25, 0.25));
            }
        }),
        "SLABANG Alarm Clock" => put(c, thing("Decor/Accessories", "round twin-foot alarm clock, 5 inches across. Generic interpretation; the hands do not move."), |m| {
            m.disc("fixture", at(0., -1., 3.2), at(0., 1., 3.2), 2.5);
            m.disc("paper", at(0., 0.9, 3.2), at(0., 1.08, 3.2), 2.2);
            for (a, l) in [(0.9, 1.2), (2.4, 1.7)] {
                let (s, c) = f64::sin_cos(a);
                m.tube("rubber", &[at(0., 1.14, 3.2), at(l * c, 1.14, 3.2 + l * s)], 0.08, 4);
            }
            for i in 0..4 {
                let (s, c) = (FRAC_PI_2 * i as f64).sin_cos();
                cb(m, "rubber", at(1.85 * c, 1.1, 3.1 + 1.85 * s), at(0.2, 0.08, 0.2));
            }
            for x in [-1.3, 1.3] {
                stick(m, "fixture", at(x * 1.2, 0., 0.), at(x, 0., 1.2), 0.3);
            }
            cyl(m, "fixture", at(0., 0., 5.6), 0.7, 0.6);
        }),
        "Rabs Job Box" => put(c, thing("Furniture/Garage", "48 by 24 inch steel job-site chest with lid, handles and skids.").paint(&[("steel", "paint-ext-brown")]), |m| {
            for y in [-8., 8.] {
                m.block("lumber", [-23., 23.], [y - 2., y + 2.], [0., 4.]);
            }
            m.block("steel", [-24., 24.], [-12., 12.], [4., 26.]);
            m.run("steel", &[[-12.3, 26.2], [12.6, 26.2], [12.6, 28.4], [6., 30.5], [-12.3, 30.5]], -24.4, 24.4);
            for x in [-18., 0., 18.] {
                m.block("steel", [x - 1., x + 1.], [12., 12.5], [5., 25.]);
            }
            for s in [-1., 1.] {
                m.tube("housing", &[at(s * 24., -4., 18.), at(s * 26.5, -4., 18.), at(s * 26.5, 4., 18.), at(s * 24., 4., 18.)], 0.5, 6);
                cb(m, "housing", at(s * 12., 12.8, 23.), at(3., 0.8, 5.));
            }
        }),
        _ => return false,
    }
    true
}
