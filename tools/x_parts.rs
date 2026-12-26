//! Original cabinet door, drawer, insert and hardware models.
//!
//! The public inventory supplies only a name and a folder. Sizes written in a
//! name are used as written. Everything else is a typical trade size, so the
//! profiles are HomeCraft designs and not a maker's drawings. Colors that
//! differ only by finish intentionally share one shape. Units are inches,
//! with x along the wall, y into the room and z up.
use super::*;

const DOORS: &str = "Cabinet Parts/Doors and Drawers";
const PANELS: &str = "Cabinet Parts/Panels and Trim";
const INSERTS: &str = "Cabinet Parts/Inserts";
const FIRE_DOORS: &str = "Fireplaces/Doors and Panels";
const SHELF: &str = "Decor/Shelf Styling";
const SHOES: &str = "Closet/Shoes";
const GARMENTS: &str = "Closet/Clothing";
const CLOSET: &str = "Closet/Fittings";
const PULLS: &str = "Hardware/Cabinet Pulls and Knobs";
const LOCKS: &str = "Hardware/Door Hardware";
const GLAZING: &str = "Hardware/Shower Glass";
const STEEL: &str = "Hardware/Structural Connectors";

type Paint = (&'static str, &'static str);

/// Finishes for part names used only here.
const BASE: &[Paint] = &[
    ("door", "cabinet-white"),
    ("panel", "cabinet-white"),
    ("inlay", "metal-gold"),
    ("steel", "metal-galvanized"),
    ("appliance", "metal-stainless"),
    ("dark", "plastic-black"),
    ("upper", "leather-black"),
    ("sole", "rubber-black"),
    ("lining", "leather-tan"),
    ("stripe", "leather-white"),
    ("lace", "fabric-white"),
    ("cloth1", "fabric-navy"),
    ("cloth2", "fabric-gray"),
    ("cloth3", "fabric-linen"),
    ("cloth4", "fabric-chambray"),
    ("book1", "fabric-navy"),
    ("book2", "fabric-red"),
    ("book3", "fabric-linen"),
    ("book4", "fabric-green"),
    ("pages", "furn-book-pages"),
    ("art", "furn-art-abstract"),
    ("bottle", "fx-bottle"),
    ("liquor", "glass-tinted"),
    ("label", "paint-cream"),
    ("contents", "wood-pine"),
    ("spice", "paint-mustard"),
    ("ceramic", "ceramic-white"),
    ("glaze", "paint-teal"),
    ("pot", "tile-terracotta"),
    ("leaf", "foliage-green"),
    ("soil", "dirt"),
    ("wicker", "wood-ash"),
    ("crate", "wood-driftwood"),
    ("cushion", "fabric-linen"),
    ("leather", "leather-cognac"),
    ("felt", "fabric-green"),
    ("display", "fx-display"),
    ("detergent", "paint-blue"),
    ("cap", "stone-marble-white"),
    ("paint", "paint-light-gray"),
    ("crystal", "acrylic-clear"),
    ("shelf", "wood-oak"),
    ("live", "wood-walnut"),
];

fn entry(row: Row, category: &'static str, note: &str, cost: f64) -> Item {
    let mut it = x_item(row, category).note(note).cost(cost);
    // A loose panel must never act as a working fireplace or fixture.
    it.kind = "Accessory";
    it
}
/// Adds a model with the finishes for the parts it really contains.
fn put(c: &mut Catalog<'_>, it: Item, paint: &[Paint], draw: impl Fn(&mut Mesh)) {
    let mut probe = Mesh::new();
    draw(&mut probe);
    let used: Vec<Paint> = BASE
        .iter()
        .chain(paint)
        .filter(|f| probe.slots.contains(&f.0))
        .copied()
        .collect();
    c.add(it.paint(&used), |m| draw(m));
}
fn missing(row: Row) -> ! {
    panic!("No part model for {} in {}", row.name, row.folder)
}

pub(super) fn add(c: &mut Catalog<'_>, row: Row) {
    let name = row.name.to_ascii_lowercase();
    let n = name.trim();
    let f = row.folder;
    if row.kind == "Hardware" {
        return hardware(c, row, n);
    }
    if f.contains("Shoes/Angled") || f.contains("Shoes/Flat") {
        shoes(c, row, n);
    } else if f.contains("Shower Builder Walls") {
        shower_walls(c, row, n);
    } else if f.contains("Hanging Clothes")
        || f.contains("Closet Rod")
        || n.starts_with("closet rod")
    {
        closet_rods(c, row, n);
    } else if n.starts_with("vanity chair") {
        vanity_chair(c, row, n);
    } else if f.contains("Sofa Builder") {
        sofa_part(c, row, n);
    } else if f.ends_with("/Ladder") {
        ladder_part(c, row, n);
    } else if f.starts_with("Fireplace Dynamic") {
        fireplace_part(c, row, n);
    } else if let Some(d) = door_style(n, f) {
        styled_door(c, row, n, d);
    } else if f.starts_with("Shelf Replacement System/3")
        || f.starts_with("Shelf Replacement System/4")
        || f.ends_with("Closet Components/Accessories")
        || n.starts_with("closet-folded")
    {
        shelf_goods(c, row, n);
    } else if n.contains("shelf") || n.contains("towel as") || n.contains("towels") {
        shelves(c, row, n);
    } else {
        special(c, row, n);
    }
}

// Shared solids

/// Two positions in increasing order, for parts mirrored left and right.
fn span(a: f64, b: f64) -> P2 {
    [a.min(b), a.max(b)]
}

/// A cushion shape with few faces.
fn pad(m: &mut Mesh, slot: &'static str, x: P2, y: P2, z: P2, r: f64) {
    let e = (r * 0.5).min((z[1] - z[0]) * 0.3);
    let q = |i: f64| rounded(x[0] + i, x[1] - i, y[0] + i, y[1] - i, r, 1);
    let rings = [
        lift(&q(e), z[0]),
        lift(&q(0.), z[0] + e),
        lift(&q(0.), z[1] - e),
        lift(&q(e), z[1]),
    ];
    m.loft(slot, &rings, false);
}
fn cylinder(m: &mut Mesh, slot: &'static str, p: P3, h: f64, r: f64) {
    m.prism(slot, &circle(p[0], p[1], r, 14), p[2], p[2] + h);
}
/// A lathe standing at a point. The profile holds radius and height.
fn spun(m: &mut Mesh, slot: &'static str, p: P3, q: &[P2], n: usize) {
    let q: Vec<P2> = q.iter().map(|v| [v[0], v[1] + p[2]]).collect();
    m.lathe(slot, [p[0], p[1]], &q, n);
}
/// A lathe whose axis comes out of the wall. The profile holds radius and y.
fn knob(m: &mut Mesh, slot: &'static str, x: f64, z: f64, q: &[P2], n: usize) {
    let rings: Vec<Vec<P3>> = q
        .iter()
        .map(|v| {
            circle(x, z, v[0].max(0.), n)
                .iter()
                .map(|p| [p[0], v[1], p[1]])
                .collect()
        })
        .collect();
    m.loft(slot, &rings, false);
}
/// An open box with sloping sides and a solid floor.
fn bin(m: &mut Mesh, slot: &'static str, x: P2, y: P2, h: f64, taper: f64, t: f64) {
    let q = |i: f64, z: f64| lift(&rect(x[0] + i, x[1] - i, y[0] + i, y[1] - i), z);
    m.loft(
        slot,
        &[q(taper, 0.), q(0., h), q(t, h), q(taper + t, t)],
        false,
    );
}
/// A rectangular hoop around a box.
fn band(m: &mut Mesh, slot: &'static str, x: P2, y: P2, z: P2, t: f64) {
    let q = |i: f64, z: f64| lift(&rect(x[0] + i, x[1] - i, y[0] + i, y[1] - i), z);
    m.loft(
        slot,
        &[q(0., z[0]), q(0., z[1]), q(t, z[1]), q(t, z[0])],
        true,
    );
}
fn ring_frame(m: &mut Mesh, slot: &'static str, x: P2, z: P2, t: f64, y: P2) {
    m.border(
        slot,
        &rect(x[0], x[1], z[0], z[1]),
        &rect(x[0] + t, x[1] - t, z[0] + t, z[1] - t),
        y[0],
        y[1],
    );
}
/// A flat strip between two points of an elevation.
fn strap(m: &mut Mesh, slot: &'static str, a: P2, b: P2, w: f64, y: P2) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let n = [-(b[1] - a[1]) / l * w * 0.5, (b[0] - a[0]) / l * w * 0.5];
    let q = [
        [a[0] - n[0], a[1] - n[1]],
        [b[0] - n[0], b[1] - n[1]],
        [b[0] + n[0], b[1] + n[1]],
        [a[0] + n[0], a[1] + n[1]],
    ];
    m.face(slot, &q, y[0], y[1]);
}
/// A panel with its edges sloped back.
fn bevel(m: &mut Mesh, slot: &'static str, x: P2, z: P2, y: [f64; 3], by: f64) {
    let q = |i: f64, y: f64| -> Vec<P3> {
        rect(x[0] + i, x[1] - i, z[0] + i, z[1] - i)
            .iter()
            .map(|p| [p[0], y, p[1]])
            .collect()
    };
    m.loft(slot, &[q(0., y[0]), q(0., y[1]), q(by, y[2])], false);
}
fn blade(m: &mut Mesh, slot: &'static str, a: P3, b: P3, w: f64) {
    let d = unit(sub(b, a));
    let up = if d[2].abs() > 0.95 {
        [0., 1., 0.]
    } else {
        [0., 0., 1.]
    };
    let side = unit(cross(d, up));
    let top = cross(side, d);
    let mid = |v: P3, s: f64| -> P3 { std::array::from_fn(|i| lerp(a[i], b[i], 0.5) + v[i] * s) };
    let q = [
        a,
        b,
        mid(side, w * 0.5),
        mid(top, w * 0.12),
        mid(side, -w * 0.5),
        mid(top, -w * 0.12),
    ];
    let mut faces = Vec::new();
    for i in 0..4 {
        let j = (i + 1) % 4;
        faces.push([0, 2 + j, 2 + i]);
        faces.push([1, 2 + i, 2 + j]);
    }
    m.solid(slot, &q, &faces);
}

// Doors

#[derive(Clone, Copy, PartialEq)]
enum Fill {
    Open,
    Slab,
    Flat,
    Raised,
    Boards,
    SlatsAcross,
    SlatsUp,
    Reeded,
    Louver,
    Glass,
    Cross,
    Diamond,
}
#[derive(Clone, Copy, PartialEq)]
enum Top {
    Flat,
    Arch,
    Cathedral,
    Double,
    HalfLeft,
    Keyhole,
}
#[derive(Clone, Copy)]
struct Door {
    w: f64,
    h: f64,
    t: f64,
    side: f64,
    rail: f64,
    fill: Fill,
    cols: usize,
    rows: usize,
    bead: f64,
    top: Top,
    finish: &'static str,
}
const DOOR: Door = Door {
    w: 18.,
    h: 30.,
    t: 0.75,
    side: 2.5,
    rail: 2.5,
    fill: Fill::Flat,
    cols: 1,
    rows: 1,
    bead: 0.,
    top: Top::Flat,
    finish: "cabinet-white",
};

/// Height of the opening above its spring line, from 0 to 1.
fn arch(top: Top, t: f64) -> f64 {
    let u = (2. * t - 1.).abs();
    match top {
        Top::Flat => 0.,
        Top::Arch => (1. - u * u).sqrt(),
        Top::Cathedral => {
            if u < 0.7 {
                (0.5 + 0.5 * (PI * u / 0.7).cos()).powf(0.7)
            } else {
                0.
            }
        }
        Top::Double => (TAU * t).sin().abs(),
        Top::HalfLeft => (1. - (1. - t) * (1. - t)).sqrt(),
        Top::Keyhole => {
            if u < 0.6 {
                0.25 + 0.75 * (1. - (u / 0.6) * (u / 0.6)).sqrt()
            } else {
                0.
            }
        }
    }
}
fn fill_cell(m: &mut Mesh, fill: Fill, x: P2, z: P2, t: f64) {
    let (w, h) = (x[1] - x[0], z[1] - z[0]);
    let back = [t * 0.2, t * 0.5];
    match fill {
        Fill::Open | Fill::Slab => {}
        Fill::Flat => m.block("panel", x, back, z),
        Fill::Raised => {
            m.block("panel", x, back, z);
            let e = 0.35_f64.min(w * 0.1).min(h * 0.1);
            let by = 1.4_f64.min(w * 0.2).min(h * 0.2);
            bevel(
                m,
                "panel",
                [x[0] + e, x[1] - e],
                [z[0] + e, z[1] - e],
                [t * 0.45, t * 0.55, t * 0.95],
                by,
            );
        }
        Fill::Boards => {
            m.block("panel", x, [t * 0.15, t * 0.35], z);
            let q = spread(x[0], x[1], 2.);
            for s in q.windows(2) {
                m.block("panel", [s[0] + 0.05, s[1] - 0.05], [t * 0.3, t * 0.55], z);
            }
        }
        Fill::Reeded => {
            m.block("panel", x, [t * 0.15, t * 0.45], z);
            for s in spread(x[0], x[1], 1.).windows(2) {
                let (r, a) = ((s[1] - s[0]) * 0.46, (s[0] + s[1]) * 0.5);
                let q = [
                    [a - r, t * 0.4],
                    [a + r, t * 0.4],
                    [a + r * 0.6, t * 0.8],
                    [a - r * 0.6, t * 0.8],
                ];
                m.prism("panel", &q, z[0], z[1]);
            }
        }
        Fill::SlatsAcross => {
            m.block("dark", x, [t * 0.05, t * 0.2], z);
            for s in spread(z[0], z[1], 1.75).windows(2) {
                m.block("panel", x, [t * 0.2, t * 0.85], [s[0] + 0.15, s[1] - 0.15]);
            }
        }
        Fill::SlatsUp => {
            m.block("dark", x, [t * 0.05, t * 0.2], z);
            for s in spread(x[0], x[1], 1.75).windows(2) {
                m.block("panel", [s[0] + 0.15, s[1] - 0.15], [t * 0.2, t * 0.85], z);
            }
        }
        Fill::Louver => {
            for s in spread(z[0], z[1], 1.6).windows(2) {
                let q = [
                    [t * 0.85, s[0]],
                    [t * 0.85, s[0] + 0.25],
                    [t * 0.1, s[1] + 0.1],
                    [t * 0.1, s[1] - 0.15],
                ];
                m.run("panel", &q, x[0], x[1]);
            }
        }
        Fill::Glass => m.block("glass", x, [t * 0.35, t * 0.5], z),
        Fill::Cross => {
            m.block("panel", x, back, z);
            let b = 1.5_f64.min(w * 0.15);
            strap(
                m,
                "inlay",
                [x[0], z[0]],
                [x[1], z[1]],
                b,
                [t * 0.45, t * 0.8],
            );
            strap(
                m,
                "inlay",
                [x[0], z[1]],
                [x[1], z[0]],
                b,
                [t * 0.45, t * 0.78],
            );
        }
        Fill::Diamond => {
            m.block("panel", x, back, z);
            let c = [(x[0] + x[1]) * 0.5, (z[0] + z[1]) * 0.5];
            let q = |k: f64| {
                let (a, b) = (w * 0.5 * k, h * 0.5 * k);
                vec![
                    [c[0] + a, c[1]],
                    [c[0], c[1] + b],
                    [c[0] - a, c[1]],
                    [c[0], c[1] - b],
                ]
            };
            m.border("door", &q(1.), &q(0.76), t * 0.45, t * 0.85);
            m.face("door", &q(0.4), t * 0.45, t * 0.85);
        }
    }
}
fn draw_door(m: &mut Mesh, d: &Door) {
    let (a, t) = (d.w * 0.5, d.t);
    if d.fill == Fill::Slab {
        m.block("door", [-a, a], [0., t], [0., d.h]);
        return;
    }
    let x = [-a + d.side, a - d.side];
    let rise = if d.top == Top::Flat {
        0.
    } else {
        ((x[1] - x[0]) * 0.24).min(d.h * 0.25)
    };
    let hi = d.h - d.rail;
    m.block("door", [-a, x[0]], [0., t], [0., d.h]);
    m.block("door", [x[1], a], [0., t], [0., d.h]);
    m.block("door", x, [0., t], [0., d.rail]);
    if d.top == Top::Flat {
        m.block("door", x, [0., t], [hi, d.h]);
    } else {
        let mut q = vec![[x[1], d.h], [x[0], d.h]];
        q.extend((0..=20).map(|i| {
            let s = i as f64 / 20.;
            [lerp(x[0], x[1], s), hi - rise + rise * arch(d.top, s)]
        }));
        m.face("door", &q, 0., t);
    }
    let bar = (d.side * 0.7).min(2.);
    let (cw, ch) = (
        (x[1] - x[0] - bar * (d.cols - 1) as f64) / d.cols as f64,
        (hi - d.rail - bar * (d.rows - 1) as f64) / d.rows as f64,
    );
    for i in 1..d.cols {
        let p = x[0] + i as f64 * (cw + bar);
        m.block("door", [p - bar, p], [0.01, t - 0.02], [d.rail, hi]);
    }
    for i in 1..d.rows {
        let p = d.rail + i as f64 * (ch + bar);
        m.block("door", x, [0.02, t - 0.04], [p - bar, p]);
    }
    for i in 0..d.cols {
        for j in 0..d.rows {
            let p = x[0] + i as f64 * (cw + bar);
            let q = d.rail + j as f64 * (ch + bar);
            let arched = rise > 0. && j + 1 == d.rows;
            // A raised field stops at the spring line of an arch.
            if arched && d.fill == Fill::Raised {
                m.block("panel", [p, p + cw], [t * 0.2, t * 0.45], [q, q + ch]);
                fill_cell(m, d.fill, [p, p + cw], [q, q + ch - rise], t);
            } else {
                fill_cell(m, d.fill, [p, p + cw], [q, q + ch], t);
            }
            if d.bead > 0. && !arched {
                ring_frame(
                    m,
                    "door",
                    [p, p + cw],
                    [q, q + ch],
                    d.bead,
                    [t * 0.3, t * 0.82],
                );
            }
        }
    }
}

/// Shared proportions for the door names used in more than one folder.
fn face_style(n: &str) -> Option<Door> {
    let d = DOOR;
    Some(match n {
        "beaded raised panel door" => Door {
            fill: Fill::Raised,
            bead: 0.3,
            ..d
        },
        "bishop door" => Door {
            top: Top::Cathedral,
            ..d
        },
        "bridgeport door" => Door {
            side: 3.25,
            rail: 3.25,
            bead: 0.6,
            ..d
        },
        "charleston door" => Door {
            fill: Fill::Raised,
            top: Top::Arch,
            ..d
        },
        "chelsea door" => Door {
            side: 2.,
            rail: 2.,
            bead: 0.25,
            ..d
        },
        "claudia door" => Door {
            fill: Fill::Raised,
            cols: 2,
            side: 2.,
            ..d
        },
        "claudia door-turned" => Door {
            fill: Fill::Raised,
            rows: 2,
            rail: 2.,
            ..d
        },
        "hancock door" => Door {
            rows: 2,
            side: 2.25,
            ..d
        },
        "hawthorne door" => Door {
            fill: Fill::Boards,
            ..d
        },
        "inset wellington door" => Door {
            fill: Fill::Raised,
            side: 2.,
            rail: 2.,
            bead: 0.45,
            ..d
        },
        "lexington door" => Door {
            fill: Fill::Raised,
            side: 3.,
            rail: 3.,
            ..d
        },
        "melrose door" => Door {
            side: 1.75,
            rail: 1.75,
            bead: 0.5,
            ..d
        },
        "messina door" => Door {
            fill: Fill::Raised,
            side: 2.75,
            rail: 3.5,
            bead: 0.55,
            t: 0.875,
            ..d
        },
        "modesto door" => Door {
            fill: Fill::Slab,
            ..d
        },
        "myanmar door horz" => Door {
            fill: Fill::SlatsAcross,
            side: 1.5,
            rail: 1.5,
            finish: "wood-teak",
            ..d
        },
        "myanmar door vert" => Door {
            fill: Fill::SlatsUp,
            side: 1.5,
            rail: 1.5,
            finish: "wood-teak",
            ..d
        },
        "nova door" => Door {
            side: 0.75,
            rail: 0.75,
            ..d
        },
        "sandia door" => Door {
            fill: Fill::Boards,
            side: 3.,
            rail: 4.,
            finish: "wood-pine",
            ..d
        },
        "saybrook door" => Door {
            fill: Fill::Raised,
            top: Top::Cathedral,
            ..d
        },
        "slab door" => Door {
            fill: Fill::Slab,
            ..d
        },
        "wellington door" => Door {
            fill: Fill::Raised,
            side: 2.25,
            rail: 2.25,
            ..d
        },
        "wells cabinet door" => Door {
            side: 2.25,
            rail: 2.25,
            ..d
        },
        "winslow door" => Door {
            cols: 3,
            side: 2.,
            ..d
        },
        "daoust gold cross door" => Door {
            fill: Fill::Cross,
            side: 1.75,
            rail: 1.75,
            finish: "cabinet-black",
            ..d
        },
        _ => return None,
    })
}
fn door_style(n: &str, folder: &str) -> Option<Door> {
    let d = DOOR;
    let closet = folder.contains("Door Faces");
    if let Some(d) = face_style(n) {
        return Some(d);
    }
    let drawer = Door {
        w: 24.,
        h: 10.,
        side: 2.,
        rail: 2.,
        ..d
    };
    Some(match n {
        "brenlo wainscot (cabinet door)" => Door {
            w: 36.,
            h: 34.5,
            cols: 2,
            fill: Fill::Raised,
            bead: 0.3,
            ..d
        },
        "cabinet - benton door" => Door {
            side: 2.25,
            rail: 2.25,
            bead: 0.4,
            finish: "cabinet-gray",
            ..d
        },
        "diamond cabinet door" => Door {
            fill: Fill::Diamond,
            side: 2.,
            rail: 2.,
            ..d
        },
        "door a" => Door {
            side: 3.,
            rail: 3.,
            ..d
        },
        "door a glass" => Door {
            side: 3.,
            rail: 3.,
            fill: Fill::Glass,
            ..d
        },
        "door b-48" => Door {
            h: 48.,
            rows: 2,
            ..d
        },
        "door b-60" => Door {
            h: 60.,
            rows: 2,
            ..d
        },
        "door c" => Door {
            fill: Fill::Raised,
            side: 2.75,
            rail: 2.75,
            rows: 2,
            ..d
        },
        "double cathedral door" => Door {
            w: 30.,
            fill: Fill::Raised,
            cols: 2,
            top: Top::Double,
            ..d
        },
        "double cathedral drawer" => Door {
            w: 30.,
            h: 12.,
            top: Top::Double,
            ..drawer
        },
        "drawer d" => Door {
            h: 6.,
            fill: Fill::Slab,
            ..drawer
        },
        "drawer e" => Door {
            h: 8.,
            side: 1.75,
            rail: 1.75,
            ..drawer
        },
        "drawer f" => Door {
            fill: Fill::Raised,
            ..drawer
        },
        "galena square door" => Door {
            w: 18.,
            h: 18.,
            bead: 0.4,
            ..d
        },
        "glass mullion cabinet door with emitters" => Door {
            fill: Fill::Glass,
            cols: 2,
            rows: 3,
            side: 2.,
            rail: 2.,
            ..d
        },
        "ogee shaker inset" => Door {
            bead: 0.7,
            t: 0.875,
            side: 2.25,
            rail: 2.25,
            ..d
        },
        "rabs 1.5 inch shaker" => Door {
            side: 1.5,
            rail: 1.5,
            ..d
        },
        "rabs decorative trim door" => Door {
            fill: Fill::Slab,
            finish: "cabinet-sage",
            ..d
        },
        "rabs slab" => Door {
            w: 24.,
            fill: Fill::Slab,
            finish: "cabinet-walnut",
            ..d
        },
        "rabs small metal frame glass cabinet door" => Door {
            w: 15.,
            side: 0.75,
            rail: 0.75,
            fill: Fill::Glass,
            finish: "metal-black",
            ..d
        },
        "rabs triple panel drawer" => Door {
            w: 36.,
            cols: 3,
            ..drawer
        },
        "rabs 3 panel drawer" => Door {
            w: 30.,
            cols: 3,
            side: 1.75,
            rail: 1.75,
            ..drawer
        },
        "rabs-neuro cabinet door" => Door {
            fill: Fill::Reeded,
            side: 0.5,
            rail: 0.5,
            finish: "cabinet-walnut",
            ..d
        },
        "rabs-neuro cabinet drawer" => Door {
            fill: Fill::Reeded,
            side: 0.5,
            rail: 0.5,
            finish: "cabinet-walnut",
            ..drawer
        },
        "scotts costa rica door" => Door {
            fill: Fill::Louver,
            finish: "wood-teak",
            ..d
        },
        "stepped frame door" => Door {
            side: 1.25,
            rail: 1.25,
            ..d
        },
        "sliced mirror door" if closet => Door {
            h: 84.,
            side: 0.75,
            rail: 0.75,
            fill: Fill::Open,
            ..d
        },
        "sliced mirror door" => Door {
            side: 0.75,
            rail: 0.75,
            fill: Fill::Open,
            ..d
        },
        "sliced mirror drawer" => Door {
            side: 0.75,
            rail: 0.75,
            fill: Fill::Open,
            ..drawer
        },
        "modern display drawer front" => Door {
            side: 1.,
            rail: 1.,
            fill: Fill::Glass,
            finish: "cabinet-walnut",
            ..drawer
        },
        "stature door - lower" => Door {
            h: 48.,
            side: 1.5,
            rail: 1.5,
            finish: "cabinet-navy",
            ..d
        },
        "stature door - upper" => Door {
            h: 36.,
            side: 1.5,
            rail: 1.5,
            finish: "cabinet-navy",
            ..d
        },
        "stature drawer - lower" => Door {
            h: 12.,
            side: 1.5,
            rail: 1.5,
            finish: "cabinet-navy",
            ..drawer
        },
        "stature drawer - upper" => Door {
            h: 7.,
            side: 1.5,
            rail: 1.5,
            finish: "cabinet-navy",
            ..drawer
        },
        "thomas door - lower" => Door {
            h: 48.,
            rows: 2,
            bead: 0.3,
            ..d
        },
        "thomas door - upper" => Door {
            h: 36.,
            bead: 0.3,
            ..d
        },
        "thomas drawer" => Door {
            bead: 0.3,
            ..drawer
        },
        "rabs slatted door 1" => Door {
            fill: Fill::SlatsAcross,
            side: 2.,
            rail: 2.,
            finish: "wood-oak",
            ..d
        },
        "rabs slatted door 2" => Door {
            fill: Fill::SlatsUp,
            side: 2.,
            rail: 2.,
            finish: "wood-oak",
            ..d
        },
        "rabs slatted door 3" => Door {
            fill: Fill::SlatsAcross,
            side: 0.5,
            rail: 0.5,
            finish: "wood-walnut",
            ..d
        },
        "rabs slatted door 4" => Door {
            fill: Fill::SlatsUp,
            side: 0.5,
            rail: 0.5,
            finish: "wood-walnut",
            ..d
        },
        "custom vertical slat wall" => Door {
            w: 48.,
            h: 96.,
            fill: Fill::SlatsUp,
            side: 0.75,
            rail: 0.75,
            finish: "wood-oak",
            ..d
        },
        "beaded slab door" => Door {
            fill: Fill::Slab,
            ..d
        },
        "rabs inset cab door" => Door {
            w: 17.75,
            h: 29.75,
            side: 2.,
            rail: 2.,
            ..d
        },
        "front doors" => Door { w: 14.9, ..d },
        "farm sink cabinet door panel" => Door {
            w: 16.,
            h: 20.,
            ..d
        },
        "recessed cabinet door for 30\"" => Door {
            w: 30.,
            cols: 2,
            ..d
        },
        "recessed cabinet door tool" => d,
        "photo door" => Door {
            side: 1.5,
            rail: 1.5,
            fill: Fill::Open,
            finish: "wood-walnut",
            ..d
        },
        "smythsystem door" => Door {
            w: 24.,
            h: 28.,
            fill: Fill::Slab,
            finish: "metal-white",
            ..d
        },
        "wainscot door" => Door {
            w: 24.,
            h: 36.,
            ..d
        },
        "wainscot door(cabinet door)" => Door {
            w: 24.,
            h: 36.,
            fill: Fill::Raised,
            ..d
        },
        "wainscot door-2(cabinet door)" => Door {
            w: 24.,
            h: 36.,
            fill: Fill::Boards,
            ..d
        },
        "wainscot perimeter" => Door {
            w: 24.,
            h: 36.,
            fill: Fill::Open,
            bead: 0.6,
            ..d
        },
        "rabs feature panel-1(cabinet door)" => Door {
            w: 48.,
            h: 96.,
            cols: 3,
            rows: 4,
            side: 3.,
            rail: 4.,
            ..d
        },
        "rabs feature panel-2(cabinet door)" => Door {
            w: 48.,
            h: 96.,
            cols: 2,
            rows: 2,
            side: 3.,
            rail: 4.,
            bead: 0.75,
            ..d
        },
        "rabs feature panel-3(cabinet door)" => Door {
            w: 48.,
            h: 96.,
            fill: Fill::Reeded,
            side: 1.5,
            rail: 4.,
            ..d
        },
        "rabs feature panel-4(cabinet door)" => Door {
            w: 48.,
            h: 96.,
            fill: Fill::Diamond,
            cols: 2,
            rows: 3,
            side: 3.,
            rail: 4.,
            ..d
        },
        "rabs-door builder-arched window" => Door {
            w: 24.,
            h: 20.,
            top: Top::Arch,
            fill: Fill::Glass,
            ..d
        },
        "rabs-door builder-raised" => Door {
            w: 24.,
            h: 30.,
            fill: Fill::Raised,
            side: 1.,
            rail: 1.,
            ..d
        },
        "rabs-door builder-slab" => Door {
            w: 24.,
            h: 30.,
            t: 1.375,
            fill: Fill::Slab,
            ..d
        },
        "rabs-door builder-window" => Door {
            w: 24.,
            h: 30.,
            side: 1.5,
            rail: 1.5,
            fill: Fill::Glass,
            ..d
        },
        "argar's-door panel-grated window-fixed" => Door {
            w: 20.,
            h: 26.,
            side: 1.5,
            rail: 1.5,
            fill: Fill::Glass,
            finish: "wood-oak",
            ..d
        },
        _ => return None,
    })
}
/// Parts added to a named door over its basic frame.
fn door_detail(m: &mut Mesh, n: &str, d: &Door, second: bool) {
    let (a, h, t) = (d.w * 0.5, d.h, d.t);
    match n {
        "modesto door" => {
            for k in 1..4 {
                let z = h * k as f64 / 4.;
                m.block(
                    "dark",
                    [-a + 1.5, a - 1.5],
                    [t - 0.04, t + 0.03],
                    [z - 0.12, z + 0.12],
                );
            }
        }
        "inset wellington door" => {
            ring_frame(
                m,
                "door",
                [-a - 1.5, a + 1.5],
                [-1.5, h + 1.5],
                1.4,
                [0., t + 0.05],
            );
        }
        "sandia door" => strap(
            m,
            "door",
            [-a + 2.5, 3.],
            [a - 2.5, h - 3.],
            2.5,
            [t * 0.4, t * 0.95],
        ),
        "galena square door" => {
            ring_frame(
                m,
                "door",
                [-4.5, 4.5],
                [4.5, 13.5],
                0.75,
                [t * 0.4, t * 0.9],
            );
            bevel(m, "door", [-2., 2.], [7., 11.], [t * 0.4, t * 0.6, t], 1.);
        }
        "stepped frame door" => {
            for k in 1..4 {
                let e = 1.25 + (k - 1) as f64 * 0.75;
                let y = t * (1. - k as f64 * 0.15);
                ring_frame(m, "door", [-a + e, a - e], [e, h - e], 0.75, [0.05, y]);
            }
        }
        "ogee shaker inset" => {
            let (s, r) = (d.side + d.bead, d.rail + d.bead);
            ring_frame(
                m,
                "door",
                [-a + s, a - s],
                [r, h - r],
                0.35,
                [t * 0.3, t * 0.65],
            );
        }
        "rabs decorative trim door" => {
            ring_frame(
                m,
                "door",
                [-a + 1.5, a - 1.5],
                [1.5, h - 1.5],
                0.7,
                [t - 0.05, t + 0.35],
            );
            ring_frame(
                m,
                "door",
                [-a + 3., a - 3.],
                [3., h - 3.],
                0.35,
                [t - 0.05, t + 0.2],
            );
        }
        "beaded slab door" => {
            ring_frame(
                m,
                "door",
                [-a + 0.4, a - 0.4],
                [0.4, h - 0.4],
                0.3,
                [t - 0.05, t + 0.15],
            );
        }
        "glass mullion cabinet door with emitters" => {
            for x in [-a + d.side + 0.15, a - d.side - 0.15] {
                m.block(
                    "light",
                    [x - 0.12, x + 0.12],
                    [0.02, 0.2],
                    [d.rail + 0.3, h - d.rail - 0.3],
                );
            }
        }
        "sliced mirror door" | "sliced mirror drawer" => {
            let z = [d.rail, h - d.rail];
            m.block("door", [-a + d.side, a - d.side], [0.05, 0.25], z);
            for s in spread(-a + d.side, a - d.side, 3.).windows(2) {
                bevel(
                    m,
                    "mirror",
                    [s[0] + 0.05, s[1] - 0.05],
                    [z[0] + 0.05, z[1] - 0.05],
                    [0.2, 0.4, 0.55],
                    0.4,
                );
            }
        }
        "modern display drawer front" => {
            m.block("dark", [-3., 3.], [t - 0.05, t + 0.5], [h - 0.45, h - 0.1]);
        }
        "stature door - lower"
        | "stature door - upper"
        | "stature drawer - lower"
        | "stature drawer - upper" => {
            ring_frame(
                m,
                "inlay",
                [-a + d.side, a - d.side],
                [d.rail, h - d.rail],
                0.25,
                [t * 0.3, t * 0.95],
            );
        }
        "photo door" => {
            m.block("art", [-a + 1.5, a - 1.5], [0.1, 0.3], [1.5, h - 1.5]);
            ring_frame(
                m,
                "label",
                [-a + 1.5, a - 1.5],
                [1.5, h - 1.5],
                1.5,
                [0.25, 0.42],
            );
        }
        "smythsystem door" => {
            m.block(
                "dark",
                [-a + 1.5, -a + 6.],
                [t - 0.05, t + 0.1],
                [h - 5., h - 3.5],
            );
            m.block(
                "metal",
                [-a + 1.7, -a + 5.8],
                [t + 0.05, t + 0.7],
                [h - 3.8, h - 3.5],
            );
            knob(
                m,
                "metal",
                -a + 3.75,
                h - 7.,
                &[[0.45, t - 0.05], [0.45, t + 0.15]],
                14,
            );
        }
        "argar's-door panel-grated window-fixed" => {
            for x in [-5., 0., 5.] {
                m.rod("frame", at(x, t, 1.), at(x, t, h - 1.), 0.25);
            }
            for z in [h / 3., h * 2. / 3.] {
                m.block(
                    "frame",
                    [-a + 1., a - 1.],
                    [t - 0.1, t + 0.1],
                    [z - 0.4, z + 0.4],
                );
            }
        }
        "recessed cabinet door tool" | "recessed cabinet door for 30\"" => {
            ring_frame(
                m,
                "door",
                [-a - 0.75, a + 0.75],
                [-0.75, h + 0.75],
                0.75,
                [0., 2.75],
            );
        }
        "rabs inset cab door" => {
            ring_frame(
                m,
                "door",
                [-a - 1.6, a + 1.6],
                [-1.6, h + 1.6],
                1.5,
                [0., t],
            );
        }
        "front doors" => {
            let x = d.w + 0.2;
            m.place(at(x, 0., 0.), 0., |m| draw_door(m, d));
            for x in [a - 1.2, a + 1.4] {
                m.rod("metal", at(x, t + 1., h - 9.), at(x, t + 1., h - 3.), 0.2);
                for z in [h - 8., h - 4.] {
                    m.rod("metal", at(x, t - 0.05, z), at(x, t + 1., z), 0.17);
                }
            }
        }
        // The two public records share a name, so one leaf is hinged on
        // each side and the knob moves with it.
        "farm sink cabinet door panel" => {
            let x = if second { -a + 1.25 } else { a - 1.25 };
            knob(
                m,
                "metal",
                x,
                h - 2.5,
                &[
                    [0.3, t - 0.02],
                    [0.25, t + 0.5],
                    [0.6, t + 0.8],
                    [0.4, t + 1.1],
                ],
                12,
            );
        }
        "rabs 3 panel drawer" if second => {
            for x in [-a * 0.55, a * 0.55] {
                m.rod(
                    "metal",
                    at(x - 2.5, t + 1., h * 0.5),
                    at(x + 2.5, t + 1., h * 0.5),
                    0.2,
                );
                for s in [-2., 2.] {
                    m.rod(
                        "metal",
                        at(x + s, t * 0.4, h * 0.5),
                        at(x + s, t + 1., h * 0.5),
                        0.17,
                    );
                }
            }
        }
        _ => {}
    }
}
/// The second of two records with exactly the same public label.
fn twin(row: Row) -> bool {
    [
        "f23e4dca", "d38742f1", "d065015a", "6164bce4", "c139b4b7", "f86d31ed", "837a36a3",
    ]
    .iter()
    .any(|k| row.uuid.starts_with(k))
}
fn styled_door(c: &mut Catalog<'_>, row: Row, n: &str, d: Door) {
    let wall = n.contains("wainscot") || n.contains("feature panel") || n.contains("slat wall");
    let note = "Original profile with typical rail sizes. Placed as an object, it does not restyle a cabinet";
    let it = entry(
        row,
        if wall { PANELS } else { DOORS },
        note,
        25. + d.w * d.h * 0.18,
    );
    let it = if wall { it.wall(0.) } else { it };
    let second = twin(row);
    put(c, it, &[("door", d.finish), ("panel", d.finish)], |m| {
        draw_door(m, &d);
        door_detail(m, n, &d, second);
    });
}

// Fireplace doors and builder parts

fn log_set(m: &mut Mesh, w: f64, y: f64, z: f64) {
    for (i, (dy, dz, k)) in [(-2.2, 1.6, 0.42), (2.2, 1.5, 0.4), (0., 4., 0.36)]
        .into_iter()
        .enumerate()
    {
        let tip = if i == 1 { -0.8 } else { 0.8 };
        m.rod(
            "logs",
            at(-w * k, y + dy, z + dz),
            at(w * k, y + dy + tip, z + dz + 0.3),
            1.5,
        );
    }
}
fn firebox(m: &mut Mesh, w: f64, h: f64, d: f64, front: bool) {
    let a = w * 0.5;
    m.block("firebox", [-a, a], [0., 1.], [0., h]);
    m.block("firebox", [-a, a], [1., d], [0., 1.]);
    m.block("firebox", [-a, a], [1., d], [h - 1., h]);
    for s in [-1., 1.] {
        let q = [
            [s * a, 1.],
            [s * a, d],
            [s * (a - 1.), d],
            [s * (a - 3.5), 1.],
        ];
        m.prism("firebox", &q, 1., h - 1.);
    }
    for i in 0..7 {
        let x = lerp(-w * 0.3, w * 0.3, i as f64 / 6.);
        m.block("grate", [x - 0.3, x + 0.3], [d * 0.3, d * 0.8], [2.4, 3.]);
    }
    for y in [d * 0.35, d * 0.75] {
        m.block(
            "grate",
            [-w * 0.32, w * 0.32],
            [y - 0.3, y + 0.3],
            [1., 2.5],
        );
    }
    log_set(m, w * 0.75, d * 0.55, 3.);
    if front {
        ring_frame(
            m,
            "trim",
            [-a - 1.5, a + 1.5],
            [-1.5, h + 1.5],
            1.5,
            [d - 0.5, d + 0.5],
        );
    }
}
fn fireplace_part(c: &mut Catalog<'_>, row: Row, n: &str) {
    let f = row.folder;
    let note = "Decorative panel with a typical size. It has no fire rating and does not burn";
    if f.contains("Face Panels") {
        let recessed = f.contains("Recessed For Center");
        let d = face_style(n).unwrap_or_else(|| missing(row));
        // The center section is wide and the side panels are narrow.
        let d = if recessed {
            Door {
                w: 36.,
                h: 30.,
                ..d
            }
        } else {
            d
        };
        let it = entry(row, FIRE_DOORS, note, if recessed { 180. } else { 120. });
        return put(c, it, &[("door", d.finish), ("panel", d.finish)], |m| {
            draw_door(m, &d);
            door_detail(m, n, &d, false);
            if recessed {
                let e = if n == "inset wellington door" {
                    1.5
                } else {
                    0.
                };
                let a = d.w * 0.5 + e;
                ring_frame(
                    m,
                    "door",
                    [-a - 0.75, a + 0.75],
                    [-e - 0.75, d.h + e + 0.75],
                    0.75,
                    [0., 2.75],
                );
            }
        });
    }
    let glass = Door {
        w: 16.,
        h: 28.,
        side: 1.25,
        rail: 1.25,
        fill: Fill::Glass,
        finish: "metal-black",
        ..DOOR
    };
    let door = match n {
        "cathedral half arch mullion door" => Some(Door {
            top: Top::Cathedral,
            cols: 2,
            rows: 3,
            ..glass
        }),
        "half arch left mullion door" => Some(Door {
            top: Top::HalfLeft,
            cols: 2,
            rows: 3,
            ..glass
        }),
        "keyhole mullion door" => Some(Door {
            top: Top::Keyhole,
            cols: 2,
            rows: 2,
            ..glass
        }),
        "daoust gold cross door" => Some(Door {
            w: 16.,
            h: 28.,
            fill: Fill::Cross,
            side: 1.25,
            rail: 1.25,
            finish: "metal-black",
            ..DOOR
        }),
        "studded door" => Some(Door {
            side: 2.,
            rail: 2.,
            ..glass
        }),
        "fireplace door-1" => Some(glass),
        "fireplace door-2" => Some(Door { rows: 3, ..glass }),
        "fireplace door-3" => Some(Door {
            cols: 2,
            rows: 4,
            ..glass
        }),
        "fireplace door-4" => Some(Door {
            top: Top::Arch,
            side: 1.75,
            ..glass
        }),
        "fireplace glass door for linear" => Some(Door {
            w: 48.,
            h: 16.,
            side: 0.75,
            rail: 0.75,
            ..glass
        }),
        _ => None,
    };
    if let Some(d) = door {
        let it = entry(row, FIRE_DOORS, note, 160. + d.w * 4.);
        return put(c, it, &[("door", d.finish), ("panel", d.finish)], |m| {
            draw_door(m, &d);
            let a = d.w * 0.5;
            if n == "studded door" {
                for x in [-a + 1., a - 1.] {
                    for z in spread(1.5, d.h - 1.5, 3.) {
                        knob(
                            m,
                            "accent",
                            x,
                            z,
                            &[[0.4, d.t - 0.02], [0.25, d.t + 0.2]],
                            8,
                        );
                    }
                }
            }
            if n != "fireplace glass door for linear" {
                m.rod(
                    "accent",
                    at(a - 0.6, d.t + 0.9, 11.),
                    at(a - 0.6, d.t + 0.9, 17.),
                    0.25,
                );
                for z in [11.5, 16.5] {
                    m.rod(
                        "accent",
                        at(a - 0.6, d.t - 0.05, z),
                        at(a - 0.6, d.t + 0.9, z),
                        0.18,
                    );
                }
            }
        });
    }
    let it = entry(row, FIRE_DOORS, note, 90.);
    put(c, it, &[], |m| match n {
        "1. fireplace lower and upper frame rail" => {
            m.block("trim", [-18., 18.], [0., 0.75], [0., 3.]);
            m.block("trim", [-18., 18.], [0.7, 1.1], [0.3, 0.8]);
            m.block("trim", [-18., 18.], [0.7, 1.1], [2.2, 2.7]);
        }
        "1. fireplace lower and upper frame stile" => {
            m.block("trim", [-1.5, 1.5], [0., 0.75], [0., 30.]);
            for x in [-1.2, 0.7] {
                m.block("trim", [x, x + 0.5], [0.7, 1.1], [0., 30.]);
            }
        }
        "fireplace front toe left" | "fireplace front toe right" => {
            let s = if n.ends_with("left") { -1. } else { 1. };
            m.block("mantel", [-9., 9.], [0., 0.75], [0., 4.]);
            let (a, b) = (s * 9., s * 8.25);
            m.block("mantel", span(a, b), [0.7, 6.], [0., 4.]);
        }
        "rabs ogee fireplace base-left" | "rabs ogee fireplace base-right" => {
            let s = if n.ends_with("left") { -1. } else { 1. };
            let q = [
                [0., 0.],
                [1.25, 0.],
                [1.25, 3.5],
                [1., 4.],
                [1.1, 4.5],
                [0.75, 5.2],
                [0.35, 5.6],
                [0.35, 6.],
                [0., 6.],
            ];
            m.run("mantel", &q, -9., 9.);
            // The return ends in a mitered block at the outer corner.
            let (a, b) = (s * 9., s * 10.25);
            m.block("mantel", span(a, b), [-5., 1.25], [0., 3.5]);
            m.block("mantel", span(a, s * 9.35), [-5., 0.35], [3.45, 6.]);
        }
        "rabs fireplace recessed door frames 3 inch inset" => {
            ring_frame(m, "mantel", [-19., 19.], [0., 32.], 1., [0., 3.]);
            ring_frame(m, "mantel", [-21., 21.], [-2., 34.], 2.2, [2.6, 3.4]);
        }
        "divider" => m.block("mantel", [-1.5, 1.5], [0., 0.75], [0., 30.]),
        "divider-recessed 2 inches" => {
            m.block("mantel", [-1.5, 1.5], [0., 0.75], [0., 30.]);
            for x in [-1.5, 0.9] {
                m.block("mantel", [x, x + 0.6], [0.7, 2.75], [0., 30.]);
            }
        }
        "fireplace divider 2 color" => {
            m.block("mantel", [-1.5, 1.5], [0., 0.75], [0., 30.]);
            m.block("trim", [-0.75, 0.75], [0.7, 1.1], [0., 30.]);
        }
        "flat face component(replaces door panel)" => {
            m.block("mantel", [-9., 9.], [0., 0.75], [0., 30.])
        }
        "flat face component(replaces door panel)-recessed" => {
            m.block("mantel", [-9., 9.], [0., 0.75], [0., 30.]);
            ring_frame(m, "mantel", [-9.75, 9.75], [-0.75, 30.75], 0.75, [0., 2.75]);
        }
        "2-rabs firebox)cabinet drawer)(for rear of cabinet)" => firebox(m, 34., 26., 14., false),
        "rabs firebox(cabinet drawer)(for front of cabinet)" => firebox(m, 34., 26., 18., true),
        _ => missing(row),
    });
}

// Shoes

fn curve(q: &[P2], t: f64) -> f64 {
    let i = q
        .windows(2)
        .position(|w| t <= w[1][0])
        .unwrap_or(q.len() - 2);
    let (a, b) = (q[i], q[i + 1]);
    lerp(a[1], b[1], ((t - a[0]) / (b[0] - a[0])).clamp(0., 1.))
}
/// One shoe with its heel at the wall. `heel` lifts the back of the foot.
fn shoe(m: &mut Mesh, kind: &str, heel: f64) {
    let slim = kind == "heels" || kind == "flats";
    let (l, k) = if slim { (9.75, 0.82) } else { (11.5, 1.) };
    let width = |t: f64| {
        let toe = if slim { 0.25 } else { 0.8 };
        k * curve(
            &[
                [0., 0.85],
                [0.1, 1.2],
                [0.35, 1.15],
                [0.65, 1.7],
                [0.85, 1.35],
                [1., toe],
            ],
            t,
        )
    };
    let rise = |t: f64| {
        let s = ((t - 0.15) / 0.5).clamp(0., 1.);
        heel * (1. - s * s * (3. - 2. * s))
    };
    let top = |t: f64| match kind {
        "sneakers" => curve(
            &[[0., 3.8], [0.4, 3.5], [0.7, 2.3], [0.9, 1.9], [1., 1.1]],
            t,
        ),
        "heels" => curve(
            &[
                [0., 2.2],
                [0.2, 1.7],
                [0.5, 0.9],
                [0.65, 1.2],
                [0.9, 1.],
                [1., 0.5],
            ],
            t,
        ),
        "flats" => curve(
            &[
                [0., 2.],
                [0.2, 1.6],
                [0.5, 1.],
                [0.65, 1.3],
                [0.9, 1.1],
                [1., 0.6],
            ],
            t,
        ),
        _ => curve(
            &[[0., 3.2], [0.4, 3.1], [0.65, 2.1], [0.9, 1.5], [1., 0.8]],
            t,
        ),
    };
    let base = match kind {
        "sneakers" => 0.9,
        "heels" => 0.15,
        "flats" => 0.3,
        _ => 0.35,
    };
    let steps = [0., 0.1, 0.25, 0.4, 0.55, 0.65, 0.85, 1.];
    let sole: Vec<Vec<P3>> = steps
        .iter()
        .map(|&t| {
            let (w, z, y) = (width(t) + 0.12, rise(t), t * l);
            vec![[-w, y, z], [w, y, z], [w, y, z + base], [-w, y, z + base]]
        })
        .collect();
    m.loft("sole", &sole, false);
    let body: Vec<Vec<P3>> = steps
        .iter()
        .map(|&t| {
            let (w, y) = (width(t), lerp(0.08, l - 0.12, t));
            let (a, b) = (rise(t) + base - 0.04, rise(t) + base + top(t));
            let s = lerp(a, b, 0.6);
            vec![
                [-w, y, a],
                [w, y, a],
                [w, y, s],
                [w * 0.6, y, b],
                [-w * 0.6, y, b],
                [-w, y, s],
            ]
        })
        .collect();
    m.loft("upper", &body, false);
    if kind == "boots" {
        let ring = |r: f64, s: f64, y: f64, z: f64| -> Vec<P3> {
            circle(0., 0., 1., 12)
                .iter()
                .map(|p| [p[0] * r, y + p[1] * s, z])
                .collect()
        };
        let rings = [
            ring(1.35, 2.1, 2.5, 2.),
            ring(1.4, 1.9, 2.4, 6.),
            ring(1.9, 2.2, 2.4, 11.),
            ring(1.95, 2.25, 2.4, 14.),
        ];
        m.loft("upper", &rings, false);
        m.loft(
            "lining",
            &[ring(1.7, 2., 2.4, 13.9), ring(1.7, 2., 2.4, 14.05)],
            false,
        );
        m.block("stripe", [1.75, 2.02], [1.9, 2.9], [12.6, 14.4]);
    } else {
        // The dark opening follows the top line around the ankle.
        let end = if slim { 0.55 } else { 0.36 };
        let open: Vec<Vec<P3>> = (0..=4)
            .map(|i| {
                let t = lerp(0.05, end, i as f64 / 4.);
                let w = width(t) * if i % 4 == 0 { 0.3 } else { 0.5 };
                let z = rise(t) + base + top(t);
                let y = lerp(0.08, l - 0.12, t);
                vec![
                    [-w, y, z - 0.2],
                    [w, y, z - 0.2],
                    [w, y, z + 0.05],
                    [-w, y, z + 0.05],
                ]
            })
            .collect();
        m.loft("lining", &open, false);
    }
    if kind == "heels" {
        let q = |r: f64, y: f64, z: f64| lift(&circle(0., y, r, 8), z);
        m.loft(
            "sole",
            &[
                q(0.22, 0.75, 0.),
                q(0.25, 0.8, heel * 0.5),
                q(0.75, 1., heel + 0.1),
            ],
            false,
        );
    } else if kind == "dress" || kind == "boots" {
        // The heel block lifts the sole without changing its level bottom.
        m.block("sole", [-1.15 * k, 1.15 * k], [0.1, 2.9], [-0.7, 0.05]);
        m.block(
            "sole",
            [-1.4 * k, 1.4 * k],
            [l * 0.6, l * 0.88],
            [-0.7, 0.05],
        );
    }
    if kind == "dress" || kind == "sneakers" {
        for i in 0..4 {
            let t = 0.4 + i as f64 * 0.07;
            let (y, z) = (lerp(0.08, l - 0.12, t), base + top(t));
            m.block(
                "lace",
                [-0.65, 0.65],
                [y - 0.09, y + 0.09],
                [z - 0.1, z + 0.1],
            );
        }
    }
    if kind == "sneakers" {
        for s in [-1., 1.] {
            for y in [4., 5.1, 6.2] {
                let x = s * (width(y / l) + 0.02);
                m.block(
                    "stripe",
                    [x - 0.08, x + 0.08],
                    [y - 0.25, y + 0.25],
                    [1.1, 2.6],
                );
            }
        }
    }
    if kind == "flats" {
        let y = l * 0.68;
        m.block(
            "stripe",
            [-0.5, 0.5],
            [y - 0.15, y + 0.15],
            [base + 1.15, base + 1.4],
        );
    }
}
fn shoes(c: &mut Catalog<'_>, row: Row, n: &str) {
    let kind = if n.starts_with("boots") {
        "boots"
    } else if n.starts_with("high heels") {
        "heels"
    } else if n.starts_with("flats") {
        "flats"
    } else if n.starts_with("sneakers") {
        "sneakers"
    } else {
        "dress"
    };
    let has = |s: &str| n.contains(s);
    let black = ("leather-black", "leather-gray");
    let (upper, stripe) = if has("green and orange") {
        ("paint-forest", "flower-orange")
    } else if has("grey and white") {
        ("leather-gray", "leather-white")
    } else if has("lime and yellow") {
        ("foliage-light", "flower-yellow")
    } else if has("red and black") {
        ("furn-car-paint-red", "leather-black")
    } else if has("white and red") {
        ("leather-white", "furn-car-paint-red")
    } else if has("lipstick red") {
        ("furn-car-paint-red", "metal-gold")
    } else if has("light grey") {
        ("paint-gray", "leather-white")
    } else if has("dark grey") {
        ("paint-charcoal", "leather-gray")
    } else if has("grey") {
        ("leather-gray", "paint-light-gray")
    } else if has("charcoal") {
        ("paint-ext-charcoal", "leather-gray")
    } else if has("brown") {
        ("leather-brown", "metal-brass")
    } else if has("olive") {
        ("paint-olive", "metal-brass")
    } else if has("orange") {
        ("flower-orange", "leather-white")
    } else if has("slate") {
        ("paint-slate", "leather-white")
    } else if has("white") {
        ("leather-white", "leather-gray")
    } else if has("lime") {
        ("foliage-light", "leather-white")
    } else if has("yellow") {
        ("flower-yellow", "leather-black")
    } else if has("gold") {
        ("metal-gold", "metal-gold")
    } else if has("teal") {
        ("paint-teal", "metal-gold")
    } else if has("pink") {
        ("flower-pink", "leather-white")
    } else if has("tan") {
        ("leather-tan", "metal-brass")
    } else if has("red") {
        ("paint-red", "metal-brass")
    } else {
        black
    };
    // Nine public records are all called High Heels. Heel height and finish
    // give each a real, documented difference.
    let plain = [
        ("01a915d9", 2.5, "leather-black"),
        ("1aec2c04", 2.75, "leather-white"),
        ("56bfc12b", 3., "leather-tan"),
        ("6c57a0fa", 3.25, "paint-red"),
        ("afa370fb", 3.5, "paint-navy"),
        ("bc26b9e8", 3.75, "metal-gold"),
        ("c0242438", 4., "paint-burgundy"),
        ("cc8a0ad1", 4.25, "paint-teal"),
        ("e2f6df0b", 4.5, "leather-gray"),
    ];
    let own = plain.iter().find(|p| row.uuid.starts_with(p.0));
    let upper = own.map_or(upper, |p| p.2);
    let heel = if kind == "heels" {
        own.map_or(3.5, |p| p.1)
    } else {
        0.
    };
    let angled = row.folder.contains("Angled");
    let note = if own.is_some() {
        format!("Pair with a {heel} inch heel. Heel and color chosen here since the public label gives neither")
    } else if angled {
        "Pair pitched 20 degrees for an angled shelf. Shelf not included, simplified detail"
            .to_string()
    } else {
        "Pair for a flat shelf. Simplified detail, colors share one shape".to_string()
    };
    // Shoes 1-9" states its overall width.
    let gap = if n.starts_with("shoes 1-9") {
        4.5 - 1.82
    } else {
        2.15
    };
    let it = entry(row, SHOES, &note, 90.);
    let lace = if upper == "leather-white" {
        "fabric-gray"
    } else {
        "fabric-white"
    };
    let sole = if kind == "sneakers" {
        "plastic-white"
    } else {
        "rubber-black"
    };
    let paint = [
        ("upper", upper),
        ("stripe", stripe),
        ("lace", lace),
        ("sole", sole),
    ];
    put(c, it, &paint, |m| {
        m.tilt(at(0., 0., 0.), if angled { PI / 9. } else { 0. }, |m| {
            for x in [-gap, gap] {
                m.place(at(x, 0., 0.), 0., |m| shoe(m, kind, heel));
            }
        });
    });
}

// Clothing and closet rods

const CLOTHS: [&str; 4] = ["cloth1", "cloth2", "cloth3", "cloth4"];

/// A garment on a hanger seen edge-on, hung from a rod at the origin.
fn garment(m: &mut Mesh, slot: &'static str, kind: &str, x: f64, drop: f64) {
    let t = if kind == "coat" { 1.1 } else { 0.65 };
    let q: Vec<P2> = match kind {
        "pants" => vec![[-6., -4.], [6., -4.], [5.5, -drop], [-5.5, -drop]],
        "dress" => vec![
            [-1.5, -3.],
            [-6.5, -4.5],
            [-6.2, -8.],
            [-4.8, -9.],
            [-4., -16.],
            [-8., -drop],
            [8., -drop],
            [4., -16.],
            [4.8, -9.],
            [6.2, -8.],
            [6.5, -4.5],
            [1.5, -3.],
        ],
        _ => {
            let cuff = -(drop * 0.8);
            vec![
                [-1.5, -3.],
                [-7.5, -4.8],
                [-9., cuff],
                [-7., cuff],
                [-6.3, -11.],
                [-6.5, -drop],
                [6.5, -drop],
                [6.3, -11.],
                [7., cuff],
                [9., cuff],
                [7.5, -4.8],
                [1.5, -3.],
            ]
        }
    };
    m.run(slot, &q, x - t, x + t);
    m.tube(
        "metal",
        &[
            at(x, 0., -3.2),
            at(x, 0., -1.8),
            at(x, 0.9, -0.6),
            at(x, 0.6, 0.6),
            at(x, -0.5, 0.75),
        ],
        0.1,
        5,
    );
    if kind == "pants" {
        let bar = [at(x, -6.5, -3.8), at(x, 0., -2.8), at(x, 6.5, -3.8)];
        m.tube("wood", &bar, 0.25, 6);
    }
}
fn rod_end(m: &mut Mesh, x: f64, z: f64) {
    let s = x.signum();
    m.disc("metal", at(x - s * 0.35, 11., z), at(x, 11., z), 1.3);
}
fn closet_rods(c: &mut Catalog<'_>, row: Row, n: &str) {
    let hanging = n.contains("hanging");
    if !hanging {
        let it = entry(
            row,
            CLOSET,
            "Round rod with end cups. The rod center is 11 inches from the wall",
            35.,
        );
        return put(c, it, &[], |m| {
            // Interior widths and the 9 3/8 inch height come from the name.
            let fit = if n.contains("24\" interior") {
                24.
            } else {
                18.
            };
            if n.starts_with("closet rod") {
                let a = fit * 0.5;
                m.rod("metal", at(-a, 11., 8.), at(a, 11., 8.), 0.55);
                for s in [-1., 1.] {
                    rod_end(m, s * a, 8.);
                    let x = [s * a, s * (a - 0.15)];
                    m.block("metal", span(x[0], x[1]), [10., 12.], [6.7, 9.375]);
                }
                return;
            }
            let a = 12.;
            let hang = |m: &mut Mesh, x: f64| {
                m.block("metal", [x - 0.5, x + 0.5], [10.4, 11.6], [2., 2.15]);
                m.block("metal", [x - 0.4, x + 0.4], [11.5, 11.65], [-0.6, 2.1]);
                m.block("metal", [x - 0.4, x + 0.4], [10.5, 11.6], [-0.75, -0.55]);
            };
            if n.contains("corner") {
                let s = if n.contains("left") || !n.contains("right") {
                    -1.
                } else {
                    1.
                };
                let path = [
                    at(-s * a, 11., 0.),
                    at(s * (a - 11.), 11., 0.),
                    at(s * (a - 11.), 24., 0.),
                ];
                m.tube("metal", &bend(&path, 3.), 0.55, 10);
                rod_end(m, -s * a, 0.);
                hang(m, 0.);
                m.disc(
                    "metal",
                    at(s * (a - 11.), 23.65, 0.),
                    at(s * (a - 11.), 24., 0.),
                    1.3,
                );
            } else {
                m.rod("metal", at(-a, 11., 0.), at(a, 11., 0.), 0.55);
                if n.starts_with("rod-end") {
                    rod_end(m, -a, 0.);
                    rod_end(m, a, 0.);
                } else if n.starts_with("rod-open to end") {
                    rod_end(m, a, 0.);
                    hang(m, -a + 2.);
                } else {
                    hang(m, -a + 2.);
                    hang(m, a - 2.);
                }
            }
        });
    }
    let built = n.starts_with("built-in");
    let (kinds, count, drop, colors): (&[&str], usize, f64, [&'static str; 4]) =
        if n.contains("coats") {
            (
                &["coat"],
                7,
                44.,
                [
                    "fabric-charcoal",
                    "fabric-tweed",
                    "leather-brown",
                    "fabric-navy",
                ],
            )
        } else if n.contains("dresses") {
            (
                &["dress"],
                9,
                50.,
                [
                    "fabric-blush",
                    "velvet-green",
                    "fabric-navy",
                    "fabric-cream",
                ],
            )
        } else if n.contains("clothes-1") {
            (
                &["shirt"],
                12,
                30.,
                [
                    "fabric-white",
                    "fabric-chambray",
                    "fabric-blue",
                    "fabric-gray",
                ],
            )
        } else if n.contains("clothes-2") {
            (
                &["pants"],
                11,
                27.,
                [
                    "fabric-navy",
                    "fabric-beige",
                    "fabric-charcoal",
                    "fabric-gray",
                ],
            )
        } else if n.contains("clothes-3") {
            (
                &["shirt", "pants"],
                11,
                29.,
                ["fabric-red", "fabric-navy", "fabric-linen", "fabric-green"],
            )
        } else {
            (
                &["shirt", "shirt", "coat"],
                9,
                33.,
                [
                    "fabric-mustard",
                    "fabric-teal",
                    "fabric-cream",
                    "fabric-charcoal",
                ],
            )
        };
    let note = if built {
        "Clothing with a rod and side cleats for a 24 inch cabinet. Simplified garments"
    } else {
        "Clothing with a shelf-hung rod for a 24 inch bay. Simplified garments"
    };
    let it = entry(row, GARMENTS, note, 250.);
    let paint: Vec<Paint> = CLOTHS.iter().copied().zip(colors).collect();
    put(c, it, &paint, |m| {
        let z = drop + 1.;
        let a = if built { 11.25 } else { 12. };
        m.rod("metal", at(-a, 11., z), at(a, 11., z), 0.55);
        for s in [-1., 1.] {
            if built {
                rod_end(m, s * a, z);
                let x = [s * a, s * (a - 0.3)];
                m.block("wood", span(x[0], x[1]), [2., 20.], [z - 1.6, z + 1.6]);
            } else {
                let x = s * (a - 0.8);
                m.block("metal", [x - 0.3, x + 0.3], [11.4, 11.7], [z, z + 2.4]);
                m.block("metal", [x - 0.6, x + 0.6], [10., 12.], [z + 2.3, z + 2.5]);
            }
        }
        for i in 0..count {
            let x = lerp(-a + 1.8, a - 1.8, i as f64 / (count - 1) as f64);
            let kind = kinds[i % kinds.len()];
            let hem = drop - [0., 2.5, 1., 3.5][i % 4];
            m.place(at(0., 11., z), 0., |m| {
                garment(m, CLOTHS[i * 3 % 4], kind, x, hem)
            });
        }
    });
}

// Shelf goods. Each prop stands on z = 0 at the given place.

fn books(m: &mut Mesh, x: P2, tall: f64, seed: usize) {
    let mut p = x[0];
    for i in 0.. {
        let w = 0.8 + vary(seed + i) * 0.9;
        if p + w > x[1] {
            break;
        }
        let h = tall * (0.76 + vary(seed + i + 40) * 0.24);
        let d = 5.8 + vary(seed + i + 80) * 1.4;
        let slot = ["book1", "book2", "book3", "book4"][(seed + i * 3 + i / 4) % 4];
        m.block(slot, [p, p + w - 0.04], [2.5, 2.5 + d], [0., h]);
        m.block(
            "pages",
            [p + 0.1, p + w - 0.14],
            [2.4, 2.4 + d - 0.1],
            [0.1, h + 0.02],
        );
        p += w;
    }
}
fn flat_books(m: &mut Mesh, x: f64, count: usize) {
    for i in 0..count {
        let (z, k) = (i as f64 * 1.1, i as f64 * 0.35);
        let slot = ["book3", "book1", "book4", "book2"][i % 4];
        m.block(slot, [x - 4. + k, x + 4. - k], [3., 9. - k], [z, z + 1.08]);
        m.block(
            "pages",
            [x - 3.9 + k, x + 4.03 - k],
            [3.1, 8.9 - k],
            [z + 0.12, z + 0.96],
        );
    }
}
fn picture(m: &mut Mesh, x: f64, w: f64, h: f64) {
    m.tilt(at(x, 3., 0.), -0.14, |m| {
        ring_frame(m, "frame", [-w * 0.5, w * 0.5], [0., h], 0.7, [0., 0.7]);
        m.block(
            "art",
            [-w * 0.5 + 0.6, w * 0.5 - 0.6],
            [0.1, 0.35],
            [0.6, h - 0.6],
        );
    });
}
fn bottle(m: &mut Mesh, slot: &'static str, x: f64, y: f64, h: f64, r: f64) {
    let q = [
        [r * 0.9, 0.],
        [r, h * 0.04],
        [r, h * 0.58],
        [r * 0.34, h * 0.76],
        [r * 0.34, h * 0.94],
    ];
    spun(m, slot, at(x, y, 0.), &q, 12);
    cylinder(m, "label", at(x, y, h * 0.18), h * 0.28, r * 1.03);
    cylinder(m, "dark", at(x, y, h * 0.93), h * 0.07, r * 0.4);
}
fn jar(m: &mut Mesh, slot: &'static str, x: f64, y: f64, h: f64, r: f64) {
    cylinder(m, slot, at(x, y, 0.15), h * 0.7, r * 0.9);
    cylinder(m, "glass", at(x, y, 0.), h * 0.88, r);
    cylinder(m, "wood", at(x, y, h * 0.87), h * 0.13, r * 1.02);
}
fn vase(m: &mut Mesh, slot: &'static str, x: f64, y: f64, h: f64, r: f64, kind: usize) {
    let q: Vec<P2> = match kind % 3 {
        0 => vec![
            [0.5, 0.],
            [0.9, 0.2],
            [1., 0.45],
            [0.6, 0.75],
            [0.32, 0.86],
            [0.48, 1.],
            [0.36, 1.],
            [0.2, 0.86],
            [0., 0.8],
        ],
        1 => vec![
            [0.6, 0.],
            [0.68, 0.3],
            [0.85, 0.7],
            [1., 1.],
            [0.86, 1.],
            [0.55, 0.3],
            [0., 0.25],
        ],
        _ => vec![
            [0.45, 0.],
            [1., 0.3],
            [0.9, 0.5],
            [0.25, 0.65],
            [0.22, 0.95],
            [0.3, 1.],
            [0.18, 1.],
            [0.14, 0.7],
            [0., 0.6],
        ],
    };
    let q: Vec<P2> = q.iter().map(|p| [p[0] * r, p[1] * h]).collect();
    spun(m, slot, at(x, y, 0.), &q, 14);
}
fn pot(m: &mut Mesh, slot: &'static str, x: f64, y: f64, h: f64, r: f64) {
    let q = [
        [r * 0.7, 0.],
        [r, h],
        [r * 0.86, h],
        [r * 0.8, h * 0.8],
        [0., h * 0.8],
    ];
    spun(m, slot, at(x, y, 0.), &q, 12);
    cylinder(m, "soil", at(x, y, h * 0.78), h * 0.08, r * 0.8);
}
/// Leaves around a pot. Kinds are bushy, trailing ivy, upright and cactus.
fn plant(m: &mut Mesh, kind: &str, x: f64, y: f64, h: f64, r: f64, slot: &'static str) {
    let p = h * 0.34;
    pot(m, slot, x, y, p, r * 0.5);
    match kind {
        "cactus" => {
            let q = [[0.3, 0.], [0.42, 0.2], [0.4, 0.75], [0.25, 0.94], [0., 1.]]
                .map(|v| [v[0] * r * 0.7, v[1] * h * 0.68]);
            spun(m, "leaf", at(x, y, p * 0.8), &q, 10);
            for s in [-1., 1.] {
                let z = h * if s < 0. { 0.55 } else { 0.65 };
                let arm = [
                    at(x, y, z),
                    at(x + s * r * 0.62, y, z),
                    at(x + s * r * 0.62, y, z + h * 0.2),
                ];
                m.tube("leaf", &bend(&arm, 0.6), r * 0.15, 8);
            }
        }
        "tiger" => {
            for i in 0..11 {
                let a = i as f64 * 2.4;
                let (s, k) = a.sin_cos();
                let lean = r * (0.18 + 0.32 * vary(i));
                let tip = at(
                    x + k * lean * 1.4,
                    y + s * lean,
                    h * (0.72 + 0.28 * vary(i + 9)),
                );
                blade(
                    m,
                    "leaf",
                    at(x + k * r * 0.2, y + s * r * 0.2, p * 0.75),
                    tip,
                    r * 0.32,
                );
            }
        }
        _ => {
            let trailing = kind == "ivy";
            for i in 0..if trailing { 34 } else { 22 } {
                let a = i as f64 * 2.4;
                let (s, k) = a.sin_cos();
                let u = (i as f64 + 1.) / if trailing { 34. } else { 22. };
                let from = r * if trailing { 0.1 + 0.6 * u } else { 0.08 };
                let to = r * if trailing {
                    0.35 + 0.65 * u
                } else {
                    0.45 + 0.55 * u
                };
                // Ivy falls outside the pot, a bush opens upward.
                let z = if trailing {
                    lerp(h * 0.95, h * 0.12, u * u)
                } else {
                    lerp(h, h * 0.5, u)
                };
                let start = if trailing { z + h * 0.06 } else { p * 0.8 };
                blade(
                    m,
                    "leaf",
                    at(x + k * from, y + s * from, start),
                    at(x + k * to, y + s * to, z),
                    r * 0.26,
                );
            }
        }
    }
}
fn bowl(m: &mut Mesh, slot: &'static str, p: P3, r: f64, h: f64) {
    let q = [
        [r * 0.45, 0.],
        [r * 0.85, h * 0.45],
        [r, h],
        [r * 0.93, h],
        [r * 0.75, h * 0.5],
        [0., h * 0.15],
    ];
    spun(m, slot, p, &q, 16);
}
fn dish(m: &mut Mesh, p: P3, r: f64) {
    let q = [
        [r * 0.6, 0.],
        [r, 0.45],
        [r, 0.55],
        [r * 0.6, 0.15],
        [0., 0.15],
    ];
    spun(m, "ceramic", p, &q, 16);
}
fn tumbler(m: &mut Mesh, x: f64, y: f64, h: f64, r: f64) {
    let q = [
        [r * 0.8, 0.],
        [r, h],
        [r * 0.93, h],
        [r * 0.73, 0.35],
        [0., 0.35],
    ];
    spun(m, "glass", at(x, y, 0.), &q, 12);
}
fn stemware(m: &mut Mesh, x: f64, y: f64, h: f64, r: f64, martini: bool) {
    let foot = [[r * 0.75, 0.], [r * 0.75, 0.1], [0.13, 0.3]];
    let cup: Vec<P2> = if martini {
        vec![[0.13, h * 0.58], [r, h], [r * 0.95, h], [0., h * 0.62]]
    } else {
        vec![
            [0.13, h * 0.46],
            [r * 0.75, h * 0.56],
            [r, h * 0.72],
            [r * 0.78, h],
            [r * 0.72, h],
            [r * 0.92, h * 0.72],
            [r * 0.68, h * 0.58],
            [0., h * 0.5],
        ]
    };
    let q: Vec<P2> = foot.into_iter().chain(cup).collect();
    spun(m, "glass", at(x, y, 0.), &q, 12);
}
fn mug(m: &mut Mesh, slot: &'static str, x: f64, y: f64) {
    let q = [
        [1.45, 0.],
        [1.6, 0.2],
        [1.6, 3.6],
        [1.42, 3.6],
        [1.38, 0.4],
        [0., 0.4],
    ];
    spun(m, slot, at(x, y, 0.), &q, 12);
    let path = [
        at(x + 1.5, y, 3.),
        at(x + 2.5, y, 2.7),
        at(x + 2.5, y, 1.2),
        at(x + 1.5, y, 0.8),
    ];
    m.tube(slot, &path, 0.2, 6);
}
fn basket(m: &mut Mesh, x: P2, y: P2, h: f64) {
    bin(m, "wicker", x, y, h, 0.6, 0.35);
    for i in 1..5 {
        let z = h * i as f64 / 5.;
        let e = 0.6 * (1. - i as f64 / 5.) - 0.12;
        band(
            m,
            "wicker",
            [x[0] + e, x[1] - e],
            [y[0] + e, y[1] - e],
            [z - h * 0.07, z + h * 0.03],
            0.3,
        );
    }
    band(
        m,
        "wicker",
        [x[0] - 0.2, x[1] + 0.2],
        [y[0] - 0.2, y[1] + 0.2],
        [h - 0.5, h + 0.2],
        0.65,
    );
}
/// A stack of folded clothing or towels.
fn folded(m: &mut Mesh, x: P2, y: P2, z: f64, count: usize, thick: f64, first: usize) {
    for i in 0..count {
        let e = vary(first * 17 + i) * 0.35;
        let a = z + i as f64 * thick;
        let slot = CLOTHS[(first + i) % 4];
        pad(
            m,
            slot,
            [x[0] + e, x[1] - 0.35 + e],
            [y[0], y[1] - e],
            [a, a + thick * 0.97],
            0.6,
        );
    }
}
fn towels(m: &mut Mesh, x: P2, count: usize) {
    for i in 0..count {
        let a = i as f64 * 1.7;
        pad(m, "fabric", x, [1.5, 10.5], [a, a + 1.65], 0.8);
        // The front fold shows as a shallow groove.
        m.block(
            "paint",
            [x[0] + 0.9, x[1] - 0.9],
            [10.35, 10.53],
            [a + 0.77, a + 0.87],
        );
    }
}
fn pump(m: &mut Mesh, slot: &'static str, x: f64, y: f64) {
    spun(
        m,
        slot,
        at(x, y, 0.),
        &[[1.2, 0.], [1.3, 0.2], [1.3, 4.6], [0.5, 5.4], [0.5, 5.8]],
        12,
    );
    cylinder(m, "label", at(x, y, 1.2), 2.2, 1.33);
    m.rod("metal", at(x, y, 5.7), at(x, y, 7.), 0.18);
    m.block("metal", [x - 0.3, x + 0.3], [y - 0.3, y + 1.6], [6.9, 7.25]);
}
fn diffuser(m: &mut Mesh, x: f64, y: f64) {
    spun(
        m,
        "soap",
        at(x, y, 0.),
        &[[1.3, 0.], [1.3, 2.6], [0.5, 3.2], [0.5, 3.8]],
        12,
    );
    for i in 0..5 {
        let a = i as f64 * 1.3;
        m.tube(
            "wood",
            &[at(x, y, 2.), at(x + a.cos() * 1.5, y + a.sin() * 1.2, 8.)],
            0.07,
            5,
        );
    }
}
fn camera(m: &mut Mesh, x: f64, y: f64, z: f64) {
    m.block("dark", [x - 2.6, x + 2.6], [y - 0.8, y + 0.8], [z, z + 2.8]);
    m.block(
        "metal",
        [x - 2.6, x + 2.6],
        [y - 0.75, y + 0.75],
        [z + 2.75, z + 3.3],
    );
    m.block(
        "dark",
        [x - 0.9, x + 0.9],
        [y - 0.6, y + 0.7],
        [z + 3.2, z + 4.],
    );
    knob(
        m,
        "metal",
        x,
        z + 1.5,
        &[
            [1.3, y + 0.75],
            [1.3, y + 1.4],
            [1.1, y + 1.4],
            [1.1, y + 2.1],
        ],
        14,
    );
    knob(
        m,
        "glass",
        x,
        z + 1.5,
        &[[0.9, y + 2.05], [0.7, y + 2.2]],
        12,
    );
}
fn boxed(m: &mut Mesh, slot: &'static str, x: P2, y: P2, h: f64) {
    m.block(slot, x, y, [0., h * 0.76]);
    m.block(
        slot,
        [x[0] - 0.12, x[1] + 0.12],
        [y[0] - 0.12, y[1] + 0.12],
        [h * 0.74, h],
    );
    let c = (x[0] + x[1]) * 0.5;
    m.block(
        "inlay",
        [c - 0.6, c + 0.6],
        [y[1] + 0.05, y[1] + 0.2],
        [h * 0.82, h * 0.92],
    );
}
fn speaker(m: &mut Mesh, x: f64, w: f64, h: f64) {
    m.block("live", [x - w * 0.5, x + w * 0.5], [1., 9.], [0., h]);
    m.block(
        "dark",
        [x - w * 0.45, x + w * 0.45],
        [8.95, 9.15],
        [0.3, h - 0.3],
    );
    for (z, r) in [(h * 0.34, w * 0.36), (h * 0.76, w * 0.18)] {
        knob(
            m,
            "metal",
            x,
            z,
            &[
                [r, 9.1],
                [r, 9.4],
                [r * 0.85, 9.4],
                [r * 0.3, 9.2],
                [0., 9.2],
            ],
            16,
        );
    }
}
fn receiver(m: &mut Mesh, w: f64) {
    let a = w * 0.5;
    m.block("live", [-a, a], [0.5, 10.], [0.3, 6.]);
    m.block("metal", [-a + 0.3, a - 0.3], [9.95, 10.2], [0.6, 5.7]);
    m.block("display", [-a + 1., a * 0.5], [10.15, 10.3], [3.7, 5.2]);
    knob(m, "metal", a * 0.75, 4., &[[1., 10.15], [0.95, 11.]], 16);
    for i in 0..6 {
        let x = lerp(-a + 1.5, a - 1.5, i as f64 / 5.);
        knob(m, "metal", x, 1.8, &[[0.45, 10.15], [0.4, 10.8]], 10);
    }
    for x in [-a + 1.5, a - 1.5] {
        m.block("dark", [x - 0.6, x + 0.6], [2., 8.5], [0., 0.35]);
    }
}
fn mask(m: &mut Mesh, x: f64, h: f64, slot: &'static str) {
    m.block("dark", [x - 1.4, x + 1.4], [4., 7.], [0., 0.6]);
    m.rod("metal", at(x, 5., 0.5), at(x, 5., h * 0.4), 0.18);
    let c = h * 0.62;
    let ring = |k: f64, y: f64| -> Vec<P3> {
        circle(0., 0., 1., 14)
            .iter()
            .map(|p| [x + p[0] * h * 0.23 * k, y, c + p[1] * h * 0.38 * k])
            .collect()
    };
    m.loft(
        slot,
        &[ring(1., 5.), ring(0.92, 5.8), ring(0.5, 6.6)],
        false,
    );
    for s in [-1., 1.] {
        let e = x + s * h * 0.09;
        m.block(
            "dark",
            [e - h * 0.045, e + h * 0.045],
            [5.8, 6.5],
            [c + h * 0.07, c + h * 0.105],
        );
    }
    m.block(
        slot,
        [x - h * 0.02, x + h * 0.02],
        [6.4, 7.1],
        [c - h * 0.08, c + h * 0.08],
    );
    m.block(
        "dark",
        [x - h * 0.06, x + h * 0.06],
        [5.8, 6.35],
        [c - h * 0.19, c - h * 0.16],
    );
}
fn figure(m: &mut Mesh, x: f64, h: f64, slot: &'static str, round: bool) {
    let k = h / 8.;
    if round {
        cylinder(m, slot, at(x, 5., k * 0.6), k * 3.6, k * 1.4);
        spun(
            m,
            "metal",
            at(x, 5., k * 4.2),
            &[[1.4 * k, 0.], [1.1 * k, 0.8 * k], [0., 1.3 * k]],
            14,
        );
        for s in [-1., 1.] {
            let a = x + s * k * 1.6;
            m.block(
                slot,
                [a - k * 0.3, a + k * 0.3],
                [5. - k * 0.7, 5. + k * 0.7],
                [0., k * 3.4],
            );
        }
        return;
    }
    for s in [-1., 1.] {
        let a = x + s * k * 0.55;
        m.block(
            slot,
            [a - k * 0.4, a + k * 0.4],
            [4.5, 4.5 + k],
            [0., k * 3.2],
        );
        let a = x + s * k * 1.5;
        m.block(
            slot,
            [a - k * 0.3, a + k * 0.3],
            [4.5, 4.5 + k],
            [k * 2.8, k * 5.8],
        );
    }
    m.block(
        slot,
        [x - k * 1.15, x + k * 1.15],
        [4.4, 4.6 + k],
        [k * 3.1, k * 6.],
    );
    m.block(
        slot,
        [x - k * 0.75, x + k * 0.75],
        [4.2, 4.7 + k],
        [k * 6.1, k * 7.8],
    );
    m.block(
        "dark",
        [x - k * 0.55, x + k * 0.55],
        [4.6 + k, 4.8 + k],
        [k * 6.8, k * 7.2],
    );
}
fn jug(m: &mut Mesh, x: f64, h: f64, slot: &'static str) {
    pad(m, slot, [x - 2.8, x + 2.8], [3., 8.], [0., h * 0.78], 1.2);
    spun(
        m,
        slot,
        at(x - 1., 5.5, h * 0.75),
        &[[1.6, 0.], [0.9, h * 0.1]],
        12,
    );
    cylinder(m, "label", at(x - 1., 5.5, h * 0.84), h * 0.16, 1.1);
    m.block(
        "label",
        [x - 2., x + 2.],
        [7.95, 8.08],
        [h * 0.15, h * 0.55],
    );
    let grip = [
        at(x - 0.3, 5.5, h * 0.8),
        at(x + 2.2, 5.5, h * 0.92),
        at(x + 2.2, 5.5, h * 0.72),
    ];
    m.tube(slot, &grip, 0.45, 6);
}
fn purse(m: &mut Mesh) {
    let q = |w: f64, d: f64, z: f64| lift(&rounded(-w, w, 5. - d, 5. + d, 0.8, 1), z);
    m.loft(
        "leather",
        &[
            q(5.5, 2.4, 0.),
            q(5.8, 2.6, 0.5),
            q(4.9, 1.5, 7.),
            q(4.7, 1.2, 7.6),
        ],
        false,
    );
    for y in [4.1, 5.9] {
        let path: Vec<P3> = (0..=8)
            .map(|i| {
                let (s, k) = (PI * i as f64 / 8.).sin_cos();
                at(2.6 * k, y, 7.2 + 4.2 * s)
            })
            .collect();
        m.tube("leather", &path, 0.22, 6);
    }
    m.block("inlay", [-0.8, 0.8], [6.2, 6.75], [5.4, 6.5]);
    m.block("leather", [-4.8, 4.8], [6.2, 7.05], [3.2, 5.4]);
}
fn sculpture(m: &mut Mesh, x: f64, h: f64) {
    m.block("dark", [x - 2., x + 2.], [3.5, 7.5], [0., 0.8]);
    let ring = |k: f64, turn: f64| -> Vec<P3> {
        (0..20)
            .map(|i| {
                let (s, c) = (TAU * i as f64 / 20.).sin_cos();
                at(
                    x + h * 0.26 * k * c * turn.cos(),
                    5.5 + h * 0.26 * k * c * turn.sin(),
                    h * 0.52 + h * 0.42 * k * s,
                )
            })
            .collect()
    };
    m.hoop("inlay", &ring(1., 0.2), h * 0.035, 6);
    m.hoop("inlay", &ring(0.72, 1.2), h * 0.03, 6);
}
fn air_fryer(m: &mut Mesh, x: f64) {
    pad(m, "dark", [x - 5., x + 5.], [0.5, 10.5], [0., 12.5], 2.4);
    m.block("dark", [x - 4., x + 4.], [10.4, 10.9], [1., 7.]);
    m.block("metal", [x - 1.1, x + 1.1], [10.8, 13.], [3.8, 5.2]);
    m.block("display", [x - 2.6, x + 2.6], [10.4, 10.65], [8.7, 10.6]);
}
fn utensils(m: &mut Mesh, x: f64) {
    pot(m, "ceramic", x, 5.5, 6., 2.3);
    for i in 0..5 {
        let a = i as f64 * 1.26;
        let tip = at(x + 1.9 * a.cos(), 5.5 + 1.6 * a.sin(), 11. + vary(i) * 1.5);
        m.rod(
            "wood",
            at(x + 0.6 * a.cos(), 5.5 + 0.6 * a.sin(), 4.9),
            tip,
            0.18,
        );
        m.ball("wood", tip, 0.65);
    }
}
fn sphere_stand(m: &mut Mesh, x: f64, h: f64, r: f64) {
    spun(
        m,
        "dark",
        at(x, 5.5, 0.),
        &[
            [r, 0.],
            [r, 0.4],
            [0.3, 0.9],
            [0.3, (h - 2. * r) * 0.75],
            [r * 0.6, h - 2. * r + 0.2],
        ],
        12,
    );
    m.ball("glaze", at(x, 5.5, h - r), r);
}
fn dispenser(m: &mut Mesh, x: f64) {
    m.block("wood", [x - 3.5, x + 3.5], [3., 8.], [0., 0.5]);
    for s in [-1.7, 1.7] {
        m.place(at(x + s, 5.5, 0.5), 0., |m| pump(m, "ceramic", 0., 0.));
    }
}
fn crate_box(m: &mut Mesh, x: P2, y: P2, h: f64) {
    m.block("crate", x, y, [0., 0.4]);
    for i in 0..3 {
        let z = 0.5 + i as f64 * h / 3.;
        band(m, "crate", x, y, [z, z + h / 3. - 0.4], 0.4);
    }
    for px in [x[0] + 0.4, x[1] - 0.8] {
        for py in [y[0] + 0.4, y[1] - 0.8] {
            m.block("crate", [px, px + 0.4], [py, py + 0.4], [0.3, h]);
        }
    }
}
fn wire_basket(m: &mut Mesh, x: P2, y: P2, h: f64) {
    for z in [0.2, h * 0.5, h - 0.2] {
        band(m, "metal", x, y, [z - 0.15, z + 0.15], 0.3);
    }
    for p in spread(x[0] + 0.15, x[1] - 0.15, 1.8) {
        for q in [y[0] + 0.15, y[1] - 0.15] {
            m.block(
                "metal",
                [p - 0.08, p + 0.08],
                [q - 0.08, q + 0.08],
                [0.1, h - 0.1],
            );
        }
        m.block(
            "metal",
            [p - 0.08, p + 0.08],
            [y[0] + 0.1, y[1] - 0.1],
            [0.05, 0.2],
        );
    }
    for p in [x[0] + 0.15, x[1] - 0.15] {
        for q in spread(y[0] + 0.15, y[1] - 0.15, 2.) {
            m.block(
                "metal",
                [p - 0.08, p + 0.08],
                [q - 0.08, q + 0.08],
                [0.1, h - 0.1],
            );
        }
    }
}

fn shelf_goods(c: &mut Catalog<'_>, row: Row, n: &str) {
    // The rest of a label repeats the cabinet width in several spellings.
    let end = [n.find("(cabinet"), n.find("(15"), n.find("(30")]
        .into_iter()
        .flatten()
        .min();
    let key = n[..end.unwrap_or(n.len())].trim();
    let wide = n.contains("30\"") || row.folder.contains("Double Width");
    let note = if key.contains("star wars") {
        "Generic toy figures of an original design, not licensed characters"
    } else if key.contains("sx-1980") {
        "Generic vintage stereo receiver. No maker logo or copied front panel"
    } else if key.contains("106k") {
        "Lightweight purse. It replaces the high face count named in the label"
    } else if key.starts_with("closet-folded") {
        "Folded clothing for a 15 inch bay. Simplified folds"
    } else if wide {
        "Shelf arrangement for a 30 inch cabinet. Original simplified objects"
    } else {
        "Shelf arrangement for a 15 inch cabinet. Original simplified objects"
    };
    let it = entry(
        row,
        if key.starts_with("closet-") {
            GARMENTS
        } else {
            SHELF
        },
        note,
        if wide { 120. } else { 65. },
    );
    let paint: &[Paint] = match key {
        "books-2" => &[
            ("book1", "leather-brown"),
            ("book2", "leather-cognac"),
            ("book3", "leather-black"),
            ("book4", "leather-tan"),
        ],
        "books-3" => &[
            ("book1", "paint-white"),
            ("book2", "paint-light-gray"),
            ("book3", "paint-cream"),
            ("book4", "paint-taupe"),
        ],
        "books-5" => &[
            ("book1", "paint-teal"),
            ("book2", "paint-coral"),
            ("book3", "paint-mustard"),
            ("book4", "paint-navy"),
        ],
        "closet-folded-2" | "closet-folded-5" => &[
            ("cloth1", "fabric-blush"),
            ("cloth2", "fabric-white"),
            ("cloth3", "fabric-mustard"),
            ("cloth4", "fabric-gray"),
        ],
        "decor-tri-frame" => &[("art", "furn-art-geometric")],
        "decor-books and frame" | "decor-plant and frame" => &[("art", "furn-art-landscape")],
        "laundry stacked towels-2" => &[("fabric", "fabric-chambray")],
        "decor-star wars figurines" => &[
            ("cloth1", "plastic-white"),
            ("cloth2", "metal-gold"),
            ("cloth3", "plastic-black"),
            ("cloth4", "paint-blue"),
        ],
        _ => &[],
    };
    put(c, it, paint, |m| match key {
        "audio-bt speaker" => {
            pad(m, "dark", [-6., 6.], [3., 7.], [0., 5.], 1.8);
            for x in [-3.2, 3.2] {
                knob(
                    m,
                    "metal",
                    x,
                    2.5,
                    &[[1.6, 6.9], [1.6, 7.2], [1.3, 7.2], [0., 7.05]],
                    16,
                );
            }
            m.block("display", [-0.6, 0.6], [6.95, 7.1], [2.2, 2.8]);
        }
        "audio-rabs sx-1980" => receiver(m, 14.),
        "audio-radio" => {
            pad(m, "live", [-6., 6.], [2., 7.], [0., 7.5], 0.8);
            m.block("fabric", [-5.4, 1.6], [6.95, 7.12], [0.8, 6.7]);
            knob(m, "metal", 3.8, 4.8, &[[1.4, 6.95], [1.3, 7.5]], 16);
            for x in [2.9, 4.7] {
                knob(m, "metal", x, 1.8, &[[0.5, 6.95], [0.45, 7.4]], 10);
            }
            m.rod("metal", at(5., 3., 7.3), at(6.5, 3., 14.), 0.1);
        }
        "bath-scent and towel" => {
            towels(m, [-6.8, 2.2], 3);
            diffuser(m, 4.7, 5.5);
        }
        "bath-soap dispensers" => dispenser(m, 0.),
        "books and camera" => {
            books(m, [-7., 0.6], 9., 3);
            camera(m, 4., 5.5, 0.);
        }
        "closet-folded-1" => folded(m, [-6., 6.], [1., 11.], 0., 7, 1.3, 0),
        "closet-folded-2" => {
            folded(m, [-7., -0.2], [1., 11.], 0., 6, 1.2, 0);
            folded(m, [0.2, 7.], [1., 11.], 0., 4, 1.2, 2);
        }
        "closet-folded-3" => folded(m, [-6.5, 6.5], [0.5, 11.], 0., 4, 2.2, 1),
        "closet-folded-5" => {
            folded(m, [-7., 1.5], [1., 11.], 0., 8, 0.95, 3);
            pad(m, "leather", [2.2, 7.], [3., 9.], [0., 3.4], 1.2);
        }
        "closet-folded-6" => {
            for i in 0..3 {
                let x = -4.6 + i as f64 * 4.6;
                folded(m, [x - 2.2, x + 2.2], [1., 10.], 0., 5 - i, 1.5, i);
            }
        }
        "cooking-flour and grains" => {
            jar(m, "label", -4.4, 5.5, 10., 2.3);
            jar(m, "contents", 0.4, 5.5, 8., 2.1);
            jar(m, "spice", 4.9, 5.5, 6., 1.9);
        }
        "cooking-olive oil" if wide => {
            for (i, x) in [-10., -5., 0., 5., 10.].into_iter().enumerate() {
                bottle(m, "bottle", x, 5.5, 12. - (i % 3) as f64 * 1.8, 1.5);
            }
        }
        "cooking-olive oil" => {
            bottle(m, "bottle", -3.6, 5., 12., 1.5);
            bottle(m, "bottle", 0.4, 6.5, 10., 1.4);
            bowl(m, "ceramic", at(4.6, 5.5, 0.), 2.3, 2.);
        }
        "cooking-spice-1" => {
            for i in 0..5 {
                jar(
                    m,
                    if i % 2 == 0 { "spice" } else { "contents" },
                    -5.6 + i as f64 * 2.8,
                    5.5,
                    4.2,
                    1.2,
                );
            }
        }
        "cooking-spice-2" => {
            m.block("wood", [-6.8, 6.8], [1.5, 5.], [0., 2.8]);
            for i in 0..8 {
                let x = -5.4 + (i % 4) as f64 * 3.6;
                let back = i > 3;
                m.place(
                    at(x, if back { 3.2 } else { 7. }, if back { 2.8 } else { 0. }),
                    0.,
                    |m| {
                        jar(
                            m,
                            if i % 3 == 0 { "spice" } else { "contents" },
                            0.,
                            0.,
                            3.8,
                            1.15,
                        );
                    },
                );
            }
        }
        "crate with items" => {
            crate_box(m, [-6.5, 6.5], [1.5, 10.], 5.5);
            bottle(m, "bottle", -4., 5.5, 11., 1.4);
            jar(m, "contents", 0., 5.5, 7., 1.8);
            folded(m, [2.2, 5.8], [2.5, 9.], 0.4, 4, 1.4, 1);
        }
        "decor-balls on pedestal" => {
            sphere_stand(m, -3.6, 11., 2.2);
            sphere_stand(m, 3.4, 7.5, 1.9);
        }
        "decor-books and frame" => {
            books(m, [-7., -0.6], 9., 11);
            picture(m, 3.4, 6.6, 8.5);
        }
        "decor-boxes and books" => {
            boxed(m, "crate", [-6.6, 0.4], [2., 9.], 4.2);
            books(m, [1.2, 7.], 9., 22);
        }
        "decor-deco box" => {
            boxed(m, "glaze", [-5., 5.], [2., 9.], 5.);
            for x in [-3.4, 3.4] {
                strap(m, "inlay", [x, 0.3], [0., 3.5], 0.35, [8.95, 9.12]);
            }
        }
        "decor-large vase" => vase(m, "glaze", 0., 5.5, 13.5, 4.4, 0),
        "decor-masks" => {
            mask(m, -3.4, 12., "live");
            mask(m, 3.6, 9.5, "crate");
        }
        "decor-plant and frame" if wide => {
            plant(m, "bush", -8.5, 5.5, 12., 5., "ceramic");
            picture(m, 1., 9., 11.);
            flat_books(m, 10., 2);
        }
        "decor-plant and frame" => {
            plant(m, "bush", -3.6, 6., 9.5, 3.2, "ceramic");
            picture(m, 3.7, 6.2, 8.);
        }
        "decor-plant and vases" => {
            plant(m, "bush", -3.8, 5.5, 9., 3.1, "pot");
            vase(m, "ceramic", 1.6, 5., 9., 1.6, 2);
            vase(m, "glaze", 5.1, 6.5, 5.5, 1.7, 0);
        }
        "decor-sculpture-1" => sculpture(m, 0., 13.),
        "decor-vases" => {
            vase(m, "ceramic", -4.4, 5., 11., 2.2, 2);
            vase(m, "glaze", 0.2, 6.5, 7., 2.1, 0);
            vase(m, "pot", 4.8, 5., 9., 1.9, 1);
        }
        "dishes-2" => {
            for i in 0..5 {
                dish(m, at(-1.6, 5.5, i as f64 * 0.42), 5.2);
            }
            for i in 0..3 {
                bowl(m, "ceramic", at(-1.6, 5.5, 2.3 + i as f64 * 0.8), 3., 2.2);
            }
            mug(m, "ceramic", 5.2, 5.);
        }
        "dishes-square plates" => {
            for i in 0..6 {
                let z = i as f64 * 0.45;
                let q =
                    |e: f64, z: f64| lift(&rounded(-5. + e, 5. - e, 0.8 + e, 10.8 - e, 0.7, 1), z);
                let rings = [
                    q(1.4, z),
                    q(0., z + 0.45),
                    q(0.15, z + 0.55),
                    q(1.5, z + 0.15),
                ];
                m.loft("ceramic", &rings, false);
            }
        }
        "dresser-purse 106k high poly count" => purse(m),
        "glassware 1" => {
            for i in 0..6 {
                tumbler(
                    m,
                    -4.4 + (i % 3) as f64 * 4.4,
                    if i < 3 { 3.5 } else { 7.8 },
                    5.6,
                    1.6,
                );
            }
        }
        "glassware 2" => {
            for (i, x) in [-5.2, -1.8, 1.8, 5.2].into_iter().enumerate() {
                tumbler(m, x, 3.4, 6.2, 1.4);
                if i % 2 == 0 {
                    bowl(m, "glass", at(x + 1.7, 8., 0.), 2.2, 2.);
                }
            }
        }
        "glassware-glasses" => {
            for i in 0..8 {
                let (x, y) = (-5.1 + (i % 4) as f64 * 3.4, if i < 4 { 3.6 } else { 7.4 });
                tumbler(m, x, y, if i < 4 { 6. } else { 3.6 }, 1.4);
            }
        }
        "glassware-martini glasses" => {
            for (x, y) in [(-4.6, 4.), (0., 7.5), (4.6, 4.)] {
                stemware(m, x, y, 6.8, 2.2, true);
            }
        }
        "glassware-wine glasses" => {
            for (x, y) in [(-4.8, 4.), (-1.6, 7.6), (1.6, 4.), (4.8, 7.6)] {
                stemware(m, x, y, 8.6, 1.6, false);
            }
        }
        "laundry-large wicker basket" => basket(m, [-6.7, 6.7], [0.8, 10.8], 9.),
        "laundry-rabs stacked towels" => towels(m, [-6.5, 6.5], 5),
        "laundry-small wicker baskets" => {
            basket(m, [-6.9, -0.3], [2., 9.5], 5.);
            basket(m, [0.3, 6.9], [2., 9.5], 5.);
        }
        "pathos on shelf" => plant(m, "ivy", 0., 5.8, 9., 6., "ceramic"),
        "plants-cactus" => {
            plant(m, "cactus", -3.2, 5.5, 11., 3.4, "pot");
            plant(m, "cactus", 3.6, 6., 7., 2.6, "ceramic");
        }
        "plants-ivy" if wide => {
            plant(m, "ivy", -7.4, 5.8, 9., 6.2, "ceramic");
            plant(m, "ivy", 7.2, 5.8, 7.5, 5.8, "ceramic");
        }
        "plants-ivy" => plant(m, "ivy", 0., 5.8, 7., 5., "pot"),
        "plants-ivy-2" => {
            plant(m, "ivy", -3.4, 5.5, 8., 3.5, "ceramic");
            plant(m, "ivy", 3.6, 5.5, 6., 3.2, "ceramic");
        }
        "plants-tiger" => plant(m, "tiger", 0., 5.5, 13., 4.6, "ceramic"),
        // Double width shelves
        "audio-rabs panasonic sx-1980 with speakers" => {
            receiver(m, 14.);
            speaker(m, -11., 7., 12.);
            speaker(m, 11., 7., 12.);
        }
        "bath-mirror and dispensers" => {
            m.block("metal", [-10., -4.], [4., 7.], [0., 0.5]);
            m.rod("metal", at(-7., 5.5, 0.4), at(-7., 5.5, 5.), 0.3);
            knob(m, "metal", -7., 9., &[[4.3, 5.], [4.3, 5.7]], 24);
            knob(m, "mirror", -7., 9., &[[3.9, 5.65], [3.9, 5.8]], 24);
            dispenser(m, 5.5);
        }
        "bath-scents and plants" => {
            diffuser(m, -10.5, 5.5);
            diffuser(m, -6.2, 6.);
            plant(m, "bush", 0.6, 5.5, 9., 3.6, "ceramic");
            plant(m, "tiger", 9., 5.5, 11., 3.4, "ceramic");
        }
        "books-1" => books(m, [-14.5, 14.5], 10., 1),
        "books-2" => {
            books(m, [-14.5, 2.], 11., 60);
            flat_books(m, 8.5, 4);
        }
        "books-3" => {
            books(m, [-14.5, -4.5], 9., 121);
            flat_books(m, 0.2, 3);
            books(m, [5., 14.5], 9., 140);
        }
        "books-4" => {
            for x in [-9.5, 0., 9.5] {
                flat_books(m, x, if x == 0. { 6 } else { 4 });
            }
        }
        "books-5" => {
            books(m, [-14.5, -1.], 10.5, 200);
            vase(m, "ceramic", 3., 5.5, 9., 2.2, 1);
            books(m, [6.2, 14.5], 8., 230);
        }
        "books-6-bookend" => {
            books(m, [-10., 10.], 10., 260);
            for s in [-1., 1.] {
                let q = [
                    [s * 10.1, 0.],
                    [s * 14.3, 0.],
                    [s * 14.3, 1.],
                    [s * 11.2, 7.],
                    [s * 10.1, 7.],
                ];
                m.face("stone", &q, 3., 8.);
            }
        }
        "cooking-jars-1" => {
            for i in 0..6 {
                let slot = ["contents", "label", "spice"][i % 3];
                jar(
                    m,
                    slot,
                    -11.5 + i as f64 * 4.6,
                    5.5,
                    9. - (i % 2) as f64 * 2.5,
                    2.1,
                );
            }
        }
        "cooking-jars-2" => {
            for (i, (x, h, r)) in [
                (-10.5, 12., 3.),
                (-3.8, 10., 2.8),
                (2.4, 8., 2.5),
                (7.8, 6., 2.2),
                (12.3, 4.5, 1.8),
            ]
            .into_iter()
            .enumerate()
            {
                jar(m, ["label", "contents", "spice"][i % 3], x, 5.5, h, r);
            }
        }
        "cooking-olive oil flour and grains" => {
            bottle(m, "bottle", -12., 5., 12., 1.5);
            bottle(m, "bottle", -8.2, 6.5, 10., 1.4);
            jar(m, "label", -3., 5.5, 10., 2.5);
            jar(m, "contents", 2.8, 5.5, 8., 2.3);
            jar(m, "spice", 7.8, 5.5, 6., 2.);
            bowl(m, "wood", at(12., 5.5, 0.), 2.3, 2.);
        }
        "cooking-plant and utensils" => {
            plant(m, "bush", -8., 5.5, 11., 5., "pot");
            utensils(m, 1.);
            m.tilt(at(9., 3., 0.), -0.16, |m| {
                pad(m, "wood", [-4., 4.], [0., 0.8], [0., 12.], 0.35)
            });
        }
        "cooking-rabs air fryer" => {
            air_fryer(m, -5.5);
            utensils(m, 4.);
            jar(m, "contents", 10.5, 5.5, 7., 2.2);
        }
        "decor-plant camera and book" => {
            plant(m, "bush", -8.5, 5.5, 11., 5., "ceramic");
            flat_books(m, 2., 3);
            camera(m, 2., 5.5, 3.3);
            vase(m, "glaze", 10.5, 5.5, 8., 2.3, 0);
        }
        "decor-sculpture and books" => {
            sculpture(m, -8., 12.);
            books(m, [-2., 9.], 10., 310);
            vase(m, "ceramic", 12., 5.5, 7., 1.8, 1);
        }
        "decor-star wars figurines" => {
            for (i, x) in [-11.5, -6.8, 0., 6.5, 11.5].into_iter().enumerate() {
                figure(
                    m,
                    x,
                    [8., 7.5, 9., 8., 6.][i],
                    CLOTHS[i % 4],
                    i == 1 || i == 4,
                );
            }
        }
        "decor-tri-frame" => {
            picture(m, -9.5, 7., 9.);
            picture(m, 0., 9., 12.);
            picture(m, 9.5, 7., 9.);
        }
        "decor-vase and spheres" => {
            vase(m, "ceramic", -8.5, 5.5, 13., 3.4, 0);
            for (x, r) in [(-1., 2.8), (5., 2.2), (9.8, 1.7)] {
                m.ball("glaze", at(x, 5.5, r), r);
            }
        }
        "dishes-bowls" => {
            for (s, x) in [-9., 0., 9.].into_iter().enumerate() {
                for i in 0..4 - s {
                    let slot = if s == 1 { "glaze" } else { "ceramic" };
                    bowl(m, slot, at(x, 5.5, i as f64), 4. - s as f64 * 0.3, 2.8);
                }
            }
        }
        "dishes-plates and bowls" => {
            for i in 0..7 {
                dish(m, at(-7.5, 5.7, i as f64 * 0.42), 5.4);
            }
            for i in 0..4 {
                bowl(m, "ceramic", at(4., 5.5, i as f64 * 0.9), 3.4, 2.4);
            }
            for i in 0..5 {
                dish(m, at(11., 5.5, i as f64 * 0.42), 3.2);
            }
        }
        "dishes-plates" => {
            for (s, (x, r)) in [(-8.8, 5.4), (1.5, 4.4), (10., 3.3)]
                .into_iter()
                .enumerate()
            {
                for i in 0..8 - s * 2 {
                    dish(m, at(x, 5.7, i as f64 * 0.42), r);
                }
            }
        }
        "fireplace-firewood" => {
            // Rows of round logs, stacked in the hollows of the row below.
            for r in 0..4 {
                for i in 0..8 - r % 2 {
                    let (x, z) = (
                        -12.4 + i as f64 * 3.54 + (r % 2) as f64 * 1.77,
                        1.75 + r as f64 * 3.05,
                    );
                    let k = 1.55 + 0.17 * vary(r * 9 + i);
                    m.rod("bark", at(x, 0.4, z), at(x, 11., z), k);
                    m.rod("firewood", at(x, 0.25, z), at(x, 11.15, z), k * 0.84);
                }
            }
        }
        "glassware-coffee mugs" => {
            for i in 0..8 {
                let (x, y) = (-11. + (i % 4) as f64 * 7., if i < 4 { 3. } else { 8. });
                mug(m, if i % 3 == 0 { "glaze" } else { "ceramic" }, x, y);
            }
        }
        "glassware-martini kit" => {
            m.block("wood", [-13., 13.], [1., 10.], [0., 0.6]);
            m.place(at(0., 0., 0.6), 0., |m| {
                spun(
                    m,
                    "metal",
                    at(-9., 5.5, 0.),
                    &[[1.3, 0.], [1.8, 6.], [1.1, 7.4], [1., 8.6], [0.5, 9.]],
                    14,
                );
                bottle(m, "liquor", -4., 5.5, 11., 1.6);
                for x in [2., 7.] {
                    stemware(m, x, 5.5, 6.8, 2.2, true);
                }
                spun(
                    m,
                    "metal",
                    at(11.3, 5.5, 0.),
                    &[[0.9, 0.], [0.3, 1.5], [0.9, 3.4]],
                    12,
                );
            });
        }
        "glassware-wine and tumblers" => {
            for x in [-12., -8.4, -4.8, -1.2] {
                stemware(m, x, 5.5, 8.6, 1.6, false);
            }
            for i in 0..6 {
                tumbler(
                    m,
                    3.5 + (i % 3) as f64 * 4.,
                    if i < 3 { 3.4 } else { 7.6 },
                    4.6,
                    1.6,
                );
            }
        }
        "laundry detergents" => {
            jug(m, -10., 12., "detergent");
            jug(m, -3., 10., "ceramic");
            jug(m, 4., 11., "detergent");
            m.block("label", [8.6, 13.4], [3., 8.], [0., 8.5]);
            m.block("detergent", [8.5, 13.5], [2.9, 8.1], [2.5, 6.]);
        }
        "laundry shelf items" => {
            basket(m, [-14., -4.], [1., 10.5], 7.);
            jug(m, 0.4, 11., "detergent");
            for i in 0..3 {
                let a = i as f64 * 1.7;
                pad(m, "fabric", [4.6, 13.8], [1.5, 10.5], [a, a + 1.65], 0.8);
            }
        }
        "laundry stacked towels" => {
            towels(m, [-14., -0.4], 5);
            towels(m, [0.4, 14.], 5);
        }
        "laundry stacked towels-2" => {
            for (i, x) in [-14.2, -4.6, 5.].into_iter().enumerate() {
                towels(m, [x, x + 9.2], 6 - i);
            }
        }
        "laundry wicker baskets" => {
            basket(m, [-14.3, -0.4], [0.8, 10.8], 8.);
            basket(m, [0.4, 14.3], [0.8, 10.8], 8.);
        }
        "liquor bottles 2" => {
            for (i, x) in [-11., -6., -1., 4., 9.].into_iter().enumerate() {
                bottle(
                    m,
                    if i % 2 == 0 { "liquor" } else { "bottle" },
                    x,
                    5.5,
                    11.5 - (i % 3) as f64,
                    1.6,
                );
            }
        }
        "liquor bottles 3" => {
            for i in 0..9 {
                let x = -12. + i as f64 * 3.;
                let y = if i % 2 == 0 { 3.6 } else { 7.6 };
                let slot = if i % 3 == 0 { "bottle" } else { "liquor" };
                bottle(m, slot, x, y, 12. - (i % 4) as f64 * 0.9, 1.45);
            }
        }
        // Closet accessories
        "11\" hanging baskey" => wire_basket(m, [-7., 7.], [0.5, 13.5], 11.),
        "6\" hanging basket" => wire_basket(m, [-7., 7.], [0.5, 13.5], 6.),
        "cushion 18\"" => pad(m, "cushion", [-9., 9.], [0., 18.], [0., 3.], 1.6),
        "cushion" => {
            pad(m, "cushion", [-12., 12.], [0., 15.], [0., 3.], 1.6);
            for x in [-5., 5.] {
                m.ball("lining", at(x, 7.5, 2.75), 0.5);
            }
        }
        _ => missing(row),
    });
}

// Shelves

fn shelf_bracket(m: &mut Mesh, x: f64, d: f64) {
    m.block("frame", [x - 0.6, x + 0.6], [0., 0.25], [-7., 0.]);
    m.block("frame", [x - 0.6, x + 0.6], [0.2, d], [-0.25, 0.]);
    let q = [[0.2, -6.5], [0.2, -5.8], [d - 1.5, -0.2], [d - 0.8, -0.2]];
    m.run("frame", &q, x - 0.3, x + 0.3);
}
fn slatted(m: &mut Mesh, w: f64, d: f64) {
    for s in spread(0., d, 1.9).windows(2) {
        m.block(
            "shelf",
            [-w * 0.5, w * 0.5],
            [s[0] + 0.15, s[1] - 0.15],
            [0., 0.75],
        );
    }
    for x in [-w * 0.38, w * 0.38] {
        m.block("shelf", [x - 0.6, x + 0.6], [0.2, d - 0.2], [-0.7, 0.02]);
    }
}
/// A slab whose front keeps the wavy edge of the log.
fn live_edge(m: &mut Mesh, w: f64, d: f64, t: f64) {
    let edge = |e: f64| {
        let mut q = vec![[-w * 0.5, 0.], [w * 0.5, 0.]];
        q.extend((0..=16).map(|i| {
            let s = i as f64 / 16.;
            let wave = 0.55 * (s * 9.).sin() + 0.35 * (s * 21. + 1.).sin();
            [lerp(w * 0.5, -w * 0.5, s), d - 0.9 + wave - e]
        }));
        q
    };
    m.loft(
        "live",
        &[
            lift(&edge(0.7), 0.),
            lift(&edge(0.), t * 0.6),
            lift(&edge(0.15), t),
        ],
        false,
    );
}
fn shelves(c: &mut Catalog<'_>, row: Row, n: &str) {
    let laundry = n.contains("towel");
    let note = if laundry {
        "Folded towels for an open cabinet or shelf. Simplified cloth"
    } else {
        "Shelf with a typical thickness. Load capacity is not checked"
    };
    let it = entry(row, if laundry { SHELF } else { CLOSET }, note, 60.);
    let it = if laundry { it } else { it.wall(48.) };
    put(c, it, &[], |m| match n {
        "rabs slatted shelf" => slatted(m, 30., 12.),
        "rabs bracketed bevel edge shelf-single bracket(cabinet door)" => {
            m.run(
                "shelf",
                &[[0., 0.], [10.8, 0.], [12., 1.2], [12., 1.5], [0., 1.5]],
                -7.5,
                7.5,
            );
            shelf_bracket(m, 0., 9.);
        }
        "rabs beveled shelf as cabinet door" => {
            m.run(
                "shelf",
                &[[0., 0.], [10.8, 0.], [12., 1.2], [12., 1.5], [0., 1.5]],
                -15.,
                15.,
            );
        }
        "rabs laminated shelf(cabinet door)" => {
            for i in 0..6 {
                let y = i as f64 * 2.;
                m.block(
                    if i % 2 == 0 { "shelf" } else { "live" },
                    [-15., 15.],
                    [y, y + 2.],
                    [0., 1.5],
                );
            }
        }
        "rabs live edge shelf(cabinet door)" => live_edge(m, 30., 12., 2.),
        "rabs live edge shelf as cabinet door" => live_edge(m, 36., 11., 1.75),
        "rabs rustic shelf(cabinet door)" => {
            pad(m, "crate", [-15., 15.], [0., 11.], [0., 2.75], 0.5);
            for x in [-11., 11.] {
                m.block("frame", [x - 0.75, x + 0.75], [-0.02, 11.2], [-0.2, 0.05]);
                m.block("frame", [x - 0.75, x + 0.75], [10.95, 11.2], [-0.2, 3.4]);
            }
        }
        "rabs slab shelf (cabinet door)" => m.block("shelf", [-15., 15.], [0., 12.], [0., 3.]),
        "rabs slatted shelf with one bracket(cabinet door)" => {
            slatted(m, 15., 12.);
            m.place(at(0., 0., -0.7), 0., |m| shelf_bracket(m, 0., 11.));
        }
        "rabs slatted shelf with two brackets(cabinet door)" => {
            slatted(m, 30., 12.);
            for x in [-11., 11.] {
                m.place(at(0., 0., -0.7), 0., |m| shelf_bracket(m, x, 11.));
            }
        }
        "shelf -1(cabinet door)" => m.block("shelf", [-7.5, 7.5], [0., 12.], [0., 0.75]),
        "rabs closet shelf(cabinet door)" => {
            m.block("mantel", [-12., 12.], [0., 14.], [0., 0.75]);
            m.block("mantel", [-12., 12.], [13.25, 14.], [-0.75, 0.02]);
        }
        "shoe shelf" => shoe_shelf(m, 24., 13., 0.3, 1, true),
        "shoe shelf 18 inset" => shoe_shelf(m, 16.5, 13., 0.3, 1, true),
        "shoe shelf 18 overlay" => shoe_shelf(m, 18., 14., 0.3, 1, false),
        "rabs shoe shelf 1(cabinet door)" => shoe_shelf(m, 24., 13., 0., 1, true),
        "rabs shoe shelf 2(cabinet door)" => shoe_shelf(m, 24., 13., 0.35, 2, true),
        "rabs shoe shelf 3(cabinet door)" => shoe_shelf(m, 24., 13., 0.35, 3, false),
        "rabs small towels as cabinet door" => {
            for x in [-6., 0.5] {
                folded(m, [x, x + 5.5], [3., 9.], 0., 4, 1.1, 1);
            }
        }
        "rabs stacked towels cabinet door for inset" => towels(m, [-7.4, 7.4], 6),
        "rabs towel as cabinet door" => towels(m, [-7., 7.], 1),
        _ => missing(row),
    });
}
fn shoe_shelf(m: &mut Mesh, w: f64, d: f64, pitch: f64, tiers: usize, fence: bool) {
    let a = w * 0.5;
    let lift_by = d * f64::sin(pitch);
    for i in 0..tiers {
        m.tilt(at(0., 0., lift_by + i as f64 * 8.), pitch, |m| {
            m.block("mantel", [-a, a], [0., d], [0., 0.75]);
            if fence {
                m.rod(
                    "metal",
                    at(-a + 0.5, d - 1., 2.),
                    at(a - 0.5, d - 1., 2.),
                    0.2,
                );
                for x in [-a + 1., a - 1.] {
                    m.rod("metal", at(x, d - 1., 0.7), at(x, d - 1., 2.), 0.15);
                }
            } else {
                m.block("mantel", [-a, a], [d - 0.75, d], [0.7, 2.]);
            }
        });
    }
    if tiers > 1 {
        for x in [-a - 0.75, a] {
            m.block(
                "mantel",
                [x, x + 0.75],
                [0., d],
                [0., lift_by + tiers as f64 * 8. - 4.],
            );
        }
    }
}

// Chairs, sofas and ladders

fn vanity_chair(c: &mut Catalog<'_>, row: Row, n: &str) {
    let it = entry(
        row,
        "Furniture/Bedroom",
        "Original vanity seat with an 18 inch seat height",
        180.,
    );
    let kind = n
        .trim_start_matches("vanity chair-")
        .parse::<usize>()
        .unwrap_or_else(|_| missing(row));
    let cloth = [
        "fabric-blush",
        "leather-white",
        "velvet-green",
        "fabric-linen",
        "velvet-blue",
    ][(kind + 4) % 5];
    put(
        c,
        it,
        &[("cushion", cloth), ("inlay", "metal-brass")],
        |m| {
            let legs = |m: &mut Mesh, slot: &'static str, a: f64, r: f64, top: f64| {
                for x in [-a, a] {
                    for y in [9. - a, 9. + a] {
                        m.tube(
                            slot,
                            &[at(x * 1.12, 9. + (y - 9.) * 1.12, 0.), at(x, y, top)],
                            r,
                            8,
                        );
                    }
                }
            };
            match kind {
                // Backless round stool on a pedestal
                1 => {
                    spun(
                        m,
                        "inlay",
                        at(0., 9., 0.),
                        &[[7., 0.], [7., 0.5], [0.9, 1.2], [0.9, 14.5], [4., 15.]],
                        18,
                    );
                    spun(
                        m,
                        "cushion",
                        at(0., 9., 14.9),
                        &[[7.6, 0.], [8., 0.6], [8., 2.5], [7., 3.1]],
                        20,
                    );
                }
                // Rectangular bench seat with crossed ends
                2 => {
                    pad(m, "cushion", [-10., 10.], [2., 16.], [14.8, 18.], 1.4);
                    for x in [-7.5, 7.5] {
                        m.rod("inlay", at(x, 3., 0.4), at(x, 15., 14.9), 0.4);
                        m.rod("inlay", at(x, 15., 0.4), at(x, 3., 14.9), 0.4);
                    }
                    m.rod("inlay", at(-7.5, 9., 7.65), at(7.5, 9., 7.65), 0.35);
                }
                // Barrel back
                3 => {
                    legs(m, "wood", 6., 0.6, 13.);
                    pad(m, "cushion", [-8.5, 8.5], [1., 17.5], [12.8, 18.], 2.4);
                    let back = strip([0., 9.], 8.3, 10.3, PI, TAU, 14);
                    m.prism("cushion", &back, 13., 28.);
                }
                // Side chair with an upright padded back
                4 => {
                    legs(m, "wood", 7., 0.6, 15.);
                    pad(m, "cushion", [-8.5, 8.5], [1., 17.], [14.8, 18.], 1.2);
                    m.tilt(at(0., 1., 16.), -0.1, |m| {
                        pad(m, "cushion", [-8., 8.], [-0.5, 2.], [0., 19.], 0.9)
                    });
                }
                // Open hoop back
                5 => {
                    legs(m, "inlay", 6.5, 0.4, 15.5);
                    spun(
                        m,
                        "cushion",
                        at(0., 9., 15.4),
                        &[[8.2, 0.], [8.6, 0.6], [8.6, 2.], [7.6, 2.6]],
                        20,
                    );
                    let hoop: Vec<P3> = (0..=14)
                        .map(|i| {
                            let (s, k) = (PI * i as f64 / 14.).sin_cos();
                            at(7.5 * k, 3. - 2. * s, 15.7 + 14. * s)
                        })
                        .collect();
                    m.tube("inlay", &hoop, 0.4, 8);
                    pad(m, "cushion", [-5., 5.], [0.6, 2.4], [20.5, 27.5], 0.8);
                }
                _ => missing(row),
            }
        },
    );
}
fn sofa_part(c: &mut Catalog<'_>, row: Row, n: &str) {
    let it = entry(
        row,
        "Furniture/Living Room",
        "Upholstered builder part with a typical size. Combine parts to form a sofa",
        160.,
    );
    let second = twin(row);
    put(c, it, &[], |m| match n {
        "sofa armrest" => {
            pad(m, "cushion", [-4., 4.], [0., 36.], [2., 25.], 1.6);
            m.block("wood", [-3.5, 3.5], [1., 35.], [0., 2.1]);
        }
        // Same label twice: a rolled arm and a sloped arm
        "sofa armrest (cabinet door)" if second => {
            let q = [
                [0., 2.],
                [36., 2.],
                [36., 20.],
                [34., 22.],
                [2., 26.],
                [0., 25.],
            ];
            m.run("cushion", &q, -3.5, 3.5);
            m.block("wood", [-3., 3.], [1., 35.], [0., 2.1]);
        }
        "sofa armrest (cabinet door)" => {
            pad(m, "cushion", [-3., 3.], [0., 36.], [2., 21.], 1.);
            m.disc("cushion", at(0., 0.2, 21.5), at(0., 35.8, 21.5), 4.);
            m.block("wood", [-2.8, 2.8], [1., 35.], [0., 2.1]);
        }
        "sofa armrest 6\" (cabinet door)" => {
            pad(m, "cushion", [-3., 3.], [0., 36.], [0., 24.], 1.2)
        }
        "sofa armrest inset 6\" (cabinet door)" => {
            pad(m, "cushion", [-3., 3.], [0., 34.], [0., 24.], 1.2);
            for x in [-3.15, 2.85] {
                pad(m, "cushion", [x, x + 0.3], [3., 31.], [4., 21.], 0.1);
            }
        }
        "sofa back (cabinet door)" => {
            m.tilt(at(0., 2.5, 0.), -0.12, |m| {
                for x in [-24.1, 0.1] {
                    pad(m, "cushion", [x, x + 24.], [0., 7.], [0., 20.], 2.);
                }
            });
        }
        "sofa back splitter (cabinet door)" => {
            pad(m, "cushion", [-1., 1.], [0., 8.], [0., 20.], 0.6)
        }
        _ => missing(row),
    });
}
fn ladder_part(c: &mut Catalog<'_>, row: Row, n: &str) {
    let note =
        "Ladder part with rungs 12 inches apart. Check the local safety code before building";
    let it = entry(row, "Structure/Ladders", note, 140.);
    put(c, it, &[], |m| {
        let hoops = |m: &mut Mesh, h: f64, count: usize| {
            let arc = |i: usize, z: f64| {
                let (s, k) = (PI * i as f64 / 12.).sin_cos();
                at(13.5 * k, 2. + 26. * s, z)
            };
            for r in 0..count {
                let z = lerp(1., h - 1., r as f64 / (count - 1) as f64);
                let path: Vec<P3> = (0..=12).map(|i| arc(i, z)).collect();
                m.tube("steel", &path, 0.6, 6);
            }
            for i in [1, 3, 5, 7, 9, 11] {
                m.tube("steel", &[arc(i, 0.), arc(i, h)], 0.5, 6);
            }
        };
        let rail = |m: &mut Mesh, s: f64, foot: bool, rungs: bool| {
            m.block("steel", [-0.25, 0.25], [6., 8.5], [0., 84.]);
            for z in if foot { [12., 72.] } else { [12., 60.] } {
                m.block("steel", [-0.2, 0.2], [0.2, 6.1], [z - 1.25, z + 1.25]);
                m.block("steel", [-1.5, 1.5], [0., 0.25], [z - 2.5, z + 2.5]);
            }
            if foot {
                m.block("steel", [-1.5, 1.5], [5.5, 9.], [0., 0.375]);
            } else {
                // The upper rail curves back to the landing.
                let grip = [
                    at(0., 7.25, 83.),
                    at(0., 7.25, 92.),
                    at(0., -6., 92.),
                    at(0., -6., 86.),
                ];
                m.tube("steel", &bend(&grip, 5.), 0.75, 8);
            }
            if rungs {
                // Each half carries rungs to the center line of the ladder.
                for i in 0..7 {
                    let z = 6. + i as f64 * 12.;
                    m.rod("steel", at(0., 7.25, z), at(-s * 9., 7.25, z), 0.5);
                }
            }
        };
        match n {
            "ladder cage (cabinet door)" => hoops(m, 84., 4),
            "upper cage" => hoops(m, 48., 3),
            "lower left" => rail(m, -1., true, false),
            "lower left rail with rung" => rail(m, -1., true, true),
            "lower right rail with rung" => rail(m, 1., true, true),
            "upper left ladder rail" => rail(m, -1., false, true),
            "upper right ladder rail" => rail(m, 1., false, true),
            _ => missing(row),
        }
    });
}

// Shower builder walls

/// One wall face from the origin along +x, with its two finishes.
fn clad(m: &mut Mesh, l: f64, z: P2, split: f64, cap: bool, left: bool) {
    let mid = z[1] * split;
    // The ledge on a left return points the other way, into the shower.
    let ledge = if left { [-0.5, 0.75] } else { [0., 1.25] };
    m.block("walls", [0., l], [0., 0.75], [z[0], mid]);
    if split < 1. {
        m.block("paint", [0., l], [0., 0.75], [mid, z[1]]);
    }
    if cap {
        m.block("cap", [0., l], ledge, [mid - 0.375, mid + 0.375]);
        m.block("cap", [0., l], ledge, [z[1], z[1] + 0.75]);
    }
}
fn shower_walls(c: &mut Catalog<'_>, row: Row, n: &str) {
    let has = |s: &str| n.contains(s);
    let glass = n == "shower glass";
    let note = "Finish panel with typical sizes. It is an object, not a framed wall, and has no waterproofing detail";
    let it = entry(row, PARTS, note, if glass { 420. } else { 260. });
    let it = if glass { it } else { it.wall(0.) };
    put(c, it, &[], |m| {
        if glass {
            return pane(m, [-15., 0.], [15., 0.], [0., 78.], Pane::Fixed);
        }
        let h = 84.;
        let ext = n.ends_with("ext");
        let split = if has("50/50") {
            0.5
        } else if has("90/10") {
            0.9
        } else if has("split") {
            2. / 3.
        } else {
            1.
        };
        let cap = has("cap");
        if n.starts_with("back/side") {
            // Tile over a separate backer board, with an exposed board edge
            let a = if ext { 30. } else { 18. };
            m.block("paint", [-a, a], [0., 0.5], [0., h]);
            m.block("walls", [-a, a], [0.5, 0.9], [0., h - 2.]);
            m.block("metal", [-a, a], [0.45, 1.], [h - 2., h - 1.8]);
            return;
        }
        let corner = has("corner");
        let half = n == "split corner half";
        let w = if half {
            18.
        } else if ext {
            48.
        } else {
            36.
        };
        let a = w * 0.5;
        m.place(at(-a, 0., 0.), 0., |m| {
            clad(m, w, [0., h], split, cap, false)
        });
        if has("front") {
            // The front wall also shows its painted outer face and framing.
            m.block("paint", [-a, a], [-4.25, 0.02], [0., h]);
            m.block("curb", [-a, a], [-4.5, 1.], [0., 6.]);
        }
        let left = has("left") || half;
        if corner || has("wrap") {
            let l = if half {
                18.
            } else if corner {
                36.
            } else {
                6.
            };
            // A return to the curb starts above it. A flush return stays
            // inside the width of the main panel.
            let z0 = if has("to curb") { 6. } else { 0. };
            let e = if has("flush") { 0.75 } else { 0. };
            let x = if left { -a + e } else { a + 0.75 - e };
            m.place(at(x, 0., 0.), FRAC_PI_2, |m| {
                clad(m, l, [z0, h], split, cap, left);
            });
            if z0 > 0. {
                let x = if left {
                    [-a - 1.25, -a + 0.5]
                } else {
                    [a - 0.5, a + 1.25]
                };
                m.block("curb", x, [1.3, 7.], [0., 6.]);
            }
        }
    });
}

// Everything else

fn valance(m: &mut Mesh, w: f64, h: f64, kind: usize) {
    let a = w * 0.5;
    let mut q = vec![[a, h], [-a, h], [-a, 0.]];
    q.extend((0..=24).map(|i| {
        let s = i as f64 / 24.;
        let u = (2. * s - 1.).abs();
        let z = match kind {
            0 => h * 0.55 * (1. - u * u),
            1 => {
                if u < 0.75 {
                    h * (0.35 + 0.2 * (PI * u / 0.75).cos())
                } else {
                    0.
                }
            }
            2 => h * 0.3 * (PI * s * 5.).sin().abs(),
            _ => h * 0.5 * (1. - (PI * u).cos()) * 0.5 + 0.1 * h * (1. - u),
        };
        [lerp(-a + 1.5, a - 1.5, s), z]
    }));
    q.push([a, 0.]);
    m.face("door", &q, 0., 0.75);
    m.block("door", [-a, a], [0.7, 1.1], [h - 1., h - 0.4]);
}
fn vent(m: &mut Mesh, w: f64, h: f64, slats: usize, slot: &'static str) {
    let a = w * 0.5;
    ring_frame(m, slot, [-a, a], [0., h], 0.5, [0., 0.75]);
    m.block("dark", [-a + 0.4, a - 0.4], [0., 0.15], [0.4, h - 0.4]);
    for i in 0..slats {
        let z = lerp(0.5, h - 0.5, (i as f64 + 0.5) / slats as f64);
        let e = (h - 1.) / slats as f64 * 0.32;
        m.run(
            slot,
            &[[0.1, z], [0.7, z - e], [0.7, z - e + 0.12], [0.1, z + 0.12]],
            -a + 0.4,
            a - 0.4,
        );
    }
}
fn appliance_front(m: &mut Mesh, w: f64, h: f64, handle: Option<(P2, P2)>) {
    let a = w * 0.5;
    pad_front(m, "appliance", [-a, a], [0., h], 1.5);
    if let Some((p, q)) = handle {
        m.rod("accent", at(p[0], 3.4, p[1]), at(q[0], 3.4, q[1]), 0.45);
        for s in [0.1, 0.9] {
            let (x, z) = (lerp(p[0], q[0], s), lerp(p[1], q[1], s));
            m.rod("accent", at(x, 1.4, z), at(x, 3.4, z), 0.35);
        }
    }
}
/// A door skin with eased front edges.
fn pad_front(m: &mut Mesh, slot: &'static str, x: P2, z: P2, t: f64) {
    bevel(m, slot, x, z, [0., t - 0.25, t], 0.25);
}
fn dog_panel(m: &mut Mesh, w: f64, h: f64) {
    ring_frame(m, "door", [-w * 0.5, w * 0.5], [0., h], 2., [0., 0.75]);
    for x in spread(-w * 0.5 + 2., w * 0.5 - 2., 2.5) {
        m.rod("frame", at(x, 0.375, 1.8), at(x, 0.375, h - 1.8), 0.2);
    }
}
fn tub_insert(m: &mut Mesh, w: f64, d: f64, h: f64, paneled: bool) {
    let a = w * 0.5;
    let q = |e: f64, z: f64| lift(&rounded(-a + e, a - e, e, d - e, 3., 2), z);
    m.loft(
        "tub",
        &[
            q(0., 0.),
            q(0., h),
            q(2.5, h),
            q(5., h * 0.35),
            q(7., h * 0.28),
        ],
        false,
    );
    drain(m, -a + 11., d * 0.5, h * 0.28);
    if paneled {
        ring_frame(
            m,
            "tub",
            [-a + 4., a - 4.],
            [2.5, h - 3.5],
            1.,
            [d - 0.05, d + 0.3],
        );
    }
}
fn bypass(m: &mut Mesh, w: f64, h: f64, kind: usize) {
    let a = w * 0.5;
    for (s, y) in [(-1., 0.), (1., 1.4)] {
        let x = if s < 0. { [-a, 1.5] } else { [-1.5, a] };
        m.block("glass", x, [y - 0.15, y + 0.15], [1., h - 1.5]);
        if kind == 0 {
            ring_frame(m, "metal", x, [1., h - 1.5], 1., [y - 0.3, y + 0.3]);
        }
        let c = if s < 0. { -a * 0.5 } else { a * 0.5 };
        if kind == 1 {
            m.rod(
                "metal",
                at(c - 9., y + 1.6, h * 0.5),
                at(c + 9., y + 1.6, h * 0.5),
                0.35,
            );
            for p in [c - 8., c + 8.] {
                m.rod(
                    "metal",
                    at(p, y - 0.2, h * 0.5),
                    at(p, y + 1.6, h * 0.5),
                    0.25,
                );
            }
        } else {
            knob(
                m,
                "metal",
                c + s * a * 0.35,
                h * 0.5,
                &[[0.9, y + 0.1], [0.9, y + 0.6]],
                14,
            );
        }
        if kind == 2 {
            for p in [x[0] + 4., x[1] - 4.] {
                m.disc(
                    "metal",
                    at(p, y - 0.4, h - 1.2),
                    at(p, y + 0.4, h - 1.2),
                    1.4,
                );
            }
        }
    }
    m.block("metal", [-a, a], [-0.6, 2.], [0., 1.]);
    if kind == 2 {
        m.rod("metal", at(-a, 0.7, h), at(a, 0.7, h), 0.6);
    } else {
        m.block("metal", [-a, a], [-0.7, 2.1], [h - 1.6, h]);
    }
}
fn pool_table(m: &mut Mesh) {
    // An eight-foot table with an 88 x 44 inch playing field
    let (a, d) = (50., 56.);
    m.block("wood", [-a + 3., a - 3.], [3., d - 3.], [20., 28.5]);
    m.block("felt", [-44., 44.], [6., 50.], [28.4, 29.5]);
    band(m, "wood", [-a, a], [0., d], [28., 31.], 4.);
    band(m, "felt", [-46., 46.], [4., 52.], [29.3, 30.8], 2.);
    for x in [-45., 0., 45.] {
        for y in [5_f64, 51.] {
            cylinder(
                m,
                "dark",
                at(x, if x == 0. { y + (y - 28.).signum() } else { y }, 29.4),
                1.7,
                2.4,
            );
        }
    }
    for x in [-37., 37.] {
        for y in [12., 44.] {
            let q = [
                [4., 0.],
                [4., 1.],
                [2.4, 2.],
                [3.2, 13.],
                [4.2, 17.],
                [4.2, 20.1],
            ];
            spun(m, "wood", at(x, y, 0.), &q, 14);
        }
    }
    for (i, (x, y)) in [(-22., 28.), (22., 28.), (24., 26.8), (24., 29.2)]
        .into_iter()
        .enumerate()
    {
        m.ball(
            if i == 0 { "ceramic" } else { "glaze" },
            at(x, y, 30.6),
            1.125,
        );
    }
}
fn photo_frame(m: &mut Mesh, w: f64, h: f64, mat: f64, t: f64) {
    let a = w * 0.5;
    ring_frame(m, "frame", [-a, a], [0., h], t, [0., 1.]);
    m.block(
        "art",
        [-a + t * 0.8, a - t * 0.8],
        [0.1, 0.35],
        [t * 0.8, h - t * 0.8],
    );
    if mat > 0. {
        ring_frame(
            m,
            "label",
            [-a + t * 0.8, a - t * 0.8],
            [t * 0.8, h - t * 0.8],
            mat,
            [0.3, 0.5],
        );
    }
}
/// Overlapping rounds in rows, like fish scales.
fn scallops(m: &mut Mesh, w: f64, h: f64, pitch: f64) {
    let a = w * 0.5;
    ring_frame(m, "door", [-a - 1., a + 1.], [-1., h + 1.], 1., [0., 0.95]);
    m.block("door", [-a, a], [0., 0.4], [0., h]);
    let (cols, rows) = ((w / pitch).round() as usize, (h / pitch).round() as usize);
    for j in 0..rows {
        for i in 0..cols {
            let (x, z) = (
                -a + (i as f64 + 0.5) * w / cols as f64,
                (j as f64 + 0.5) * h / rows as f64,
            );
            let r = pitch * 0.5 - 0.06;
            let mut q: Vec<P2> = strip([x, z], 0., r, PI, TAU, 8)
                .into_iter()
                .take(9)
                .collect();
            q.extend([[x + r, z + r], [x - r, z + r]]);
            m.face("panel", &q, 0.38, 0.62 + 0.12 * (j % 2) as f64);
        }
    }
}

fn special(c: &mut Catalog<'_>, row: Row, n: &str) {
    let f = row.folder;
    let second = twin(row);
    let has = |s: &str| n.contains(s);
    let bare = n.replace("(cabinet door)", "");
    let face = bare.contains("door") || bare.contains("drawer") || n == "inset panel";
    let appliance =
        f.contains("Refrigerator Parts") || f.contains("Parts-Kitchen") || n == "range box";
    let connector = f.contains("Rabs Post System");
    let decor = has("photo frame") || has("mirror with frame") || n == "tabitha frame";
    let (category, note, cost) = if appliance {
        ("Appliances/Parts", "Generic appliance face of an original design. No maker logo, model data or working parts", 220.)
    } else if connector {
        (
            STEEL,
            "Visual connector with a generic size. Not for structural design or fastener schedules",
            45.,
        )
    } else if decor {
        (
            "Decor/Wall Decor",
            "Original frame with a typical size",
            80.,
        )
    } else if has("tub(") || f.contains("Bath Doors") {
        (
            PARTS,
            "Builder part for a 60 inch alcove. Original shape, not a maker's model",
            480.,
        )
    } else if n.starts_with("pool table") {
        (
            "Furniture/Recreation",
            "Eight-foot table with an 88 x 44 inch playing field",
            2400.,
        )
    } else if n.starts_with("mattress") {
        (
            "Furniture/Bedroom",
            "Lower half of a queen mattress, 60 x 40 inches",
            300.,
        )
    } else if has("wall bracket") || has("wall brackets") {
        (
            PARTS,
            "Shower bench part with a typical size. Anchors and loads are not checked",
            160.,
        )
    } else if has("moulding")
        || has("molding")
        || has("pilaster")
        || has("valance")
        || has("valence")
        || has("stile")
        || has("rail")
        || has("veneer")
    {
        (
            PANELS,
            "Original trim profile in a typical length. Resize it to fit the opening",
            45.,
        )
    } else if face {
        (
            DOORS,
            "Original door or drawer part with a typical size. Placed as an object",
            70.,
        )
    } else {
        (
            INSERTS,
            "Original cabinet part with a typical size. Resize it to fit the opening",
            90.,
        )
    };
    let mut it = entry(row, category, note, cost);
    if decor {
        it = it.wall(48.);
    }
    put(c, it, &[], |m| match n {
        // Appliance faces
        "cafe cabinet box(cabinet door)" => {
            band_box(m, "appliance", 30., 34.5, 24.);
        }
        "range box" => {
            band_box(m, "appliance", 30., 36., 25.);
            m.block("appliance", [-15., 15.], [0., 0.8], [35.5, 39.]);
        }
        "cafe control panel" => {
            pad_front(m, "appliance", [-15., 15.], [0., 5.], 1.5);
            for i in 0..5 {
                let x = -11.5 + i as f64 * 5.75;
                if i == 2 {
                    m.block("display", [x - 2., x + 2.], [1.45, 1.6], [1.6, 3.4]);
                } else {
                    knob(
                        m,
                        "accent",
                        x,
                        2.5,
                        &[[1.2, 1.45], [1.15, 1.8], [0.95, 1.8], [0.85, 2.9]],
                        16,
                    );
                }
            }
        }
        "cafe oven door large" | "cafe oven door small" => {
            let h = if has("large") { 20. } else { 11. };
            appliance_front(m, 29.75, h, Some(([-13., h - 2.], [13., h - 2.])));
            m.block("firescreen", [-10., 10.], [1.45, 1.6], [2.5, h - 4.]);
            ring_frame(m, "dark", [-10.6, 10.6], [1.9, h - 3.4], 0.65, [1.4, 1.65]);
        }
        "cafe drawer" => appliance_front(m, 35.75, 14., Some(([-15., 11.5], [15., 11.5]))),
        "cafe fridge door" => appliance_front(m, 17.75, 40., Some(([7., 5.], [7., 35.]))),
        "cafe primary door" => appliance_front(m, 17.75, 48., Some(([7., 6.], [7., 42.]))),
        "cafe primary drawer" => appliance_front(m, 35.75, 18., Some(([-15., 15.5], [15., 15.5]))),
        "cafe secondary door" => appliance_front(m, 17.75, 30., None),
        "rabs left refrigerator door" => {
            appliance_front(m, 17.75, 68., Some(([7., 18.], [7., 56.])));
            // Water and ice panel
            m.block("dark", [-5.5, 2.5], [1.45, 1.65], [34., 47.]);
            m.block("display", [-4., 1.], [1.6, 1.75], [43.5, 45.5]);
            m.block("metal", [-4.5, 1.5], [1.6, 2.6], [34.3, 35.]);
        }
        "rabs right refrigerator door" => {
            appliance_front(m, 17.75, 68., Some(([-7., 18.], [-7., 56.])))
        }
        "rabs refrigerator vent" => vent(m, 36., 4., 4, "appliance"),
        "refrigerator vent(cabinet door)" => vent(m, 36., 6., 6, "appliance"),
        "rabs refrigerator vent(cabinet door)" => vent(m, 30., 4., 4, "appliance"),
        "refrigerator large vent(cabinet door)" => vent(m, 36., 11., 9, "appliance"),
        "refrigerator lower vent(cabinet door)" => vent(m, 36., 3., 3, "dark"),
        "sub zero vent" => {
            vent(m, 48., 11., 10, "appliance");
            m.block("appliance", [-24., 24.], [0.7, 1.2], [10.2, 11.]);
        }

        // Kitchen doors, drawers and trim
        "angled drawer" => {
            m.run(
                "door",
                &[[0., 0.], [2., 0.], [0.75, 8.], [0., 8.]],
                -12.,
                12.,
            );
        }
        "appliance garage inset" => {
            // Tambour slats that run in two side tracks
            for x in [-12., 11.25] {
                m.block("door", [x, x + 0.75], [0., 1.25], [0., 18.]);
            }
            for i in 0..18 {
                let q = [
                    [0.2, 0.03],
                    [0.7, 0.1],
                    [0.85, 0.5],
                    [0.7, 0.9],
                    [0.2, 0.97],
                ]
                .map(|p| [p[0], p[1] + i as f64]);
                m.run("panel", &q, -11.3, 11.3);
            }
            m.block("metal", [-3., 3.], [0.75, 1.6], [0.4, 0.8]);
        }
        "fluted pilaster (cabinet door)" => {
            m.block("door", [-1.5, 1.5], [0., 0.75], [0., 34.5]);
            for z in [[0., 4.], [31., 34.5]] {
                m.block("door", [-1.75, 1.75], [0., 1.1], z);
            }
            for i in 0..4 {
                let x = -1.05 + i as f64 * 0.7;
                let q = [
                    [x - 0.26, 0.7],
                    [x + 0.26, 0.7],
                    [x + 0.14, 0.98],
                    [x - 0.14, 0.98],
                ];
                m.prism("door", &q, 4., 31.);
            }
        }
        "gola example door" => {
            m.block("door", [-12., 12.], [0., 0.75], [0., 28.]);
            let q = [
                [-1., 28.2],
                [0.75, 28.2],
                [0.75, 28.4],
                [-0.8, 28.4],
                [-0.8, 30.2],
                [0.75, 30.2],
                [0.75, 30.4],
                [-1., 30.4],
            ];
            m.run("accent", &q, -12., 12.);
        }
        "inset panel" => bevel(m, "panel", [-6.5, 6.5], [0., 25.], [0., 0.15, 0.5], 1.25),
        "notched integrated slab door-left" | "notched integrated slab door-right" => {
            let s = if has("left") { -1. } else { 1. };
            let q = [
                [-s * 9., 0.],
                [s * 9., 0.],
                [s * 9., 24.],
                [s * 7.9, 24.4],
                [s * 7.9, 28.6],
                [s * 9., 29.],
                [s * 9., 30.],
                [-s * 9., 30.],
            ];
            m.face("door", &q, 0., 0.75);
            let x = [s * 7.8, s * 9.];
            m.block("dark", span(x[0], x[1]), [0., 0.12], [24., 29.]);
        }
        "notched integrated slab drawer1-top" => {
            let q = [
                [-12., 0.],
                [12., 0.],
                [12., 8.],
                [3.4, 8.],
                [3., 6.9],
                [-3., 6.9],
                [-3.4, 8.],
                [-12., 8.],
            ];
            m.face("door", &q, 0., 0.75);
            m.block("dark", [-3.4, 3.4], [0., 0.12], [6.8, 8.]);
        }
        "paper towel roll cabinet insert (cabinet door)" => {
            band_box(m, "door", 15., 7.5, 6.5);
            m.block(
                "dark",
                [-14.25 * 0.5, 14.25 * 0.5],
                [0.7, 0.85],
                [0.75, 6.75],
            );
            m.disc("paper", at(-5.5, 3.9, 3.75), at(5.5, 3.9, 3.75), 2.5);
            m.rod("metal", at(-6.9, 3.9, 3.75), at(6.9, 3.9, 3.75), 0.5);
        }
        // Same label twice: an arch and a shouldered curve
        "rabs valance" => valance(m, 36., 6., usize::from(second)),
        "rabs valance as cabinet door" => valance(m, 30., 5., 0),
        "valence as cabinet door" => valance(m, 30., 5., 2),
        "valence as cabinet door-2" => valance(m, 36., 5., 3),
        "scalloped drawer" => {
            let mut q = vec![[12., 10.], [-12., 10.]];
            q.extend((0..=36).map(|i| {
                let s = i as f64 / 36.;
                [lerp(-12., 12., s), 1.6 - 1.5 * (PI * s * 6.).sin().abs()]
            }));
            m.face("door", &q, 0., 0.75);
            ring_frame(m, "door", [-10.5, 10.5], [3., 8.7], 0.5, [0.7, 1.]);
        }
        "rabs wine bottle(cabinet door)-set to panel inset" => {
            m.block("wood", [-2.2, 2.2], [0., 11.], [0., 0.6]);
            for y in [2., 8.] {
                m.border(
                    "wood",
                    &rect(-2.2, 2.2, 0.5, 4.4),
                    &rect(-1.55, 1.55, 0.9, 4.),
                    y,
                    y + 0.6,
                );
            }
            let q = [[1.35, 0.4], [1.5, 0.7], [1.5, 7.6], [0.5, 9.8], [0.5, 12.4]];
            knob(m, "bottle", 0., 2.45, &q, 14);
            knob(m, "label", 0., 2.45, &[[1.53, 3.], [1.53, 6.4]], 14);
        }

        // Misc cabinetry
        "bench top for wall bracket" => m.soft("cap", [-18., 18.], [0., 15.], [0., 1.5], 0.6),
        "wall brackets as door for shower bench" => {
            for x in [-12., 12.] {
                m.block("steel", [x - 0.75, x + 0.75], [0., 0.375], [0., 12.]);
                m.block("steel", [x - 0.75, x + 0.75], [0.3, 13.], [11.6, 12.]);
                m.run(
                    "steel",
                    &[[0.3, 1.], [0.3, 2.2], [11., 11.7], [12.2, 11.7]],
                    x - 0.2,
                    x + 0.2,
                );
            }
        }
        "bow back" => {
            m.prism(
                "door",
                &strip([0., -22.], 29.5, 30.25, 1.17, PI - 1.17, 12),
                0.,
                30.,
            );
        }
        "bow back only" => {
            m.prism(
                "door",
                &strip([0., -22.], 29.75, 30., 1.17, PI - 1.17, 12),
                0.,
                30.,
            );
        }
        "bow back cabinet" => {
            let mut q = strip([0., -22.], 29., 30., 1.17, PI - 1.17, 12);
            q.truncate(13);
            let (r, l) = (q[0], q[12]);
            q.extend([[l[0], -6.], [r[0], -6.]]);
            for z in [0., 14.6, 29.25] {
                m.prism("door", &q, z, z + 0.75);
            }
            for s in [-1., 1.] {
                let x = [s * r[0], s * (r[0] - 0.75)];
                m.block("door", span(x[0], x[1]), [-6., r[1] - 0.05], [0.7, 29.3]);
            }
            m.prism(
                "door",
                &strip([0., -22.], 29.25, 29.95, 1.18, PI - 1.18, 12),
                0.7,
                29.3,
            );
        }
        "cabinet box rev 1" => {
            band_box(m, "door", 24., 30., 12.);
            m.block("door", [-11.3, 11.3], [0.2, 11.5], [14.6, 15.35]);
        }
        "dog crate door" => {
            dog_panel(m, 20., 26.);
            m.block("frame", [7.5, 10.], [0.7, 1.1], [12., 14.]);
            m.rod("frame", at(6., 1.2, 13.), at(11.5, 1.2, 13.), 0.25);
        }
        "dog crate panel left" | "dog crate panel right" => {
            let s = if has("left") { -1. } else { 1. };
            dog_panel(m, 14., 26.);
            for z in [4., 22.] {
                m.rod(
                    "frame",
                    at(s * 7., 0.9, z - 1.5),
                    at(s * 7., 0.9, z + 1.5),
                    0.3,
                );
            }
        }
        "dog crate side panel" => dog_panel(m, 24., 26.),
        "face mount stile(for inset cabs)" => m.block("door", [-0.75, 0.75], [0., 0.75], [0., 30.]),
        "garza vanity frame" => {
            for x in [-15., 13.5] {
                for y in [0., 18.] {
                    m.block("frame", [x, x + 1.5], [y, y + 1.5], [0., 33.]);
                }
            }
            for z in [[7., 8.5], [31.5, 33.]] {
                band(m, "frame", [-15., 15.], [0., 19.5], z, 1.45);
            }
        }
        "rabs 3 side veneer" => {
            m.block("panel", [-12., 12.], [23.75, 24.], [0., 30.]);
            for x in [-12., 11.75] {
                m.block("panel", [x, x + 0.25], [0., 23.8], [0., 30.]);
            }
        }
        "rabs side and front veneer" => {
            m.block("panel", [-12., 12.], [23.75, 24.], [0., 30.]);
            m.block("panel", [-12., -11.75], [0., 23.8], [0., 30.]);
        }
        "right side panel" => {
            m.block("panel", [-0.375, 0.375], [0., 24.], [0., 34.5]);
            for y in [[0., 2.5], [21.5, 24.]] {
                m.block("panel", [0.35, 0.75], y, [0., 34.5]);
            }
            for z in [[0., 4.], [32., 34.5]] {
                m.block("panel", [0.35, 0.75], [2.5, 21.5], z);
            }
        }
        "slab side panel euro flush" => m.block("panel", [-0.375, 0.375], [0., 24.75], [0., 34.5]),
        "tray divider" => {
            for x in [-4.5, 0., 4.5] {
                let q = [[0., 0.], [21., 0.], [21., 6.], [18., 12.], [0., 14.]];
                m.run("wood", &q, x - 0.125, x + 0.125);
            }
        }
        "rabs cremeone riser hardware(cabinet door-back face)" => cremone(m, 0),
        "rabs cremone riser hardware center(cabinet door-back face)" => cremone(m, 1),
        "rabs cremone vertical bar(cabinet door)" => cremone(m, 2),
        "beaded rail inset" => {
            m.block("door", [-9., 9.], [0., 0.75], [0., 1.5]);
            m.rod("door", at(-9., 0.7, 1.35), at(9., 0.7, 1.35), 0.16);
        }
        "beaded stile inset" => {
            m.block("door", [-0.75, 0.75], [0., 0.75], [0., 30.]);
            m.rod("door", at(0.6, 0.7, 0.), at(0.6, 0.7, 30.), 0.16);
        }
        "double beaded rail" => {
            m.block("door", [-9., 9.], [0., 0.75], [0., 1.5]);
            for z in [0.15, 1.35] {
                m.rod("door", at(-9., 0.7, z), at(9., 0.7, z), 0.16);
            }
        }
        "fake backsplash or countertop" => m.block("top", [-18., 18.], [0., 0.75], [0., 18.]),
        "cabinet cove panel mold molding" => {
            // The vanity record is the short version of the same section.
            let l = if f.contains("Vanity") { 12. } else { 24. };
            let mut q = vec![[0., 0.], [0.9, 0.], [0.9, 0.2]];
            q.extend((0..=6).map(|i| {
                let (s, k) = (FRAC_PI_2 * i as f64 / 6.).sin_cos();
                [0.8 - 0.55 * s, 0.85 - 0.6 * k]
            }));
            q.extend([[0.25, 1.05], [0., 1.05]]);
            m.run("door", &q, -l, l);
        }

        // Wood parts, blanks and builder tools
        "cabinet door/drawer" => {
            let h = if second { 6. } else { 30. };
            m.block("door", [-9., 9.], [0., 0.75], [0., h]);
            // Center marks help line up a new symbol.
            m.block("dark", [-0.05, 0.05], [0.7, 0.78], [0.5, h - 0.5]);
            m.block(
                "dark",
                [-8.5, 8.5],
                [0.7, 0.78],
                [h * 0.5 - 0.05, h * 0.5 + 0.05],
            );
        }
        "panel" => m.block("panel", [-12., 12.], [0., 0.25], [0., 30.]),
        "blank door(cabinet door" => m.block("panel", [-7.5, 7.5], [0., 0.05], [0., 12.]),
        "countertop(cabinet door)" => m.soft("top", [-9., 9.], [0., 14.], [0., 1.5], 0.3),
        "bwp cross (cabinet door)" => {
            let q = [
                [-1.75, 0.],
                [1.75, 0.],
                [1.75, 10.25],
                [12., 10.25],
                [12., 13.75],
                [1.75, 13.75],
                [1.75, 24.],
                [-1.75, 24.],
                [-1.75, 13.75],
                [-12., 13.75],
                [-12., 10.25],
                [-1.75, 10.25],
            ];
            m.face("mantel", &q, 0., 0.75);
        }
        "rail" => m.run(
            "mantel",
            &[
                [0., 0.],
                [1.5, 0.],
                [1.5, 3.2],
                [1.2, 3.5],
                [0.3, 3.5],
                [0., 3.2],
            ],
            -18.,
            18.,
        ),
        "stile" => m.block("mantel", [-1.75, 1.75], [0., 1.5], [0., 36.]),
        "rabs-door builder-frame rail" => m.block("door", [-13., 13.], [0., 1.75], [0., 5.5]),
        "rabs-door builder-frame stile" => m.block("door", [-2.375, 2.375], [0., 1.75], [0., 80.]),
        "rabs-tool-beveled stile" => {
            m.prism(
                "door",
                &[[-2.375, 0.], [2.375, 0.], [1.875, 1.75], [-1.875, 1.75]],
                0.,
                80.,
            );
        }
        "rabs-tool-beveled top rail" => {
            m.run(
                "door",
                &[[0., 0.], [1.75, 0.5], [1.75, 5.], [0., 5.5]],
                -13.,
                13.,
            );
        }
        "penny door for nightstand" => {
            m.block("door", [-8., 8.], [0., 0.75], [0., 16.]);
            for i in 0..5 {
                for j in 0..5 {
                    let (x, z) = (-6. + i as f64 * 3., 2. + j as f64 * 3.);
                    knob(
                        m,
                        "panel",
                        x,
                        z,
                        &[[1.35, 0.7], [1.35, 0.95], [1.15, 1.05]],
                        12,
                    );
                }
            }
        }
        "penny scallop door(large)" => scallops(m, 24., 28., 4.),
        "penny scallop door(medium)" => scallops(m, 16., 24., 4.),
        "penny scallop door(small)" => scallops(m, 12., 16., 4.),
        "tabitha frame" => {
            photo_frame(m, 20., 24., 0., 2.);
            ring_frame(m, "inlay", [-8.2, 8.2], [1.8, 22.2], 0.3, [0.8, 1.15]);
        }
        "rabs photo frame 1" => photo_frame(m, 11., 14., 1.5, 0.75),
        "rabs photo frame 2" => photo_frame(m, 16., 20., 2.5, 1.),
        "rabs photo frame 4" => photo_frame(m, 24., 18., 0., 1.75),
        "rabs seemless mirror with frame" => {
            ring_frame(m, "frame", [-15., 15.], [0., 36.], 0.5, [0., 1.]);
            m.block("mirror", [-14.55, 14.55], [0.1, 0.6], [0.45, 35.55]);
        }

        // Baths, timber connectors, closets and furniture
        "k724 tub(cabinet door)" => tub_insert(m, 60., 32., 16., true),
        "tub(cabinet door)" => tub_insert(m, 60., 30., 18., false),
        "bath sliding door-2" => bypass(m, 58., 60., 1),
        "bypass bath door" => bypass(m, 58., 58., 0),
        "bypass doors(cabinet door)" => bypass(m, 58., 62., 2),
        "bucket for back(cabinet door)" => {
            saddle(m, 5.5, 5.5, 6.5);
            bolts(m, 2.85, 2.75, &[2., 4.5]);
        }
        "simpson back bracket and bucket(cabinet door)" => {
            saddle(m, 5.5, 5.5, 6.5);
            m.block("steel", [-2.75, 2.75], [-0.19, 0.], [-8., 6.5]);
            for z in [-6., -3.] {
                for x in [-1.4, 1.4] {
                    knob(m, "metal", x, z, &[[0.45, -0.02], [0.45, 0.4]], 6);
                }
            }
        }
        "simpson bracket leg(cabinet door)" => {
            m.block("steel", [-1.5, 1.5], [0., 0.19], [0., 10.]);
            for z in [2., 5., 8.] {
                knob(m, "metal", 0., z, &[[0.45, 0.17], [0.45, 0.55]], 6);
            }
        }
        "simpson bracket plate(cabinet door)" => {
            m.block("steel", [-2.75, 2.75], [0., 5.5], [0., 0.25]);
            for x in [-1.6, 1.6] {
                for y in [1.2, 4.3] {
                    m.prism("metal", &circle(x, y, 0.45, 6), 0.2, 0.6);
                }
            }
        }
        "rabs closet rod corner(cabinet door)" => {
            let path = [at(-12., 11., 0.), at(1., 11., 0.), at(1., 24., 0.)];
            m.tube("metal", &bend(&path, 4.), 0.55, 10);
            rod_end(m, -12., 0.);
            m.disc("metal", at(1., 23.65, 0.), at(1., 24., 0.), 1.3);
        }
        "mattress lower half" => {
            pad(m, "cushion", [-30., 30.], [0., 40.], [0., 11.], 2.5);
            for z in [2.4, 8.6] {
                band(
                    m,
                    "stripe",
                    [-30.08, 30.08],
                    [2.2, 40.08],
                    [z - 0.12, z + 0.12],
                    0.6,
                );
            }
        }
        "pool table(cabinet)" => pool_table(m),
        _ => missing(row),
    });
}
/// A cabinet carcass with an open front.
fn band_box(m: &mut Mesh, slot: &'static str, w: f64, h: f64, d: f64) {
    ring_frame(m, slot, [-w * 0.5, w * 0.5], [0., h], 0.75, [0., d]);
    m.block(
        slot,
        [-w * 0.5 + 0.7, w * 0.5 - 0.7],
        [0., 0.75],
        [0.7, h - 0.7],
    );
}
/// Cremone bolt parts: end guide, center gear case and the plain bar.
fn cremone(m: &mut Mesh, part: usize) {
    let h = if part == 0 { 8. } else { 24. };
    let s = [[-0.35, 0.15], [0.35, 0.15], [0.25, 0.6], [-0.25, 0.6]];
    m.prism("brass", &s, 0., h);
    let guides: &[f64] = match part {
        0 => &[2., 6.],
        1 => &[3., 21.],
        _ => &[2., 12., 22.],
    };
    for z in guides {
        m.block("brass", [-0.8, 0.8], [0., 0.18], [z - 0.6, z + 0.6]);
        m.block("brass", [-0.5, 0.5], [0.1, 0.75], [z - 0.3, z + 0.3]);
    }
    if part == 1 {
        m.block("brass", [-1.1, 1.1], [0., 0.85], [9., 15.]);
        knob(
            m,
            "brass",
            0.,
            12.,
            &[[0.5, 0.8], [0.35, 1.5], [0.9, 1.9], [0.9, 2.3], [0.5, 2.6]],
            14,
        );
    }
}

// Hardware

fn saddle(m: &mut Mesh, w: f64, d: f64, h: f64) {
    let a = w * 0.5;
    m.block("steel", [-a - 0.19, a + 0.19], [0., d], [0., 0.25]);
    for x in [-a - 0.19, a] {
        m.block("steel", [x, x + 0.19], [0., d], [0.2, h]);
    }
}
/// Hexagon heads on both cheeks of a saddle.
fn bolts(m: &mut Mesh, x: f64, y: f64, z: &[f64]) {
    for z in z {
        for s in [-1., 1.] {
            m.tube(
                "metal",
                &[at(s * x, y, *z), at(s * (x + 0.4), y, *z)],
                0.45,
                6,
            );
        }
    }
}
fn nails(m: &mut Mesh, x: f64, y: f64, z: &[f64]) {
    for z in z {
        knob(m, "metal", x, *z, &[[0.16, y - 0.02], [0.16, y + 0.07]], 8);
    }
}
/// A bar pull along x with posts at the given spacing.
fn bar_pull(m: &mut Mesh, l: f64, cc: f64, reach: f64, r: f64) {
    m.rod("metal", at(-l * 0.5, reach, 0.), at(l * 0.5, reach, 0.), r);
    for s in [-0.5, 0.5] {
        m.rod("metal", at(cc * s, 0., 0.), at(cc * s, reach, 0.), r * 0.8);
    }
}
fn flat_pull(m: &mut Mesh, l: f64, cc: f64, reach: f64, t: f64) {
    m.block(
        "metal",
        [-l * 0.5, l * 0.5],
        [reach - t, reach],
        [-t * 0.8, t * 0.8],
    );
    for s in [-0.5, 0.5] {
        m.block(
            "metal",
            [cc * s - t * 0.5, cc * s + t * 0.5],
            [0., reach - t * 0.5],
            [-t * 0.5, t * 0.5],
        );
    }
}
/// Two plates that pinch a glass edge, drawn along +x from the origin.
fn clamp(m: &mut Mesh, w: f64, h: f64) {
    for y in [[-0.45, -0.19], [0.19, 0.45]] {
        m.block("metal", [0., w], y, [-h * 0.5, h * 0.5]);
    }
    m.block(
        "rubber",
        [w * 0.3, w - 0.1],
        [-0.2, 0.2],
        [-h * 0.5 + 0.1, h * 0.5 - 0.1],
    );
    knob(m, "metal", w * 0.6, 0., &[[0.28, 0.42], [0.28, 0.55]], 10);
}
fn glass_bracket(m: &mut Mesh, n: &str, second: bool) {
    let has = |s: &str| n.contains(s);
    let pull = |m: &mut Mesh| {
        // The combined record includes a door pull beside the bracket.
        m.rod("metal", at(5., 2., -4.), at(5., 2., 4.), 0.375);
        for z in [-3., 3.] {
            m.rod("metal", at(5., 0.2, z), at(5., 2., z), 0.3);
        }
    };
    if has("pivot") {
        clamp(m, 3.5, 2.);
        cylinder(m, "metal", at(0.8, 0., 0.9), 1., 0.4);
        m.block("metal", [-0.5, 3.5], [-1., 1.], [1.8, 2.1]);
    } else if has("double hinge") {
        for t in [0., PI] {
            m.place(at(0., 0., 0.), t, |m| {
                m.place(at(0.15, 0., 0.), 0., |m| clamp(m, 2.2, 3.5));
            });
        }
        m.rod("metal", at(0., 0., -1.75), at(0., 0., 1.75), 0.3);
    } else if has("45 degree") {
        let s = if second { -1. } else { 1. };
        m.place(at(0.2, 0., 0.), 0., |m| clamp(m, 2.2, 3.5));
        m.place(at(-0.14, s * 0.14, 0.), s * PI * 0.75, |m| {
            clamp(m, 2.2, 3.5)
        });
        m.rod("metal", at(0., 0., -1.75), at(0., 0., 1.75), 0.35);
    } else if has("60 degree") {
        m.place(at(0.2, 0., 0.), 0., |m| clamp(m, 2., 2.));
        m.place(at(-0.1, 0.17, 0.), PI * 2. / 3., |m| clamp(m, 2., 2.));
        m.rod("metal", at(0., 0., -1.), at(0., 0., 1.), 0.35);
    } else if has("corner") {
        m.place(at(0.45, 0., 0.), 0., |m| clamp(m, 1.8, 2.));
        m.place(at(0., 0.45, 0.), FRAC_PI_2, |m| clamp(m, 1.8, 2.));
        m.block("metal", [-0.45, 0.46], [-0.45, 0.46], [-1., 1.]);
    } else if has("hinge") {
        // Wall plate and glass clamp around one pin
        m.block("metal", [-0.35, -0.1], [-1., 1.], [-1.75, 1.75]);
        m.block("metal", [-0.15, 0.35], [-0.35, 0.35], [-0.9, 0.9]);
        m.place(at(0.25, 0., 0.), 0., |m| clamp(m, 2.2, 3.5));
        if has("34\"") {
            // The name gives the spacing to a second, matching hinge.
            m.place(at(0., 0., 34.), 0., |m| {
                m.block("metal", [-0.35, -0.1], [-1., 1.], [-1.75, 1.75]);
                m.block("metal", [-0.15, 0.35], [-0.35, 0.35], [-0.9, 0.9]);
                m.place(at(0.25, 0., 0.), 0., |m| clamp(m, 2.2, 3.5));
            });
        }
    } else if has("wall bracket") {
        let y = if has("1/2") { 0.5 } else { 0. };
        m.block("metal", [-0.25, 0.], [-1. + y, 1. + y], [-1., 1.]);
        m.block("metal", [-0.05, 0.3], [-0.45, 0.45 + y], [-1., 1.]);
        m.place(at(0.2, 0., 0.), 0., |m| clamp(m, 1.8, 2.));
    } else {
        clamp(m, 2., 2.);
        m.block("metal", [-0.1, 0.4], [-0.45, 0.45], [-1., 1.]);
    }
    if has("(door handle)") {
        pull(m);
    }
}
fn rosette(m: &mut Mesh, slot: &'static str, z: f64, r: f64) {
    knob(m, slot, 0., z, &[[r, 0.], [r, 0.2], [r * 0.82, 0.45]], 20);
    m.rod(slot, at(0., 0.4, z), at(0., 1.4, z), 0.45);
}
fn lever(m: &mut Mesh, slot: &'static str, z: f64, wave: f64) {
    let path: Vec<P3> = (0..=6)
        .map(|i| {
            let s = i as f64 / 6.;
            at(-0.4 + 4.8 * s, 1.75, z + wave * (PI * s * 1.5).sin())
        })
        .collect();
    m.pipe(slot, &path, |i| 0.42 - i as f64 * 0.03, 8, false);
}
fn smart_lock(m: &mut Mesh, n: &str) {
    let inside = n.contains("interior");
    if n.contains("ultraloq") {
        // Lever and electronics share one tall case.
        pad_front(m, "metal", [-1.4, 1.4], [0., 6.6], 0.9);
        if inside {
            m.block("dark", [-1.1, 1.1], [0.85, 1.], [2.9, 6.2]);
            m.block("metal", [-0.6, 0.6], [0.95, 1.5], [4.2, 4.5]);
        } else {
            m.block("dark", [-1., 1.], [0.85, 0.98], [3., 6.2]);
            knob(m, "display", 0., 4.6, &[[0.55, 0.95], [0.55, 1.04]], 16);
        }
        m.rod("metal", at(0., 0.8, 1.4), at(0., 1.7, 1.4), 0.45);
        return lever(m, "metal", 1.4, 0.);
    }
    let gap = if n.contains("offset") { 5.5 } else { 4. };
    let z = gap + 1.3;
    if inside {
        pad_front(m, "metal", [-1.4, 1.4], [z, z + 6.5], 1.4);
        m.block("dark", [-1.1, 1.1], [1.35, 1.45], [z + 2.4, z + 6.1]);
        m.block("metal", [-0.7, 0.7], [1.35, 2.], [z + 1., z + 1.3]);
    } else {
        pad_front(m, "metal", [-1.4, 1.4], [z, z + 5.], 0.8);
        m.block("dark", [-1.05, 1.05], [0.75, 0.86], [z + 1.7, z + 4.7]);
        for i in 0..10 {
            let (x, k) = (-0.4 + (i % 2) as f64 * 0.8, z + 2. + (i / 2) as f64 * 0.58);
            m.block(
                "display",
                [x - 0.2, x + 0.2],
                [0.84, 0.91],
                [k - 0.15, k + 0.15],
            );
        }
        knob(m, "metal", 0., z + 0.85, &[[0.4, 0.75], [0.4, 1.]], 14);
        m.block("dark", [-0.04, 0.04], [0.98, 1.02], [z + 0.65, z + 1.05]);
    }
    rosette(m, "metal", 1.3, 1.3);
    lever(m, "metal", 1.3, 0.);
}
fn iron_set(m: &mut Mesh, n: &str) {
    let inside = n.contains("interior");
    let push = n.contains("push plate");
    let h = if push { 14. } else { 9. };
    // The plate has pointed ends and visible square nail heads.
    let q = [
        [-1.4, 1.2],
        [0., 0.],
        [1.4, 1.2],
        [1.4, h - 1.2],
        [0., h],
        [-1.4, h - 1.2],
    ];
    m.face("frame", &q, 0., 0.2);
    for z in [1.4, h - 1.4] {
        bevel(
            m,
            "frame",
            [-0.25, 0.25],
            [z - 0.25, z + 0.25],
            [0.15, 0.25, 0.4],
            0.15,
        );
    }
    if push {
        let path = [
            at(0., 0.1, 3.),
            at(0., 1.9, 4.),
            at(0., 1.9, 10.),
            at(0., 0.1, 11.),
        ];
        m.tube("frame", &bend(&path, 0.8), 0.35, 8);
        if !inside {
            m.block("frame", [-0.5, 0.5], [0.15, 1.6], [11.3, 11.55]);
        }
    } else {
        m.rod("frame", at(0., 0.1, 5.5), at(0., 1.8, 5.5), 0.4);
        lever(m, "frame", 5.5, 0.3);
        if inside {
            m.block("frame", [-0.55, 0.55], [0.15, 0.8], [2.6, 2.85]);
        } else {
            knob(m, "dark", 0., 2.7, &[[0.25, 0.15], [0.25, 0.24]], 10);
            m.block("dark", [-0.1, 0.1], [0.15, 0.24], [2., 2.65]);
        }
    }
}

fn hardware(c: &mut Catalog<'_>, row: Row, n: &str) {
    let f = row.folder;
    let second = twin(row);
    if f.contains("Hardware/Brackets") {
        let note = "Generic glass fitting for 3/8 inch glass. Confirm size, load and cutouts with the glass supplier";
        let it = entry(row, GLAZING, note, 45.).raised(12.);
        return put(c, it, &[], |m| glass_bracket(m, n, second));
    }
    let entry_set = f.contains("Entry Hardware");
    let interior = f.contains("Door Knobs/");
    let steel = f.contains("Hardware and Brackets-RD") || f.contains("3D HARDWARE");
    let (category, note, cost, z) = if steel {
        (STEEL, "Visual connector with approximate size and holes. Not for structural design or fastener schedules", 25., 0.)
    } else if entry_set {
        (LOCKS, "One side of a generic lockset. Original design without maker logos or working electronics", 180., 34.)
    } else if interior {
        (
            LOCKS,
            "One side of an interior lockset. Original design with a typical size",
            40.,
            36.,
        )
    } else if f.contains("Shower") {
        (
            GLAZING,
            "Generic shower hardware for 3/8 inch glass. Original design",
            60.,
            36.,
        )
    } else if n == "picture frame matting" || n == "hook" || n == "medallion" {
        (
            "Hardware/Decorative",
            "Original decorative part with a typical size",
            30.,
            48.,
        )
    } else if f.contains("Refrigerator") || has_any(n, &["appliance", "sub zero"]) {
        (
            PULLS,
            "Appliance pull of an original design. Confirm the mounting holes",
            75.,
            30.,
        )
    } else {
        (
            PULLS,
            "Original profile from the public name. Typical size, not the maker's drawing",
            15.,
            30.,
        )
    };
    let it = entry(row, category, note, cost).raised(z);
    let brass = [("metal", "metal-gold")];
    let black = [("metal", "metal-black")];
    let bronze = [("metal", "metal-bronze")];
    let brushed = [("metal", "metal-brushed")];
    let paint: &[Paint] = match n {
        "heavy gold cabinet pull"
        | "cp10 dual tone pull"
        | "k-16262 margaux knob cabinet hardware" => &brass,
        "bungalow knob" | "traditional pull" | "rabs heritage toggle knob" => &bronze,
        "cubic knob"
        | "rectangle pull horizontal"
        | "ghielmetti knob"
        | "ghielmetti handle"
        | "ghielmetti handle offset" => &black,
        "medallion" => &[("mantel", "trim-white")],
        _ if entry_set || interior => &brushed,
        _ => &[],
    };
    put(c, it, paint, |m| {
        // Small turned knobs: radius and distance from the drawer face
        let turned: Option<&[P2]> = match n {
            "bungalow knob" => Some(&[
                [0.4, 0.],
                [0.3, 0.45],
                [0.62, 0.7],
                [0.62, 0.85],
                [0.45, 1.05],
                [0., 1.1],
            ]),
            "cylindrical knob" => Some(&[[0.25, 0.], [0.25, 0.3], [0.5, 0.3], [0.5, 1.2]]),
            "k-10575 devonshire cabinet knob" => Some(&[
                [0.45, 0.],
                [0.45, 0.12],
                [0.22, 0.3],
                [0.22, 0.55],
                [0.6, 0.75],
                [0.66, 0.9],
                [0.4, 1.1],
                [0., 1.15],
            ]),
            "k-11284 forte cabinet knob" => Some(&[
                [0.35, 0.],
                [0.2, 0.25],
                [0.2, 0.6],
                [0.62, 0.95],
                [0.55, 1.1],
                [0., 1.12],
            ]),
            "k-11575 loure knob" => Some(&[
                [0.3, 0.],
                [0.3, 0.6],
                [0.55, 0.95],
                [0.55, 1.1],
                [0.42, 1.1],
                [0.35, 1.],
                [0., 1.],
            ]),
            "k-13126 pinstripe knob" => Some(&[
                [0.3, 0.],
                [0.3, 0.45],
                [0.6, 0.5],
                [0.6, 0.6],
                [0.54, 0.65],
                [0.6, 0.7],
                [0.6, 0.8],
                [0.54, 0.85],
                [0.6, 0.9],
                [0.55, 1.05],
            ]),
            "k-14484 purist, stillness, cabinet knob" => {
                Some(&[[0.2, 0.], [0.2, 0.7], [0.48, 0.7], [0.48, 1.]])
            }
            "ghielmetti knob" => Some(&[
                [0.7, 0.],
                [0.7, 0.15],
                [0.35, 0.2],
                [0.35, 0.7],
                [0.7, 0.85],
                [0.7, 1.05],
            ]),
            _ => None,
        };
        if let Some(q) = turned {
            return knob(m, "metal", 0., 0., q, 18);
        }
        match n {
            // Cabinet knobs
            "crystal knob" => {
                knob(
                    m,
                    "metal",
                    0.,
                    0.,
                    &[[0.4, 0.], [0.4, 0.12], [0.25, 0.5]],
                    14,
                );
                knob(
                    m,
                    "crystal",
                    0.,
                    0.,
                    &[[0.3, 0.45], [0.68, 0.8], [0.68, 1.], [0.4, 1.3]],
                    8,
                );
            }
            "glass knob" => {
                knob(m, "metal", 0., 0., &[[0.35, 0.], [0.25, 0.5]], 14);
                knob(
                    m,
                    "crystal",
                    0.,
                    0.,
                    &[
                        [0.25, 0.45],
                        [0.55, 0.65],
                        [0.65, 0.95],
                        [0.5, 1.25],
                        [0., 1.38],
                    ],
                    16,
                );
            }
            "cubic knob" => {
                m.rod("metal", at(0., 0., 0.), at(0., 0.55, 0.), 0.2);
                m.block("metal", [-0.5, 0.5], [0.5, 1.2], [-0.5, 0.5]);
            }
            "soft square knob" => {
                m.rod("metal", at(0., 0., 0.), at(0., 0.55, 0.), 0.22);
                let ring = |e: f64, y: f64| -> Vec<P3> {
                    rounded(-0.6 + e, 0.6 - e, -0.6 + e, 0.6 - e, 0.22, 3)
                        .iter()
                        .map(|p| [p[0], y, p[1]])
                        .collect()
                };
                m.loft(
                    "metal",
                    &[
                        ring(0.1, 0.5),
                        ring(0., 0.65),
                        ring(0., 0.95),
                        ring(0.15, 1.1),
                    ],
                    false,
                );
            }
            "egg knob small horizontal" => {
                m.rod("metal", at(0., 0., 0.), at(0., 0.6, 0.), 0.2);
                let path: Vec<P3> = (0..=8)
                    .map(|i| at(lerp(-0.7, 0.7, i as f64 / 8.), 0.9, 0.))
                    .collect();
                let r = |i: usize| 0.42 * (PI * (i as f64 + 0.35) / 9.).sin().sqrt();
                m.pipe("metal", &path, r, 12, false);
            }
            "k-16262 margaux knob cabinet hardware" => {
                knob(
                    m,
                    "metal",
                    0.,
                    0.,
                    &[[0.45, 0.], [0.22, 0.25], [0.22, 0.6]],
                    14,
                );
                let ring = |k: f64, y: f64| -> Vec<P3> {
                    circle(0., 0., 1., 18)
                        .iter()
                        .map(|p| [p[0] * 0.78 * k, y, p[1] * 0.5 * k])
                        .collect()
                };
                m.loft(
                    "metal",
                    &[
                        ring(0.5, 0.55),
                        ring(1., 0.75),
                        ring(0.95, 0.95),
                        ring(0.5, 1.1),
                    ],
                    false,
                );
            }
            "k-522 memoirs stately cabinet knob" => {
                knob(m, "metal", 0., 0., &[[0.3, 0.], [0.22, 0.55]], 12);
                for (e, y) in [
                    (0.62, [0.5, 0.75]),
                    (0.5, [0.72, 0.9]),
                    (0.36, [0.88, 1.05]),
                ] {
                    m.block("metal", [-e, e], y, [-e, e]);
                }
            }
            "k-73155 composed\u{ae} cabinet knob" => {
                m.block("metal", [-0.2, 0.2], [0., 0.75], [-0.2, 0.2]);
                m.block("metal", [-0.75, 0.75], [0.7, 1.05], [-0.22, 0.22]);
            }
            "rabs heritage toggle knob" => {
                knob(
                    m,
                    "metal",
                    0.,
                    0.,
                    &[[0.5, 0.], [0.5, 0.12], [0.25, 0.3], [0.25, 0.9]],
                    14,
                );
                let path: Vec<P3> = (0..=6)
                    .map(|i| at(lerp(-1.2, 1.2, i as f64 / 6.), 1.05, 0.))
                    .collect();
                m.pipe(
                    "metal",
                    &path,
                    |i| 0.18 + 0.05 * (i as f64 - 3.).abs(),
                    10,
                    false,
                );
            }

            // Cabinet pulls
            "3\" finger pull downward"
            | "3\" finger pull upward facing"
            | "3\" finger pull side" => {
                let q = [
                    [0., 0.],
                    [0.1, 0.],
                    [0.1, 0.9],
                    [1.1, 0.9],
                    [1.1, 0.3],
                    [1.2, 0.3],
                    [1.2, 1.],
                    [0., 1.],
                ];
                if n.ends_with("side") {
                    let q = q.map(|p| [p[1], p[0]]);
                    m.prism("metal", &q, 0., 3.);
                } else if n.ends_with("downward") {
                    m.run("metal", &q, -1.5, 1.5);
                } else {
                    m.run("metal", &q.map(|p| [p[0], 1. - p[1]]), -1.5, 1.5);
                }
            }
            "cp04v bar pull" => {
                // The V in the label is read as a vertical pull.
                m.rod("metal", at(0., 1.3, 0.), at(0., 1.3, 7.5), 0.22);
                for z in [1.25, 6.25] {
                    m.rod("metal", at(0., 0., z), at(0., 1.3, z), 0.18);
                }
            }
            "cp10 dual tone pull" => {
                bar_pull(m, 6.5, 5., 1.3, 0.2);
                for x in [-3.4, 2.4] {
                    m.rod("dark", at(x, 1.3, 0.), at(x + 1., 1.3, 0.), 0.27);
                }
            }
            "ghielmetti handle" => flat_pull(m, 7., 5., 1.4, 0.35),
            "ghielmetti handle offset" => {
                m.block("metal", [-3.5, 3.5], [1.05, 1.4], [0.6, 1.2]);
                for x in [-2.5, 2.5] {
                    m.block("metal", [x - 0.18, x + 0.18], [0., 1.2], [-0.2, 0.2]);
                    m.block("metal", [x - 0.18, x + 0.18], [0.85, 1.2], [-0.2, 0.9]);
                }
            }
            "heavy gold cabinet pull" => {
                bar_pull(m, 7., 5., 1.5, 0.36);
                for x in [-2.5, 2.5] {
                    knob(
                        m,
                        "metal",
                        x,
                        0.,
                        &[[0.6, 0.], [0.6, 0.15], [0.35, 0.35]],
                        16,
                    );
                }
                for x in [-3.6, 3.6] {
                    m.ball("metal", at(x, 1.5, 0.), 0.46);
                }
            }
            "mels pull" => arch_pull(m, 4., 1.1, 0.24, false),
            // Same label twice: a round bow and a flat strap, both 7 inches
            "mels pull-7\"" => arch_pull(m, 7., 1.3, 0.24, second),
            "pullm476" => {
                flat_pull(m, 5.75, 5., 1.25, 0.28);
                for x in [-2.5, 2.5] {
                    m.block("metal", [x - 0.4, x + 0.4], [0., 0.12], [-0.4, 0.4]);
                }
            }
            "rectangle pull horizontal" => {
                ring_frame(m, "metal", [-3., 3.], [0., 1.4], 0.3, [0.8, 1.1]);
                for x in [-2.5, 2.5] {
                    m.block("metal", [x - 0.15, x + 0.15], [0., 0.85], [1.1, 1.4]);
                }
            }
            "traditional pull" => {
                for s in [-1., 1.] {
                    knob(
                        m,
                        "metal",
                        s * 1.5,
                        0.,
                        &[[0.55, 0.], [0.55, 0.12], [0.25, 0.3], [0.25, 0.7]],
                        14,
                    );
                }
                // A drop bail hangs between the two posts.
                let bail: Vec<P3> = (0..=10)
                    .map(|i| {
                        let (s, k) = (PI * i as f64 / 10.).sin_cos();
                        at(1.5 * k, 0.65 + 0.25 * s, -1.3 * s)
                    })
                    .collect();
                m.pipe(
                    "metal",
                    &bail,
                    |i| 0.13 + 0.09 * (PI * i as f64 / 10.).sin(),
                    8,
                    false,
                );
            }
            "rabs blank cabinet door handle" => {
                m.block("metal", [-0.25, 0.25], [0., 0.1], [-0.25, 0.25])
            }
            "tabitha door handle" => {
                m.rod("metal", at(0., 1.4, 0.), at(0., 1.4, 6.), 0.25);
                for z in [0.6, 5.4] {
                    knob(
                        m,
                        "metal",
                        0.,
                        z,
                        &[[0.5, 0.], [0.5, 0.15], [0.22, 0.35], [0.22, 1.4]],
                        12,
                    );
                }
                for z in [0., 6.] {
                    m.ball("metal", at(0., 1.4, z), 0.38);
                }
            }
            "rabs cremeone door handle" => {
                m.block("metal", [-0.8, 0.8], [0., 0.6], [0., 5.]);
                knob(m, "metal", 0., 2.5, &[[0.45, 0.55], [0.35, 1.2]], 14);
                let path = [
                    at(-0.2, 1.35, 2.5),
                    at(1., 1.45, 2.5),
                    at(2.2, 1.6, 2.3),
                    at(3.2, 1.6, 2.1),
                ];
                m.pipe("metal", &path, |i| [0.34, 0.26, 0.24, 0.36][i], 10, false);
            }
            "rabs exposed hinge for inset doors" => {
                for x in [[-0.95, -0.12], [0.12, 0.95]] {
                    m.block("metal", x, [0., 0.1], [0., 2.5]);
                }
                m.rod("metal", at(0., 0.14, 0.), at(0., 0.14, 2.5), 0.17);
                for z in [-0.12, 2.62] {
                    m.ball("metal", at(0., 0.14, z), 0.2);
                }
                for x in [-0.55, 0.55] {
                    nails(m, x, 0.1, &[0.5, 2.]);
                }
            }

            // Appliance and shower pulls
            "rabs sub zero handle" => {
                m.rod("metal", at(0., 2.4, 0.), at(0., 2.4, 40.), 0.56);
                for z in [3., 37.] {
                    m.rod("metal", at(0., 0., z), at(0., 2.4, z), 0.45);
                    knob(m, "metal", 0., z, &[[0.8, 0.], [0.8, 0.2]], 14);
                }
            }
            // The 8 is read as the spacing between posts.
            "appliance handle 8" => bar_pull(m, 10., 8., 2., 0.4),
            "cafe drawer handle" => {
                bar_pull(m, 30., 26., 2.2, 0.42);
                for x in [-15., 14.] {
                    m.rod("accent", at(x, 2.2, 0.), at(x + 1., 2.2, 0.), 0.5);
                }
            }
            "cafe drawer minus handle" => {
                // Drawer face with bare posts, ready for another pull
                bevel(
                    m,
                    "appliance",
                    [-17.875, 17.875],
                    [0., 14.],
                    [0., 1.25, 1.5],
                    0.25,
                );
                for x in [-13., 13.] {
                    knob(m, "metal", x, 11.5, &[[0.4, 1.45], [0.4, 1.8]], 12);
                }
            }
            "bar pull handle" => {
                m.rod("metal", at(0., 2.2, 0.), at(0., 2.2, 12.), 0.4);
                for z in [2., 10.] {
                    m.rod("metal", at(0., 0., z), at(0., 2.2, z), 0.3);
                }
            }
            "bar pull handle w bell brackets" => {
                m.rod("metal", at(0., 2.2, 0.), at(0., 2.2, 12.), 0.4);
                for z in [2., 10.] {
                    knob(
                        m,
                        "metal",
                        0.,
                        z,
                        &[[0.95, 0.], [0.9, 0.2], [0.5, 0.6], [0.32, 1.1], [0.32, 2.2]],
                        16,
                    );
                }
            }
            "shower door handle" => {
                // Back-to-back loop through the glass
                for s in [-1., 1.] {
                    let path = [
                        at(0., s * 0.19, 0.),
                        at(0., s * 2.2, 0.),
                        at(0., s * 2.2, 8.),
                        at(0., s * 0.19, 8.),
                    ];
                    m.tube("metal", &bend(&path, 0.8), 0.375, 10);
                }
                for z in [0., 8.] {
                    m.disc("metal", at(0., -0.3, z), at(0., 0.3, z), 0.6);
                }
            }
            "shower channel" => {
                let q = [
                    [-0.5, 0.],
                    [0.5, 0.],
                    [0.5, 0.75],
                    [0.38, 0.75],
                    [0.38, 0.12],
                    [-0.38, 0.12],
                    [-0.38, 0.75],
                    [-0.5, 0.75],
                ];
                m.run("metal", &q, -18., 18.);
            }

            // Door knobs and locks
            "flat round bed & bath (small)"
            | "round bed and bath (key)"
            | "round bed and bath (lock)"
            | "round hall and closet" => {
                let flat = n.starts_with("flat");
                rosette(m, "metal", 0., if flat { 1.1 } else { 1.3 });
                let q: &[P2] = if flat {
                    &[[0.5, 1.2], [1., 1.4], [1., 2.1], [0.9, 2.2]]
                } else {
                    &[
                        [0.5, 1.2],
                        [0.9, 1.4],
                        [1.15, 1.9],
                        [1.05, 2.4],
                        [0.7, 2.65],
                    ]
                };
                knob(m, "metal", 0., 0., q, 22);
                if n.ends_with("(key)") {
                    knob(m, "accent", 0., 0., &[[0.42, 2.6], [0.42, 2.72]], 14);
                    m.block("dark", [-0.05, 0.05], [2.7, 2.75], [-0.25, 0.25]);
                } else if n.ends_with("(lock)") {
                    m.block("accent", [-0.35, 0.35], [2.6, 3.], [-0.08, 0.08]);
                } else if flat {
                    knob(m, "accent", 0., 0., &[[0.12, 2.15], [0.12, 2.3]], 10);
                }
            }
            "generic lever" => {
                rosette(m, "metal", 0., 1.3);
                lever(m, "metal", 0., 0.);
            }
            "schlage accent lever" => {
                rosette(m, "metal", 0., 1.35);
                lever(m, "metal", 0., 0.4);
                m.ball("metal", at(0., 1.65, 0.), 0.55);
            }
            _ if n.contains("ultraloq") || n.contains("smartentry") => smart_lock(m, n),
            _ if n.starts_with("wrought iron") => iron_set(m, n),

            // Decorative parts
            "picture frame matting" => {
                ring_frame(m, "label", [-8., 8.], [0., 20.], 2.5, [0., 0.06])
            }
            "hook" => {
                knob(
                    m,
                    "metal",
                    0.,
                    2.2,
                    &[[0.8, 0.], [0.8, 0.2], [0.5, 0.35]],
                    16,
                );
                let path = [
                    at(0., 0.2, 2.2),
                    at(0., 1., 2.),
                    at(0., 1.2, 0.6),
                    at(0., 1.9, 0.2),
                    at(0., 2.5, 0.8),
                    at(0., 2.5, 1.5),
                ];
                m.tube("metal", &path, 0.2, 8);
                m.ball("metal", at(0., 2.5, 1.6), 0.32);
            }
            "medallion" => {
                let q = [
                    [6., 0.],
                    [6., 0.5],
                    [5.4, 0.9],
                    [4.8, 0.6],
                    [2.4, 0.6],
                    [2., 1.],
                    [1.2, 1.3],
                    [0., 1.4],
                ];
                knob(m, "mantel", 0., 6., &q, 28);
                for i in 0..12 {
                    let (s, k) = (TAU * i as f64 / 12.).sin_cos();
                    blade(
                        m,
                        "mantel",
                        at(2. * k, 0.65, 6. + 2. * s),
                        at(4.8 * k, 0.65, 6. + 4.8 * s),
                        1.1,
                    );
                }
            }

            // Structural connectors
            "bolt washer" => {
                let (o, i) = (circle(0., 0., 0.75, 20), circle(0., 0., 0.3, 20));
                m.border("steel", &o, &i, 0., 0.12);
                m.tube("metal", &[at(0., 0.1, 0.), at(0., 0.5, 0.)], 0.45, 6);
            }
            "simpson a35" => {
                m.block("steel", [0., 1.44], [0., 0.06], [0., 4.5]);
                m.block("steel", [0., 0.06], [0., 1.44], [0., 4.5]);
                nails(m, 0.9, 0.06, &[0.6, 1.7, 2.8, 3.9]);
            }
            "simpson h2" => {
                // Twisted tie drawn as two offset straps and a bent leg
                m.block("steel", [-0.8, 0.8], [0., 0.06], [0., 3.2]);
                m.block("steel", [0.74, 0.8], [0., 1.6], [2.4, 6.]);
                strap(m, "steel", [0., 2.8], [0.77, 4.6], 0.9, [0., 0.06]);
                nails(m, -0.4, 0.06, &[0.5, 1.4, 2.3]);
                nails(m, 0.35, 0.06, &[0.9, 1.8]);
            }
            "simpson hdu14" => {
                m.block("steel", [-1.5, 1.5], [0., 0.11], [0., 18.7]);
                for x in [-1.5, 1.39] {
                    m.run(
                        "steel",
                        &[[0.05, 0.], [3.5, 0.], [3.5, 2.5], [0.05, 7.5]],
                        x,
                        x + 0.11,
                    );
                }
                m.block("steel", [-1.45, 1.45], [0.05, 3.5], [1.6, 2.1]);
                m.prism("metal", &circle(0., 1.7, 0.85, 6), 2.05, 3.);
                m.rod("metal", at(0., 1.7, -2.), at(0., 1.7, 4.), 0.5);
                for i in 0..9 {
                    let x = if i % 2 == 0 { -0.75 } else { 0.75 };
                    nails(m, x, 0.11, &[8.4 + i as f64 * 1.1]);
                }
            }
            "simpson lus210" => hanger(m, 1.56, 7.8, 1.75, false),
            "hucq412" => hanger(m, 3.56, 11., 3., true),
            "simpson gh46-6" => hanger(m, 3.56, 6., 3., false),
            "simpson eccq66" => {
                // End column cap: beam seat above, column straps below
                saddle(m, 5.5, 7.5, 7.);
                for x in [-2.94, 2.75] {
                    m.block("steel", [x, x + 0.19], [1., 6.5], [-6.5, 0.05]);
                }
                bolts(m, 2.9, 3.75, &[-4.5, -2., 3., 5.5]);
            }
            "rabs custom beam flange" => {
                m.block("steel", [-6., 6.], [0., 0.375], [0., 10.]);
                m.block("steel", [-0.19, 0.19], [0.3, 6.], [0., 10.]);
                for x in [-4.2, 4.2] {
                    for z in [2., 5., 8.] {
                        knob(m, "metal", x, z, &[[0.6, 0.35], [0.6, 0.8]], 6);
                    }
                }
            }
            "simpson\u{ae} cc bucket" => {
                saddle(m, 5.5, 11., 6.5);
                for y in [2.5, 8.5] {
                    bolts(m, 2.9, y, &[2.5, 4.8]);
                }
            }
            "simpson\u{ae} cc flange" => {
                // The pair of straps below a column cap
                m.block("steel", [-2.94, 2.94], [0., 5.5], [7., 7.25]);
                for x in [-2.94, 2.75] {
                    m.block("steel", [x, x + 0.19], [0., 5.5], [0., 7.05]);
                }
                bolts(m, 2.9, 2.75, &[2., 5.]);
            }
            _ => missing(row),
        }
    });
}
fn has_any(n: &str, words: &[&str]) -> bool {
    words.iter().any(|w| n.contains(w))
}
/// A bow pull. The strap version has a flat rectangular section.
fn arch_pull(m: &mut Mesh, l: f64, reach: f64, r: f64, flat: bool) {
    let y = |s: f64| reach * (PI * s).sin().powf(0.6);
    if flat {
        let outer = (0..=12).map(|i| {
            let s = i as f64 / 12.;
            [lerp(-l * 0.5, l * 0.5, s), y(s) + r]
        });
        let inner = (0..=12).rev().map(|i| {
            let s = i as f64 / 12.;
            [lerp(-l * 0.5 + r * 1.5, l * 0.5 - r * 1.5, s), y(s) * 0.86]
        });
        let q: Vec<P2> = outer.chain(inner).collect();
        m.prism("metal", &q, 0., 0.7);
    } else {
        let path: Vec<P3> = (0..=14)
            .map(|i| {
                let s = i as f64 / 14.;
                at(lerp(-l * 0.5, l * 0.5, s), y(s), 0.)
            })
            .collect();
        m.tube("metal", &path, r, 8);
        for x in [-l * 0.5, l * 0.5] {
            knob(m, "metal", x, 0., &[[r * 1.8, 0.], [r * 1.5, 0.15]], 12);
        }
    }
}
/// A U-shaped joist hanger. Concealed flanges turn in behind the beam.
fn hanger(m: &mut Mesh, w: f64, h: f64, d: f64, concealed: bool) {
    let (a, t) = (w * 0.5, 0.08);
    m.block("steel", [-a - t, a + t], [0., d], [0., t]);
    for s in [-1., 1.] {
        let x = [s * a, s * (a + t)];
        m.block("steel", span(x[0], x[1]), [0., d], [t * 0.5, h]);
        let x = if concealed {
            [s * a, s * (a - 1.2)]
        } else {
            [s * a, s * (a + 1.4)]
        };
        m.block("steel", span(x[0], x[1]), [0., t], [0.4, h]);
        let x = (x[0] + x[1]) * 0.5;
        let z = spread(1.2, h - 0.8, 1.6);
        nails(m, x, t, &z);
    }
}
