//! Original procedural finishes for the X18 material, 3D cladding, material
//! region and backdrop entries.
//!
//! Colors, coursing and sizes follow the public label and folder. No source
//! image or note is used. Known approximations:
//!  * Numbered labels say nothing about their look, so each series steps
//!    through a planned set of tones and formats.
//!  * Truncated labels ("Fabric Pique Casp") use the most likely color.
//!  * Photographs, paintings and character prints are abstract stand-ins.
//!  * Plaids are two-tone checks. Arabesque, star, fan and picket tiles use
//!    the nearest supported tile shape.
//!  * Equal designs are not altered to look different. Two labels for one
//!    material, such as "Nickel" in two folders, share every setting.
//!  * See-through joints and grout are drawn as dark open joints.
//!  * Material thickness, such as the 1/8 inch lattice layers, is not stored.
//!  * Cladding and regions are deep relief finishes, not extruded geometry.
//!    Only lattice, mesh and chain link have real see-through openings.

use super::{
    inventory::{rows, Row},
    json::{Owned, PlanEdit},
};
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};

type Size = (f64, f64);

enum Value {
    Num(f64),
    Text(String),
    Flag(bool),
    List(Vec<String>),
}

struct Look {
    category: &'static str,
    color: String,
    texture: &'static str,
    tile: Size,
    rough: f64,
    metal: f64,
    bump: f64,
    opacity: f64,
    angle: f64,
    class: &'static str,
    glow: f64,
    seed: Option<u32>,
    tint: String,
    params: Vec<(&'static CStr, Value)>,
}

impl Look {
    fn num(mut self, key: &'static CStr, value: f64) -> Self {
        self.params.push((key, Value::Num(value)));
        self
    }
    fn text(mut self, key: &'static CStr, value: impl Into<String>) -> Self {
        self.params.push((key, Value::Text(value.into())));
        self
    }
    fn flag(mut self, key: &'static CStr, value: bool) -> Self {
        self.params.push((key, Value::Flag(value)));
        self
    }
    fn list(mut self, key: &'static CStr, value: Vec<String>) -> Self {
        self.params.push((key, Value::List(value)));
        self
    }
    fn metal(mut self, value: f64) -> Self {
        self.metal = value;
        self
    }
    fn opacity(mut self, value: f64) -> Self {
        self.opacity = value;
        self
    }
    fn angle(mut self, value: f64) -> Self {
        self.angle = value;
        self
    }
    fn class(mut self, value: &'static str) -> Self {
        self.class = value;
        self
    }
    fn glow(mut self, value: f64) -> Self {
        self.glow = value;
        self
    }
    fn category(mut self, value: &'static str) -> Self {
        self.category = value;
        self
    }
}

fn look(
    category: &'static str,
    color: impl Into<String>,
    texture: &'static str,
    tile: Size,
    rough: f64,
    bump: f64,
) -> Look {
    Look {
        category,
        color: color.into(),
        texture,
        tile,
        rough,
        metal: 0.,
        bump,
        opacity: 1.,
        angle: 0.,
        class: "",
        glow: 0.,
        seed: None,
        tint: "#ffffff".into(),
        params: Vec::new(),
    }
}

fn flat(category: &'static str, color: impl Into<String>, rough: f64) -> Look {
    look(category, color, "", (48., 48.), rough, 0.)
}

// Color helpers.

fn channels(hex: &str) -> [f64; 3] {
    let part = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).expect("hex color"));
    [part(1), part(3), part(5)]
}

fn hex(c: [f64; 3]) -> String {
    let b = c.map(|x| x.round().clamp(0., 255.) as u8);
    format!("#{:02x}{:02x}{:02x}", b[0], b[1], b[2])
}

fn shade(color: &str, scale: f64) -> String {
    hex(channels(color).map(|x| (x * scale).clamp(8., 250.)))
}

fn blend(a: &str, b: &str, t: f64) -> String {
    let (a, b) = (channels(a), channels(b));
    hex([0, 1, 2].map(|i| a[i] * (1. - t) + b[i] * t))
}

/// Five related tones for individual stones, bricks or chips.
fn family(color: &str) -> Vec<String> {
    vec![
        color.to_string(),
        shade(color, 0.86),
        shade(color, 1.1),
        blend(color, "#8c7a62", 0.22),
        blend(color, "#8b9094", 0.2),
    ]
}

/// A saturated swatch for color-coded tags.
fn hue(degrees: f64, light: f64) -> String {
    hex([0., 240., 120.].map(|offset: f64| {
        let wave = ((degrees + offset).to_radians().cos() + 1.) / 2.;
        (light * 255.) * (0.35 + 0.65 * wave)
    }))
}

fn pick<T: Copy>(list: &[T], n: usize) -> T {
    list[n % list.len()]
}

/// Step through the first list, then change the second and start over.
fn matrix<A: Copy, B: Copy>(a: &[A], b: &[B], n: usize) -> (A, B) {
    let n = n.saturating_sub(1);
    (pick(a, n), pick(b, n / a.len()))
}

// Label parsing.

const COLORS: &[(&str, &str)] = &[
    ("beige", "#cdb997"),
    ("beig", "#cdb997"),
    ("black", "#2b2a2a"),
    ("blac", "#2b2a2a"),
    ("charcoal", "#434446"),
    ("grey", "#8f8f8c"),
    ("gray", "#8f8f8c"),
    ("gre", "#8f8f8c"),
    ("gr", "#8f8f8c"),
    ("white", "#ebe8e0"),
    ("whit", "#ebe8e0"),
    ("wh", "#ebe8e0"),
    ("ivory", "#e9e0c9"),
    ("cream", "#e6dac0"),
    ("creme", "#e6dac0"),
    ("crea", "#e6dac0"),
    ("cr", "#e6dac0"),
    ("bone", "#ded5c0"),
    ("buff", "#c9ae86"),
    ("bu", "#c9ae86"),
    ("tan", "#bd9f75"),
    ("taupe", "#8f8071"),
    ("caramel", "#b5814c"),
    ("brown", "#765138"),
    ("brow", "#765138"),
    ("br", "#765138"),
    ("chocolate", "#4e3323"),
    ("red", "#9c4031"),
    ("re", "#9c4031"),
    ("rust", "#99502d"),
    ("rusty", "#8d4b2b"),
    ("rose", "#c48a89"),
    ("pink", "#dba3ad"),
    ("peach", "#e2ad8c"),
    ("mauve", "#9c7f8d"),
    ("orange", "#c4703a"),
    ("copper", "#b26a45"),
    ("yellow", "#d1a94d"),
    ("ye", "#d1a94d"),
    ("gold", "#bd9648"),
    ("golden", "#bb8a47"),
    ("sunflowe", "#dcab36"),
    ("green", "#5f7a56"),
    ("olive", "#6c6a41"),
    ("teal", "#2f7274"),
    ("turq", "#3f9c9c"),
    ("cyan", "#4fa0ab"),
    ("aqua", "#59b3b8"),
    ("blue", "#4d6f92"),
    ("navy", "#2a3854"),
    ("purple", "#6e5484"),
    ("silver", "#b9bbbd"),
    ("sand", "#cfb98f"),
    ("sands", "#c9a97c"),
    ("sandstone", "#c6a377"),
    ("sandy", "#ccb386"),
    ("pastel", "#a9c7a5"),
];

struct Label {
    text: String,
    words: Vec<String>,
    folder: String,
    n: usize,
}

impl Label {
    fn new(row: Row) -> Self {
        let text = row.name.to_lowercase();
        let words: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(String::from)
            .collect();
        // A leading number is a catalog code. Two digits from 33 to 61 name a
        // source pack. Neither is a variation.
        let n = words
            .iter()
            .enumerate()
            .skip(1)
            .rev()
            .find_map(|(_, w)| {
                let n = w.parse::<usize>().ok()?;
                let pack = w.len() == 2 && (33..=61).contains(&n);
                Some(if pack || n > 999 { 0 } else { n })
            })
            .unwrap_or(0);
        Self {
            text,
            words,
            folder: row.folder.to_lowercase(),
            n,
        }
    }
    fn has(&self, parts: &[&str]) -> bool {
        parts.iter().any(|part| self.text.contains(part))
    }
    fn word(&self, list: &[&str]) -> bool {
        self.words.iter().any(|w| list.contains(&w.as_str()))
    }
    fn at(&self, index: usize) -> &str {
        self.words.get(index).map_or("", String::as_str)
    }
    fn within(&self, folder: &str) -> bool {
        self.folder.contains(folder)
    }
    fn swatches(&self) -> Vec<&'static str> {
        self.words
            .iter()
            .filter_map(|w| COLORS.iter().find(|(key, _)| key == w).map(|(_, c)| *c))
            .collect()
    }
    fn second(&self, fallback: &str) -> String {
        self.swatches()
            .get(1)
            .map_or_else(|| fallback.to_string(), |c| c.to_string())
    }
    fn color(&self, fallback: &str) -> String {
        let found = self.swatches();
        let base = found.first().copied().unwrap_or(fallback);
        self.weather(base)
    }
    /// Apply the condition words that change a color.
    fn weather(&self, base: &str) -> String {
        let mut c = base.to_string();
        if self.word(&["dark"]) {
            c = shade(&c, 0.62);
        }
        if self.word(&["light"]) {
            c = blend(&c, "#eee9df", 0.4);
        }
        if self.word(&["wet"]) {
            c = shade(&c, 0.68);
        }
        if self.word(&["dirty", "dirt"]) {
            c = blend(&c, "#5d5040", 0.3);
        }
        if self.word(&["dusty", "dust"]) {
            c = blend(&c, "#bcae95", 0.3);
        }
        if self.word(&["washed", "wash"]) {
            c = blend(&c, "#e6e0d5", 0.45);
        }
        if self.word(&["smoked"]) {
            c = shade(&c, 0.58);
        }
        if self.word(&["old", "antique", "aged", "reclaimed", "weathered"]) {
            c = blend(&c, "#7c7163", 0.22);
        }
        c
    }
    fn wear(&self) -> f64 {
        if self.word(&[
            "damaged",
            "damageded",
            "cracked",
            "craked",
            "chipped",
            "old",
            "distressed",
            "rough",
            "weathered",
            "worn",
            "rustic",
            "antique",
            "flaked",
            "ancient",
        ]) {
            0.24
        } else {
            0.11
        }
    }
    fn rough(&self, dry: f64) -> f64 {
        if self.word(&["wet"]) {
            0.24
        } else if self.has(&["gloss", "polished", "varnished", "glazed"]) {
            0.16
        } else if self.word(&["matte", "satin"]) {
            0.62
        } else {
            dry
        }
    }
}

// Wood.

const WOODS: &[(&str, &str, &str)] = &[
    ("cherry", "#9b5636", "#673520"),
    ("oak", "#b88b5b", "#7c5a38"),
    ("pecan", "#a77c53", "#6d4a2d"),
    ("elm", "#a98762", "#6f5236"),
    ("poplar", "#cabd94", "#98905f"),
    ("pine", "#d2a86d", "#a07140"),
    ("mahogany", "#7d402b", "#4a2318"),
    ("mah", "#7d402b", "#4a2318"),
    ("maple", "#dbbe93", "#b69465"),
    ("mel", "#c99b67", "#926a3f"),
    ("teak", "#a4713f", "#694422"),
    ("walnut", "#65462f", "#38251a"),
    ("hickory", "#b88d5e", "#75502f"),
    ("hic", "#b88d5e", "#75502f"),
    ("haz", "#a77e58", "#735238"),
    ("oli", "#9a8150", "#5c4a2a"),
    ("nat", "#c9a679", "#96734a"),
    ("bamboo", "#d3b06e", "#a88545"),
    ("cedar", "#ad6d45", "#754328"),
    ("fir", "#c18a57", "#8a5a34"),
    ("ash", "#d2bd98", "#a08a66"),
    ("alder", "#b9825a", "#84573a"),
    ("aspen", "#ddcdae", "#b9a682"),
    ("larch", "#bb8652", "#80552f"),
    ("redwood", "#94492f", "#5e2a1b"),
    ("zebrawood", "#c49d66", "#4c3420"),
    ("plywood", "#d0ad78", "#a98452"),
    ("beach", "#cbbda4", "#9b8d76"),
    ("sonoma", "#cbb18b", "#9c8260"),
];

/// Finishing tones (ground, grain) for the numbered wood series.
const STAINS: [(&str, &str); 16] = [
    ("#d8c09a", "#b09468"),
    ("#c49a66", "#8d6638"),
    ("#a97645", "#714824"),
    ("#87583a", "#54331f"),
    ("#634330", "#38241a"),
    ("#433027", "#241914"),
    ("#a29a8c", "#6f685c"),
    ("#797168", "#4b453e"),
    ("#cbb79c", "#9c876a"),
    ("#b8864f", "#7e5429"),
    ("#985a38", "#62341e"),
    ("#74492f", "#432718"),
    ("#bdb3a2", "#8d8372"),
    ("#8d7a62", "#5c4d3a"),
    ("#e2d6c1", "#bdae94"),
    ("#57504a", "#312c28"),
];

fn timber(t: &Label) -> (String, String) {
    let (mut c, mut grain) = WOODS
        .iter()
        .find(|(key, _, _)| t.word(&[key]))
        .map_or(("#b48a5c", "#79573a"), |(_, a, b)| (*a, *b));
    if t.has(&["west elm"]) {
        // A furniture brand, not the species. Its midcentury line is walnut.
        (c, grain) = ("#8a5c3a", "#553319");
    } else if t.has(&["sonoma"]) {
        (c, grain) = ("#cbb18b", "#9c8260");
    } else if t.has(&["african"]) {
        (c, grain) = ("#9a6a3e", "#65421f");
    } else if t.has(&["varacio"]) {
        (c, grain) = ("#a8937a", "#7b6650");
    } else if t.has(&["finmark"]) {
        // Filed under maple without naming the species.
        (c, grain) = ("#dbbe93", "#b69465");
    } else if t.has(&["durame"]) {
        // Italian for heartwood.
        (c, grain) = ("#8f6238", "#573719");
    } else if t.has(&["red oak"]) {
        (c, grain) = ("#b77d58", "#7f4c32");
    } else if t.has(&["white oak"]) {
        (c, grain) = ("#cdb48c", "#9c8159");
    } else if t.has(&["golden oak"]) {
        (c, grain) = ("#c28c46", "#855826");
    } else if t.has(&["brazilian"]) {
        (c, grain) = ("#8c3f27", "#542113");
    } else if t.has(&["shou sugi", "charred"]) {
        (c, grain) = ("#2d2a28", "#121110");
    }
    let mut pair = (t.weather(c), t.weather(grain));
    if t.word(&["grey", "gray"]) {
        pair = (
            blend(&pair.0, "#8d8c88", 0.65),
            blend(&pair.1, "#5d5c59", 0.65),
        );
    }
    pair
}

fn planks(category: &'static str, tone: (&str, &str), width: f64, rough: f64, wear: f64) -> Look {
    look(
        category,
        tone.0,
        "wood-planks",
        (width * 12., width * 12.),
        rough,
        0.22 + wear,
    )
    .text(c"color2", tone.1)
    .text(c"joint", shade(tone.1, 0.55))
    .num(c"rows", 12.)
    .num(c"rings", (width * 9.).round())
    .num(c"boards", 1.4)
    .num(c"variation", 0.07 + wear * 0.6)
    .num(c"jointWidth", 1.2 + wear * 4.)
    .num(c"bevel", 1.2 + wear * 6.)
    .num(c"figure", 1.2 + wear * 2.)
    .num(c"cathedral", 0.35)
}

fn parquet(category: &'static str, tone: (&str, &str), size: f64, rough: f64, kind: &str) -> Look {
    if kind == "basket" {
        return look(category, tone.0, "pavers", (size, size), rough, 0.26)
            .text(c"pattern", "basket")
            .text(c"surface", "wood")
            .text(c"vein", tone.1)
            .text(c"joint", shade(tone.1, 0.55))
            .num(c"cols", 4.)
            .num(c"jointWidth", 1.4)
            .num(c"variation", 0.13);
    }
    look(category, tone.0, "herringbone", (size, size), rough, 0.28)
        .text(c"color2", tone.1)
        .text(c"joint", shade(tone.1, 0.55))
        .flag(c"chevron", kind == "chevron")
        .num(c"rows", if kind == "chevron" { 8. } else { 6. })
        .num(c"cols", 2.)
        .num(c"ratio", 5.)
        .num(c"rings", 54.)
        .num(c"variation", 0.13)
        .num(c"jointWidth", 1.5)
}

fn flooring(t: &Label) -> Look {
    const PLANK: &str = "Flooring/Wood/Wide Plank";
    const STRIP: &str = "Flooring/Wood/Strip";
    const OLD: &str = "Flooring/Wood/Reclaimed & Rustic";
    let widths = [(5., 0.5), (7., 0.7), (3.25, 0.38), (9., 0.78), (2.25, 0.3)];
    if t.has(&["osb"]) {
        return general(t);
    }
    if t.has(&["epoxy"]) {
        return if t.has(&["ocean"]) {
            look(
                "Flooring/Resilient",
                "#2f7f98",
                "marble",
                (96., 96.),
                0.08,
                0.,
            )
            .text(c"color2", "#d9eef0")
            .num(c"veins", 1.)
            .num(c"warp", 4.5)
            .num(c"sharp", 3.)
            .num(c"cloud", 0.2)
        } else {
            look(
                "Flooring/Resilient",
                "#a4a5a3",
                "speckle",
                (36., 36.),
                0.6,
                0.02,
            )
            .num(c"density", 0.12)
        };
    }
    if t.has(&["wood flooring 0"]) {
        let (tone, (width, rough)) = matrix(&STAINS, &widths, t.n);
        let cat = if width < 5. { STRIP } else { PLANK };
        return planks(cat, tone, width, rough, 0.08);
    }
    if t.has(&["wood planks worn"]) {
        let ((a, b), (width, _)) = matrix(&STAINS, &widths[..3], t.n);
        let tone = (blend(a, "#8b8378", 0.35), blend(b, "#4d473f", 0.35));
        return planks(OLD, (&tone.0, &tone.1), width + 1., 0.88, 0.32);
    }
    if t.has(&["wood planks 0"]) {
        let (tone, (width, rough)) = matrix(&STAINS, &widths[..3], t.n);
        return planks(PLANK, tone, width + 0.5, (rough + 0.15f64).min(0.9), 0.16);
    }
    if t.has(&["wood plank ends"]) {
        let tone = pick(&STAINS, t.n);
        return look(
            "Wood/Softwoods & Timbers",
            tone.0,
            "tile-grid",
            (24., 12.),
            0.85,
            0.5,
        )
        .text(c"joint", shade(tone.1, 0.5))
        .text(c"surface", "wood")
        .text(c"vein", tone.1)
        .num(c"cols", 4.)
        .num(c"rows", 8.)
        .num(c"variation", 0.2);
    }
    let (a, b) = timber(t);
    let tone = (a.as_str(), b.as_str());
    if t.has(&["wood flooring nat"]) {
        let ((a, b), (width, rough)) = matrix(
            &[
                ("#dcc7a2", "#b59a6e"),
                ("#cfae7f", "#a07f50"),
                ("#c2a37c", "#8d7150"),
                ("#d5b27a", "#a98247"),
                ("#bf9566", "#8a633b"),
                ("#e0d0b4", "#bca782"),
            ],
            &widths[..3],
            t.n,
        );
        return planks(PLANK, (a, b), width, rough, 0.1);
    }
    if t.has(&["wood flooring par"]) {
        let kinds = ["basket", "herringbone", "chevron", "basket", "herringbone"];
        let tone = pick(&STAINS, t.n);
        let size = 24. + 4. * t.n as f64;
        return parquet(
            "Flooring/Wood/Herringbone",
            tone,
            size,
            0.44,
            pick(&kinds, t.n),
        );
    }
    let rough = t.rough(if t.word(&["rough"]) { 0.86 } else { 0.48 });
    if t.has(&["chevron"]) {
        return parquet("Flooring/Wood/Chevron", tone, 48., rough, "chevron");
    }
    if t.has(&["herring", "harring", "herrin", "varnished pine her"]) {
        // The two spellings of maple and walnut are separate formats.
        let size = if t.has(&["harring", "herrinbone"]) {
            34.
        } else {
            45.25
        };
        return parquet(
            "Flooring/Wood/Herringbone",
            tone,
            size,
            rough,
            "herringbone",
        );
    }
    if t.has(&["basket", "parquet"]) {
        let size = 24. + 6. * t.n as f64;
        return parquet("Flooring/Wood/Herringbone", tone, size, rough, "basket");
    }
    let mut width = if t.has(&["small", "washed oak small"]) {
        2.25
    } else if t.has(&["oak plank flooring"]) {
        7.
    } else if t.has(&["beveled"]) {
        6.
    } else if t.has(&["\"", "inch", "8x47"]) {
        if t.word(&["8", "8x47"]) {
            8.
        } else {
            5.
        }
    } else if t.has(&["regul", "regula", " reg", "plank"]) {
        5.
    } else {
        6.5 + t.n as f64 * 0.5
    };
    if t.has(&["dock", "sub floor"]) {
        width = 5.5;
    }
    let category = if t.wear() > 0.2 || t.has(&["dirty", "shou"]) {
        OLD
    } else if width < 4. {
        STRIP
    } else {
        PLANK
    };
    let mut out = planks(category, tone, width, rough, t.wear() * 0.8);
    if t.has(&["beveled"]) {
        out.bump = 0.5;
        out.params.retain(|(key, _)| *key != c"bevel");
        out = out.num(c"bevel", 7.);
    }
    if t.has(&["knotty", "ackerman", "varacio", "retreat", "crown bark"]) {
        out.params.retain(|(key, _)| *key != c"figure");
        out = out.num(c"figure", 2.8);
    }
    if t.has(&["sawn"]) {
        // Saw marks stay in the face. The stated board width does not change.
        out.rough = 0.76;
        out.bump = 0.44;
        out = out.num(c"figure", 2.4).num(c"cathedral", 0.6);
    }
    if t.has(&["8x47"]) {
        // One joint per row makes every board exactly one tile long.
        out.tile.0 = 47.;
        out = out.num(c"boards", 1.);
    }
    if t.has(&["sauna"]) {
        out.params.retain(|(key, _)| *key != c"boards");
        out = out.num(c"boards", 0.);
    }
    out
}

const GLAZES: &[(&str, &str)] = &[
    ("auburn", "#8a4427"),
    ("bordeaux", "#5d2529"),
    ("butterscotch", "#c08b49"),
    ("chocolate", "#4e3323"),
    ("coffee", "#5c4131"),
    ("cognac", "#904f28"),
    ("espresso", "#33241b"),
    ("hazelnut", "#9b7751"),
    ("honey", "#c28b46"),
    ("java", "#402c21"),
    ("linen", "#e1d7c3"),
    ("mocha", "#6d5141"),
    ("natural", "#d3b286"),
    ("silk", "#ebe4d4"),
    ("spice", "#95562f"),
    ("stone", "#a99f91"),
    ("tawny", "#a9753f"),
];

fn grain(category: &'static str, color: &str, vein: &str, rough: f64, turned: bool) -> Look {
    look(category, color, "wood-grain", (36., 48.), rough, 0.13)
        .text(c"color2", vein)
        .num(c"rings", 32.)
        .num(c"figure", 1.3)
        .num(c"cathedral", 0.35)
        .flag(c"vertical", !turned)
}

fn wood(t: &Label) -> Look {
    const HARD: &str = "Wood/Hardwoods";
    const SOFT: &str = "Wood/Softwoods & Timbers";
    const WALL: &str = "Wood/Wall & Ceiling Paneling";
    const CABINET: &str = "Cabinets/Stained Wood";
    let turned = t.has(&["turned"]);
    if t.within("glazes") {
        if let Some((_, c)) = GLAZES.iter().find(|(key, _)| t.word(&[key])) {
            let rough = if t.has(&["glaze"]) { 0.3 } else { 0.46 };
            return grain(CABINET, c, &shade(c, 0.66), rough, false);
        }
        // Drawer sides: thin maple with visible corner joinery.
        let out = look(CABINET, "#dcc39a", "pavers", (6., 6.), 0.5, 0.2)
            .text(c"pattern", "running")
            .text(c"surface", "wood")
            .text(c"vein", "#b3946a")
            .text(c"joint", "#8d7049")
            .num(c"cols", if t.has(&["1 side"]) { 1. } else { 2. })
            .num(c"rows", 8.)
            .num(c"jointWidth", 1.5);
        return if t.has(&["dovetail"]) {
            out
        } else {
            grain(CABINET, "#dcc39a", "#b3946a", 0.5, true)
        };
    }
    if t.has(&["woodfin"]) {
        let ((a, b), (rough, rings)) =
            matrix(&STAINS, &[(0.42, 28.), (0.66, 44.)], t.n.saturating_sub(2));
        return look(HARD, a, "wood-grain", (36., 48.), rough, 0.12)
            .text(c"color2", b)
            .num(c"rings", rings)
            .num(c"cathedral", if rings > 30. { 0. } else { 0.6 });
    }
    let (a, b) = timber(t);
    if t.has(&["uv mapper"]) {
        return tags(t, 0);
    }
    if t.has(&["log end"]) {
        return look(SOFT, "#c69a65", "penny-tile", (28., 28.3), 0.85, 0.6)
            .text(c"joint", "#3f2c1d")
            .num(c"pairs", 2.)
            .num(c"size", 0.96);
    }
    if t.has(&["cork"]) {
        return look(
            "Flooring/Resilient",
            "#7b5233",
            "granite",
            (24., 24.),
            0.85,
            0.12,
        )
        .list(c"palette", family("#8a6040"))
        .num(c"flecks", 0.6)
        .num(c"cells", 80.);
    }
    if t.has(&["burl"]) {
        return look(HARD, "#93613a", "marble", (30., 30.), 0.24, 0.02)
            .text(c"color2", "#4d2c18")
            .num(c"veins", 3.)
            .num(c"warp", 6.)
            .num(c"sharp", 2.5);
    }
    if t.has(&["reeded", "wavy slat"]) {
        let wavy = t.has(&["wavy"]);
        let size = if wavy { 24. } else { 12. };
        return look(WALL, a, "board-batten", (size, size), 0.5, 1.)
            .num(c"battens", 12.)
            .num(c"width", if wavy { 0.5 } else { 0.72 })
            .num(c"grain", if t.has(&["oak"]) { 0.7 } else { 0.35 });
    }
    if t.has(&["parquet wall"]) {
        return parquet(WALL, (&a, &b), 36., 0.52, "basket");
    }
    if t.has(&["endgrain", "end grain", "mosaic", "blender"]) {
        let (cols, rows, tile) = match t.n {
            123 => (6., 6., 12.),
            124 => (3., 8., 18.),
            125 => (8., 8., 12.),
            126 => (4., 4., 16.),
            127 => (5., 10., 15.),
            128 => (8., 4., 16.),
            129 => (10., 10., 20.),
            145 => (4., 4., 24.),
            146 => (6., 3., 24.),
            147 => (12., 12., 24.),
            _ if t.has(&["finmark"]) => (8., 8., 12.),
            _ => (3., 12., 36.),
        };
        let tone = pick(&STAINS, t.n);
        let color = if t.n == 0 { a.as_str() } else { tone.0 };
        let mut out = look(WALL, color, "tile-grid", (tile, tile), 0.52, 0.32)
            .text(c"surface", "wood")
            .text(c"vein", b.as_str())
            .text(c"color2", shade(color, 0.72))
            .text(c"joint", shade(&b, 0.55))
            .num(c"cols", cols)
            .num(c"rows", rows)
            .num(c"mix", 0.42)
            .num(c"jointWidth", 1.2);
        if turned || matches!(t.n, 125 | 145 | 146) {
            out = out.angle(if turned { 90. } else { 45. });
        }
        return out;
    }
    if t.has(&["paint", "purple cab", "ceiling beams", "blue cab"]) {
        let c = t.color("#e8e4da");
        let deep = if t.n == 0 { 0.9 } else { 0.86 };
        return grain(
            "Cabinets/Painted & Textured",
            &c,
            &shade(&c, deep),
            0.44,
            turned,
        );
    }
    if t.has(&["distressed"]) {
        let c = if t.word(&["cherry", "ship", "dark"]) {
            let base = if t.has(&["cherry"]) {
                "#8b4a30"
            } else if t.has(&["ship"]) {
                "#7f7567"
            } else {
                pick(&["#5b4231", "#463429", "#665347", "#3a3432"], t.n)
            };
            base.to_string()
        } else {
            t.color("#8a6a4c")
        };
        let mut out = planks(SOFT, (&c, &shade(&c, 0.52)), 6., 0.86, 0.3);
        if turned {
            out = out.angle(90.);
        }
        return out;
    }
    if t.within("beam") || t.has(&["durame"]) {
        let c = blend(&a, "#8d7760", 0.3);
        return look(
            SOFT,
            c,
            "wood-grain",
            (24. + 6. * t.n as f64, 72.),
            0.9,
            0.6,
        )
        .text(c"color2", shade(&b, 0.75))
        .num(c"rings", if t.has(&["bridge"]) { 34. } else { 22. })
        .num(c"figure", 2.6)
        .num(c"cathedral", 0.6);
    }
    if t.has(&["chevron"]) {
        return parquet(WALL, (&a, &b), 30., 0.45, "chevron");
    }
    if t.has(&["planks", "wood plan ", "sugi", "vertical redwood"]) {
        let out = planks(WALL, (&a, &b), 5.5, 0.7, t.wear());
        return if t.has(&["vertical"]) {
            out.angle(90.)
        } else {
            out
        };
    }
    // Species with a condition number: cracks, knots, curl and color step.
    let step = pick(&[1., 0.88, 1.12, 0.78, 0.95], t.n);
    let (a, b) = (shade(&a, step), shade(&b, step));
    let (figure, bump, rough) = if t.has(&["cracked", "crack"]) {
        (2.8, 0.5, 0.82)
    } else if t.has(&["knotty", "live edge", "rustic"]) {
        (3.4, 0.24, 0.62)
    } else if t.has(&["rough", "reclaimed", "aged", "old", "dirty", "chipped"]) {
        (2.2, 0.55, 0.9)
    } else if t.has(&["curl"]) {
        (4.5, 0.08, 0.4)
    } else {
        (1.3, 0.12, 0.48)
    };
    let category = if t.has(&["cabinet"]) {
        CABINET
    } else if t.has(&["pine", "larch", "redwood", "reclaimed"]) {
        SOFT
    } else {
        HARD
    };
    let size = if t.has(&["dining table"]) {
        (60., 60.)
    } else {
        (36., 48.)
    };
    let rings = if t.has(&["cut texture", "bamboo", "for moldings"]) {
        60.
    } else {
        34.
    };
    let b = if t.has(&["pine denim"]) {
        "#53657a".to_string()
    } else {
        b
    };
    look(category, a, "wood-grain", size, rough, bump)
        .text(c"color2", b)
        .num(c"rings", rings)
        .num(c"figure", figure)
        .num(
            c"cathedral",
            if t.has(&["clear", "quarter"]) {
                0.
            } else {
                0.4
            },
        )
        .flag(c"vertical", !(turned || t.has(&["turned 90"])))
}

// Masonry, stone and paving.

fn brick(color: &str, joint: &str, courses: f64, cols: f64, size: Size, wear: f64) -> Look {
    look(
        "Masonry/Regional Clay Brick",
        color,
        "brick",
        size,
        0.92,
        0.5 + wear,
    )
    .text(c"color2", shade(color, 0.76))
    .text(c"joint", joint)
    .num(c"courses", courses)
    .num(c"cols", cols)
    .num(c"variation", 0.05 + wear * 0.6)
    .num(c"flash", 0.1 + wear)
    .num(c"jointWidth", 4. + wear * 8.)
}

fn rubble(color: &str, joint: &str, cells: f64, size: f64, gap: f64) -> Look {
    look(
        "Stone/Fieldstone & Rubble",
        color,
        "fieldstone",
        (size, size),
        0.92,
        0.85,
    )
    .list(c"palette", family(color))
    .text(c"joint", joint)
    .num(c"cells", cells)
    .num(c"jointWidth", gap)
    .num(c"pillow", 0.8)
}

fn ashlar(color: &str, joint: &str, courses: f64, size: f64, rough: f64) -> Look {
    look(
        "Stone/Ashlar & Cut Stone",
        color,
        "ashlar",
        (size, size),
        0.88,
        0.6,
    )
    .text(c"color2", shade(color, 0.82))
    .text(c"joint", joint)
    .num(c"courses", courses)
    .num(c"rough", rough)
    .num(c"pillow", 0.45)
}

fn ledge(color: &str, courses: f64, size: f64, uneven: f64) -> Look {
    look(
        "Stone/Ledgestone & Stacked",
        color,
        "ledgestone",
        (size, size),
        0.94,
        1.,
    )
    .list(c"palette", family(color))
    .text(c"joint", shade(color, 0.28))
    .num(c"courses", courses)
    .num(c"heightVar", uneven)
}

fn setts(color: &str, joint: &str, pattern: &str, rows: f64, cols: f64, size: f64) -> Look {
    look(
        "Concrete & Paving/Pavers",
        color,
        "pavers",
        (size, size),
        0.86,
        0.55,
    )
    .list(c"palette", family(color))
    .text(c"joint", joint)
    .text(c"pattern", pattern)
    .text(c"surface", "stone")
    .num(c"rows", rows)
    .num(c"cols", cols)
}

fn squares(category: &'static str, color: &str, joint: &str, count: f64, size: f64) -> Look {
    look(category, color, "tile-grid", (size, size), 0.8, 0.4)
        .text(c"joint", joint)
        .num(c"cols", count)
        .num(c"rows", count)
}

fn cast(color: &str, size: f64, stain: f64, pits: f64, bump: f64) -> Look {
    look(
        "Concrete & Paving/Architectural Concrete",
        color,
        "concrete",
        (size, size),
        0.86,
        bump,
    )
    .num(c"stain", stain)
    .num(c"pits", pits)
}

fn masonry(t: &Label) -> Look {
    const MORTAR: &str = "#bdb5a6";
    const BLOCK: &str = "Masonry/Concrete Block (CMU)";
    const PAINTED: &str = "Masonry/Painted & Limewashed Brick";
    if t.has(&["stone bricks "]) && t.n > 0 && t.words.len() > 3 {
        if t.at(0) == "rabs" {
            return brick("#94897a", "#c4baa9", 10., 3., (48., 40.), 0.2)
                .category("Stone/Ashlar & Cut Stone");
        }
        let tones: &[&str] = match t.at(2) {
            "beig" => &["#cdb997", "#d8c9ac", "#b89f7b", "#c4a988", "#ddd1ba"],
            "blac" => &["#383839", "#2a2b2d", "#47443f", "#33383b"],
            "mosa" => &["#a58e72", "#8d8e8b", "#b57f5b", "#6e6a63"],
            _ => &["#8f8f8b", "#a5a49e"],
        };
        let (tone, form) = matrix(tones, &[0, 1, 2, 3], t.n);
        let joint = blend(tone, "#cfc8bb", 0.5);
        return match form {
            _ if t.at(2) == "mosa" => setts(tone, &joint, "random", 8. + 4. * form as f64, 8., 32.)
                .category("Stone/Ashlar & Cut Stone"),
            0 => ashlar(tone, &joint, 6., 54., 0.8),
            1 => ashlar(tone, &joint, 9., 60., 1.2),
            2 => brick(tone, &joint, 8., 3., (48., 48.), 0.2).category("Stone/Ashlar & Cut Stone"),
            _ => ledge(tone, 16., 48., 0.3),
        };
    }
    if t.has(&[
        "cinder",
        "cmu",
        "concrete bloc",
        "blocks burnished",
        "blocks stack",
    ]) {
        let c = t.color("#a5a39c");
        let c = if t.has(&["mossy"]) {
            blend(&c, "#66753f", 0.3)
        } else {
            c
        };
        let out = look(BLOCK, c.as_str(), "brick", (48., 48.), 0.94, 0.5)
            .text(c"color2", shade(&c, 0.92))
            .text(c"joint", shade(&c, 0.84))
            .text(c"surface", "cmu")
            .num(c"courses", 6.)
            .num(c"cols", 3.)
            .num(c"jointWidth", if t.has(&["burnished"]) { 2.5 } else { 4. });
        return if t.has(&["stack"]) {
            out.text(c"bond", "stack")
        } else {
            out
        };
    }
    if t.has(&["concrete", "reeded"]) {
        let c = t.color("#aaa79f");
        if t.has(&["reeded"]) {
            return look(
                "Concrete & Paving/Architectural Concrete",
                c,
                "board-batten",
                (16., 16.),
                0.85,
                1.,
            )
            .num(c"battens", 12.)
            .num(c"width", 0.6)
            .num(c"grain", 0.05);
        }
        if t.has(&["fence", "fen "]) {
            let c = if t.has(&["wit "]) {
                blend(&c, "#7a8357", 0.2)
            } else {
                c
            };
            return squares("Site/Fencing & Retaining", &c, &shade(&c, 0.6), 2., 96.)
                .text(c"surface", "concrete");
        }
        if t.has(&["form", " for "]) {
            return cast(&c, 48., 0.2, 0.9, 0.4).flag(c"joints", true);
        }
        if t.has(&["orna"]) {
            return squares(BLOCK, &c, &shade(&c, 0.5), 4., 48.)
                .text(c"surface", "concrete")
                .num(c"bevel", 24.);
        }
        if t.has(&["long"]) {
            return brick(&c, &shade(&c, 0.75), 12., 2., (48., 48.), 0.08)
                .text(c"surface", "cmu")
                .category(BLOCK);
        }
        if t.has(&["weeds"]) {
            return cast(&blend(&c, "#647a3c", 0.36), 72., 0.55, 1.6, 0.6);
        }
        let moss = if t.has(&["with"]) {
            "#6f7d4a"
        } else {
            "#aaa79f"
        };
        return cast(&blend(&c, moss, 0.2), 72., 0.3, 1.2, 0.5);
    }
    if t.has(&["pavers"]) {
        return setts("#8f7d66", "#6b6c3f", "random", 7., 5., 48.);
    }
    if t.has(&["all maps"]) {
        return squares("Basic", "#8f6fb0", "#e4d36a", 4., 48.)
            .num(c"mix", 0.5)
            .text(c"color2", "#4f9c92");
    }
    // Stone names before brick: "Rock Face", "Ledge Rock" and similar.
    let stone = t.within("/stone") || t.has(&["stone", "rock", "ashler"]);
    if stone && !t.has(&["brick"]) {
        let c = if t.has(&["black", "jed"]) {
            "#3a3a3b"
        } else if t.has(&["white"]) {
            "#d6d1c5"
        } else if t.has(&["limestone", "lincoln"]) {
            "#c9ba9c"
        } else if t.has(&["carolina", "berry"]) {
            "#b0795a"
        } else if t.has(&["idaho", "washington"]) {
            "#8b8172"
        } else if t.has(&["granite", "alice"]) {
            "#8c8d8e"
        } else if t.has(&["valley", "robert"]) {
            "#a2917a"
        } else if t.has(&["jill"]) {
            "#b7a07f"
        } else if t.has(&["jode"]) {
            "#74706a"
        } else {
            "#9a8d7a"
        };
        if t.has(&["3\" split"]) {
            // Level courses keep the stated 3 inch height.
            return ashlar(c, &shade(c, 0.6), 16., 48., 1.5)
                .category("Stone/Ledgestone & Stacked")
                .num(c"heightVar", 0.)
                .num(c"aspect", 3.);
        }
        if t.has(&["ledge rock"]) {
            // The first two match the 3D cladding of the same name.
            let (c, courses, size) = if t.word(&["v2"]) {
                ("#847a6d", 14., 54.)
            } else if t.word(&["v3"]) {
                ("#6d6f70", 24., 48.)
            } else {
                ("#a39177", 20., 48.)
            };
            return ledge(c, courses, size, 0.4);
        }
        if t.has(&["carolina sunset"]) {
            let sunset = ["#b0795a", "#cf9a66", "#a55c4a", "#d8b482", "#8a5a56"];
            return rubble(c, "#a69d8d", 6., 60., 9.)
                .list(c"palette", sunset.map(String::from).to_vec());
        }
        let deep = if t.has(&["heavy displacement"]) {
            2.
        } else if t.has(&["heavy", "displacement"]) {
            1.5
        } else {
            1.
        };
        let step = 1. + 0.12 * t.n.min(4) as f64;
        let mut out = if t.has(&["stucco over"]) {
            rubble(&blend(c, "#e4dac6", 0.6), "#e4dac6", 5., 60., 26.)
        } else if t.has(&["ledge", "stacked", "split", "battery"]) {
            ledge(c, (18. / step).round(), 48. * step, 0.4)
        } else if t.has(&["flat stone", "flatstone"]) {
            ledge(c, 26., 48. * step, 0.2)
        } else if t.has(&["castle", "ashler", "running bond"]) {
            let courses = if t.has(&["castle"]) { 5. } else { 7. };
            ashlar(c, "#b9b1a3", courses, 72. * step, 1.)
        } else if t.has(&["large", "rock face", "heavy"]) {
            rubble(c, "#6d675d", 4., 72. * step, 7.)
        } else {
            rubble(c, "#a69d8d", 6., 60. * step, 9.)
        };
        if t.has(&["stone wall 2"]) && !t.has(&["rough"]) {
            // The plain wall is dressed flatter and tighter than the rough one.
            out = out.num(c"pillow", 0.4).num(c"jointWidth", 5.);
        }
        out.bump *= deep;
        return out;
    }
    let numbered = t.has(&[
        "bricks old var",
        "bricks var",
        "red brick 1",
        "red brick 2",
        "red brick",
    ]);
    if numbered && (1..=26).contains(&t.n) {
        let reds = ["#9a4a37", "#843a2b", "#ab5b42", "#8e4f3c", "#743225"];
        let mixed = [
            "#9a4a37", "#c9ae86", "#6d4a36", "#b06a48", "#8f8a82", "#d8cbb4", "#4a3f3a", "#a4583d",
            "#b99467",
        ];
        let formats = [
            (12., 4., (32., 32.), "#bdb5a6"),
            (12., 4., (32., 32.), "#6d6862"),
            (10., 3., (36., 27.), "#d4ccbd"),
        ];
        let old = t.has(&["old"]);
        let ((c, (courses, cols, size, joint)), wear) = if t.has(&["red brick"]) {
            (matrix(&reds, &formats, t.n), 0.14)
        } else {
            (matrix(&mixed, &formats, t.n), if old { 0.34 } else { 0.12 })
        };
        let c = if old {
            blend(c, "#8a7a68", 0.2)
        } else {
            c.to_string()
        };
        return brick(&c, joint, courses, cols, size, wear);
    }
    let base = if t.has(&["flashed", "savann"]) {
        "#b98863"
    } else if t.has(&["industrial"]) {
        "#74503f"
    } else if t.has(&["stone"]) {
        "#9a948a"
    } else if t.has(&["standard y"]) {
        "#d1a94d"
    } else if t.has(&["sandfaced"]) {
        "#c79f72"
    } else if t.has(&["billy"]) {
        "#8b4836"
    } else if t.has(&["new moon"]) {
        "#d9d3c6"
    } else if t.has(&["standard b"]) {
        "#5c4438"
    } else if t.has(&["mult", "standard m", "half bat", "extruded m", "english"]) {
        "#9b6048"
    } else {
        "#9a4a37"
    };
    let c = if t.has(&["painted bl"]) {
        "#3a3a3c".to_string()
    } else {
        t.color(base)
    };
    if t.has(&["paint"]) && !t.has(&["old paint"]) {
        return look(
            PAINTED,
            c.as_str(),
            "brick",
            (32., 32.),
            t.rough(0.72),
            0.55 + t.wear(),
        )
        .text(c"color2", c.as_str())
        .flag(c"painted", true)
        .num(c"courses", if t.has(&["small"]) { 16. } else { 12. })
        .num(c"cols", if t.has(&["small"]) { 6. } else { 4. })
        .num(c"jointWidth", 4. + (t.n % 4) as f64);
    }
    let wear = t.wear()
        + if t.has(&["creased", "sloppy", "rusticated", "spotted"]) {
            0.12
        } else {
            0.
        };
    let (courses, cols, size) = if t.has(&["roman", "thin"]) {
        (16., 3., (36., 32.))
    } else if t.has(&["bricks header"]) {
        // Every brick shows its 4 inch end.
        (12., 8., (32., 32.))
    } else if t.has(&["header", "flemish", "half bat"]) {
        (12., 6., (32., 32.))
    } else if t.has(&["extruded", "large"]) {
        (9., 3., (36., 32.))
    } else {
        (12., 4., (32., 32.))
    };
    let joint = if t.has(&["white wash", "plaste", "washed", "sloppy"]) {
        "#e0dbd0"
    } else {
        MORTAR
    };
    let c = if t.has(&["plaste", "washed-", "washed brick"]) {
        blend(&c, "#ddd5c6", 0.35)
    } else {
        c
    };
    let out = brick(
        &c,
        joint,
        courses,
        cols,
        size,
        wear + 0.02 * (t.n % 5) as f64,
    );
    let out = if t.has(&["flashed"]) {
        // Kiln flashing darkens the ends of the brick.
        out.num(c"flash", 0.6).text(c"color2", "#6f4a35")
    } else if t.has(&["spotted"]) {
        out.text(c"color2", "#7a5a2c").num(c"variation", 0.24)
    } else if t.has(&["standard m"]) {
        out.text(c"color2", "#c79468").num(c"variation", 0.2)
    } else if t.has(&["rabs chipped"]) {
        // Broken edges widen the joints and expose lighter clay.
        out.text(c"color2", blend(&c, "#dcb59b", 0.4))
            .num(c"jointWidth", 9.)
    } else if t.has(&["billy"]) {
        out.num(c"flash", 0.4).num(c"variation", 0.2)
    } else {
        out
    };
    if t.has(&["vertical"]) {
        out.text(c"bond", "stack").angle(90.)
    } else if t.has(&["stack"]) {
        out.text(c"bond", "stack")
    } else {
        out
    }
}

fn paving(t: &Label) -> Look {
    const SLAB: &str = "Concrete & Paving/Architectural Concrete";
    const PAVER: &str = "Concrete & Paving/Pavers";
    const ROAD: &str = "Concrete & Paving/Asphalt & Stone Paving";
    let tones = [
        "#8f8d87", "#6f6d69", "#a3957f", "#7d6a57", "#b3aca0", "#55565a", "#95705a",
    ];
    if t.has(&["cobbles 0"]) {
        let (c, form) = matrix(&tones, &[0, 1, 2, 3, 4, 5], t.n);
        let joint = shade(c, 0.5);
        return match form {
            0 => rubble(c, &joint, 9., 48., 7.),
            1 => setts(c, &joint, "running", 10., 8., 40.),
            2 => setts(c, &joint, "stack", 8., 8., 36.),
            3 => rubble(c, "#8b8069", 13., 48., 6.),
            4 => setts(c, "#6c6a4c", "random", 9., 8., 48.),
            _ => setts(c, &joint, "herringbone", 8., 4., 45.25),
        }
        .category(ROAD);
    }
    if t.has(&["wallmed"]) {
        let (c, form) = matrix(
            &["#8d8270", "#77736a", "#a5957c", "#676158"],
            &[0, 1, 2, 3],
            t.n,
        );
        let joint = blend(c, "#c4b9a4", 0.5);
        return match form {
            0 => ashlar(c, &joint, 6., 72., 1.3),
            1 => rubble(c, &joint, 6., 66., 11.),
            2 => brick(c, &joint, 9., 4., (48., 40.), 0.36),
            _ => ledge(c, 14., 60., 0.7),
        };
    }
    let rough = t.rough(0.87);
    let c = t.color(if t.has(&["arizona"]) {
        "#b37a55"
    } else if t.has(&["flagstone 2b"]) {
        "#a8957a"
    } else if t.has(&["flagstone 4"]) {
        "#7f888c"
    } else if t.has(&["rock-alice"]) {
        "#8c8d8e"
    } else if t.has(&["rock pavement"]) {
        "#857f74"
    } else if t.has(&["vp pavement"]) {
        "#868b8e"
    } else if t.has(&["x pavement"]) {
        "#77726a"
    } else if t.has(&["pavers 2"]) {
        "#a88d76"
    } else if t.has(&["pavement 0"]) && !t.has(&["vp", "x "]) && t.n > 4 {
        "#a3957f"
    } else if t.has(&["pavement gra 02"]) {
        "#8a8b8c"
    } else if t.has(&["pavement gra 04"]) {
        "#6c6e70"
    } else if t.has(&["pavement road"]) {
        "#5b5953"
    } else if t.has(&["asphalt road"]) {
        "#38383a"
    } else if t.has(&["moon"]) {
        "#7f8184"
    } else if t.has(&["asphalt", "road", "citystr"]) {
        "#454546"
    } else {
        "#9d9a92"
    });
    let joint = if t.has(&["dry", "sandy"]) {
        "#b39e78".to_string()
    } else {
        shade(&c, 0.62)
    };
    let vary = t.wear();
    let mut out = if t.has(&["asphalt", "road", "citystr", "black pavement"]) {
        look(
            ROAD,
            c.as_str(),
            "asphalt",
            (48. + 6. * t.n as f64, 48.),
            rough,
            0.45,
        )
        .num(
            c"density",
            if t.has(&["black"]) {
                0.12
            } else if t.has(&["pavement road"]) {
                0.5
            } else if t.has(&["asphalt road"]) {
                0.2
            } else {
                0.32
            },
        )
    } else if t.has(&["stucco"]) {
        return stucco(t);
    } else if t.has(&["plaster"]) {
        look(
            "Siding/Stucco & Plaster",
            shade(&c, 1.25),
            "stucco",
            (60., 60.),
            0.8,
            if t.has(&["smooth"]) { 0.05 } else { 0.14 },
        )
        .num(c"cells", 6. + 2. * t.n as f64)
        .num(c"roughness", if t.has(&["smooth"]) { 0.08 } else { 0.25 })
    } else if t.has(&["ribbed", "slotted"]) {
        look(SLAB, c.as_str(), "board-batten", (24., 24.), 0.88, 1.)
            .num(c"battens", if t.has(&["slotted"]) { 4. } else { 10. })
            .num(c"width", if t.has(&["slotted"]) { 0.86 } else { 0.5 })
            .num(c"grain", 0.05)
    } else if t.has(&["heavy board"]) {
        planks(SLAB, (&c, &shade(&c, 0.84)), 6., 0.92, 0.3)
    } else if t.has(&["gravel"]) {
        look(
            "Ground/Gravel & Stone",
            c.as_str(),
            "gravel",
            (30., 30.),
            rough,
            0.9,
        )
        .list(c"palette", family(&c))
        .num(c"cells", 54.)
    } else if t.has(&["pebbles"]) {
        look(
            "Ground/Gravel & Stone",
            "#a49a88",
            "gravel",
            (24., 24.),
            rough,
            0.9,
        )
        .list(c"palette", family("#a49a88"))
        .num(c"cells", 20.)
    } else if t.has(&["hex"]) {
        look(PAVER, c.as_str(), "hex-tile", (55., 55.6), rough, 0.45)
            .text(c"surface", "concrete")
            .text(
                c"color2",
                if t.has(&["painted"]) {
                    "#ded8c8".to_string()
                } else {
                    shade(&c, 0.7)
                },
            )
            .text(c"joint", joint.as_str())
            .num(
                c"mix",
                if t.has(&["painted", "diamond"]) {
                    0.4
                } else {
                    0.
                },
            )
            .num(c"variation", vary)
    } else if t.has(&["herring", " her ", "brick her"]) {
        setts(&c, &joint, "herringbone", 8., 4., 45.25)
    } else if t.has(&["arc ", "fan"]) {
        rubble(&c, &joint, 12., 48., 4.).category(PAVER)
    } else if t.has(&["tear"]) {
        look(PAVER, c.as_str(), "penny-tile", (48., 48.5), rough, 0.5)
            .text(c"joint", joint.as_str())
            .num(c"pairs", 4.)
            .num(c"size", 0.94)
    } else if t.has(&["textured and stamped"]) {
        // The usual textured stamp is an ashlar slate pattern.
        ashlar(&c, &joint, 5., 60., 1.4).category(SLAB)
    } else if t.has(&["clover"]) {
        // The round tile is the nearest shape to a clover paver.
        look(PAVER, c.as_str(), "penny-tile", (36., 36.375), rough, 0.5)
            .text(c"joint", joint.as_str())
            .num(c"pairs", 3.)
            .num(c"size", 0.98)
    } else if t.has(&["cobblestone paveme"]) {
        setts(&c, &joint, "running", 10., 8., 42.).category(ROAD)
    } else if t.has(&["red rock"]) {
        rubble("#8f4a34", "#4d2a1f", 4., 72., 2.).category(ROAD)
    } else if t.has(&["flagstone patterne"]) {
        // Cut rectangles laid in a pattern, not loose shapes.
        ashlar(&c, &joint, 5., 72., 0.7).category(ROAD)
    } else if t.has(&["flagstone 3 see"]) {
        // Open joints read as shadow. One finish cannot clear only its joints.
        rubble(&c, "#2f2d29", 8., 60., 13.).category(ROAD)
    } else if t.has(&["round stone", "round grey"]) {
        // Domed round setts, 6 inches across.
        look(ROAD, c.as_str(), "penny-tile", (41.5692, 42.), rough, 0.85)
            .text(c"color2", blend(&shade(&c, 0.78), "#8c7a62", 0.2))
            .text(c"joint", joint.as_str())
            .num(c"pairs", 4.)
            .num(c"size", 0.93)
            .num(c"mix", 0.4)
            .num(c"variation", 0.16)
    } else if t.has(&["rock pavement"]) {
        let mut out = rubble(&c, &joint, 7., 60., 4.).category(ROAD);
        out.bump = 1.15;
        out
    } else if t.has(&["flagstone 4"]) {
        rubble(&c, &joint, 4., 72., 6.).category(ROAD)
    } else if t.has(&["flagstone pav"]) {
        rubble(&c, "#c6bfb0", 5., 60., 8.).category(ROAD)
    } else if t.has(&["pavement gra 0"]) {
        let (pattern, cols) = if t.n == 2 {
            ("running", 5.)
        } else {
            ("stack", 10.)
        };
        setts(&c, &joint, pattern, 10., cols, 45.)
    } else if t.has(&["diamond", "stamped"]) {
        squares(SLAB, &c, &joint, 4., 48.)
            .text(c"surface", "concrete")
            .angle(45.)
    } else if t.has(&["cube"]) {
        look(PAVER, c.as_str(), "checker", (24., 24.), rough, 0.45)
            .text(c"color2", shade(&c, 0.72))
            .text(c"joint", joint.as_str())
            .text(c"surface", "concrete")
            .num(c"cols", 4.)
            .num(c"rows", 4.)
    } else if t.has(&["flagstone", "irregular", "round ", "rocks", "rock"]) {
        let round = t.has(&["round ", "rocks"]) && !t.has(&["ground"]);
        let cells = if round { 9. } else { 5. + (t.n % 4) as f64 };
        rubble(&c, &joint, cells, 60., if round { 10. } else { 6. }).category(ROAD)
    } else if t.has(&["cobble", "clover"]) {
        setts(&c, &joint, "random", 10., 8., 42.).category(ROAD)
    } else if t.has(&["dusty small"]) {
        // Half the course height of the large version.
        ashlar(&c, &joint, 8., 96., 0.4).category(PAVER)
    } else if t.has(&["slabs", "large"]) {
        ashlar(&c, &joint, 4., 96., 0.4).category(PAVER)
    } else if t.has(&["rectang", "granit", "grani"]) {
        setts(&c, &joint, "running", 8., 3., 48.)
    } else if t.has(&["panel concrete"]) {
        // Cast panels, 4 by 8 feet.
        squares(PAVER, &c, &joint, 2., 96.)
            .num(c"rows", 1.)
            .text(c"surface", "concrete")
            .num(c"variation", vary)
    } else if t.has(&["grid", "squar", "panel"]) {
        let (count, size) = if t.has(&["wall", "panel"]) {
            (2., 96.)
        } else {
            (4., 64.)
        };
        squares(PAVER, &c, &joint, count, size)
            .text(
                c"surface",
                if t.has(&["conc", "cocn", "panel"]) {
                    "concrete"
                } else {
                    "stone"
                },
            )
            .num(c"variation", vary)
    } else if t.has(&["til", "stone t"]) {
        squares(PAVER, &c, &joint, 4., 72.)
            .text(
                c"surface",
                if t.has(&["ancient"]) {
                    "terracotta"
                } else {
                    "stone"
                },
            )
            .num(c"variation", vary)
    } else if t.has(&["shale", "mineral"]) {
        ledge(&c, 24., 48., if t.has(&["shale"]) { 0.2 } else { 0.7 })
    } else if (t.has(&["pave", "stone", " ston "]) || t.word(&["36"])) && !t.has(&["craked"]) {
        let pattern = pick(&["random", "running", "stack", "basket"], t.n);
        // Running courses need an even count to meet at the tile edge.
        let rows = if t.has(&["wooden pavem"]) {
            14.
        } else if pattern == "running" {
            8.
        } else {
            7.
        };
        if t.has(&["concrete park"]) {
            // Parking areas are poured in larger plain slabs.
            squares(PAVER, &c, &joint, 2., 96.).text(c"surface", "concrete")
        } else if t.has(&["conc"]) {
            setts(&c, &joint, "running", 8., 4., 56.).text(c"surface", "concrete")
        } else if t.has(&["dark and light", "light and dark"]) {
            // The first named shade covers most of the stones.
            let (lead, other) = if t.at(0) == "dark" {
                ("#5a5a58", "#b5b4af")
            } else {
                ("#b5b4af", "#5a5a58")
            };
            let mix = [lead, &shade(lead, 0.9), &shade(lead, 1.08), other].map(String::from);
            setts(lead, &joint, "random", 7., 4., 56.).list(c"palette", mix.to_vec())
        } else if t.has(&["mixed pavers"]) {
            let mix = ["#9d9a92", "#6f6e6b", "#b89c79", "#a0705a", "#c3bdae"];
            setts(&c, &joint, "random", 7., 4., 56.)
                .list(c"palette", mix.map(String::from).to_vec())
        } else if t.has(&["stone pavers"]) {
            setts(&c, &joint, "running", 6., 3., 54.)
        } else if t.has(&["pavers 2"]) {
            setts(&c, &joint, "stack", 8., 4., 48.).text(c"surface", "concrete")
        } else if t.has(&["rough pavement"]) {
            let mut out = setts(&c, &joint, pattern, 6., 4., 60.).num(c"jointWidth", 7.);
            out.bump = 1.;
            out
        } else if t.has(&["pavement gray 04"]) {
            setts(&c, &joint, "running", 12., 4., 48.)
        } else if t.has(&["pavement 0"]) && t.at(0) == "pavement" && t.n > 4 {
            // The numbered series repeats its bonds in a smaller unit.
            setts(&c, &joint, pattern, 10., 6., 48.)
        } else {
            setts(&c, &joint, pattern, rows, 4., 56.)
        }
    } else {
        let swept = t.has(&["swept"]);
        let pits = if t.has(&["pitted"]) { 2.2 } else { 0.6 };
        let stain = if t.has(&["stain", "dirt", "old"]) {
            0.36
        } else {
            0.14
        };
        let mut out = cast(&c, 60. + 12. * (t.n % 4) as f64, stain, pits, 0.25 + vary);
        if swept {
            out.texture = "broom";
            out = out.num(c"broom", if t.has(&["heavy"]) { 1.8 } else { 1. });
        }
        if t.has(&["garage"]) {
            out = out.flag(c"joints", true);
        }
        out
    };
    // A two-color label is laid as a mix of both stones.
    if t.swatches().len() > 1 {
        let mut mix = family(&c);
        mix.truncate(3);
        let other = t.second(&c);
        mix.extend([shade(&other, 0.92), other]);
        out.params.retain(|(key, _)| *key != c"palette");
        out = if matches!(out.texture, "tile-grid" | "hex-tile") {
            out.text(c"color2", mix[4].as_str()).num(c"mix", 0.45)
        } else {
            out.list(c"palette", mix)
        };
    }
    if rough < 0.3 {
        out.rough = rough;
    }
    if t.has(&["damaged", "cracked"]) {
        out.bump += 0.25;
    }
    out
}

fn landscape(t: &Label) -> Look {
    const EARTH: &str = "Ground/Mulch & Soil";
    const ROCKS: &str = "Ground/Gravel & Stone";
    let soil = |c: &str, pebbles: f64, ripples: f64, size: f64, rough: f64| {
        look(EARTH, c, "soil", (size, size), rough, 0.5)
            .text(c"color2", shade(c, 0.76))
            .num(c"pebbles", pebbles)
            .num(c"ripples", ripples)
    };
    let pebble = |c: &str, cells: f64, size: f64| {
        look(ROCKS, c, "gravel", (size, size), 0.88, 0.9)
            .list(c"palette", family(c))
            .num(c"cells", cells)
    };
    let litter = |c: &str, cells: f64| {
        look(EARTH, c, "mulch", (36., 36.), 0.98, 0.8)
            .list(c"palette", family(c))
            .num(c"cells", cells)
    };
    let grass = |c: &str, dry: &str, size: f64| {
        look("Ground/Turf & Grass", c, "grass", (size, size), 0.98, 0.5).text(c"color2", dry)
    };
    if t.has(&["cliff", "rock "]) && !t.has(&["rabs"]) {
        let moss = t.has(&["moss"]);
        let tones: &[&str] = if t.has(&["desert"]) {
            &["#c08a5e", "#b06d47", "#d0a87a", "#9a5f45"]
        } else if t.has(&["brown"]) {
            &["#84694f", "#6d5341", "#9a7f62", "#75655a"]
        } else if t.has(&["dark"]) {
            &["#3e3f41", "#4b4742", "#33383c", "#57534e"]
        } else if t.has(&["alternative"]) {
            &["#8b8f7c", "#9b8780", "#7a8790", "#a39a80"]
        } else {
            &["#8c8c89", "#75777a", "#a19e97", "#696763"]
        };
        let (tone, form) = matrix(tones, &[0, 1, 2, 3, 4], t.n);
        let crack = shade(tone, 0.4);
        let form = if t.has(&["chunky"]) {
            form % 2
        } else if t.has(&["jagged"]) {
            2
        } else if t.has(&["smooth"]) {
            3
        } else if t.has(&["rough"]) {
            4
        } else {
            form
        };
        let size = 72. + 12. * (t.n % 3) as f64;
        // Loose rock is rounded with open gaps. A cliff is one split face.
        let loose = t.at(0) == "rock" && t.has(&["grey", "desert"]);
        let mut out = match form {
            0 if loose => rubble(tone, &crack, 6., size, 6.).num(c"pillow", 1.2),
            1 if loose => rubble(tone, &crack, 10., size, 5.).num(c"pillow", 1.2),
            3 if loose => cast(tone, size, 0.3, 2.2, 0.9),
            0 => rubble(tone, &crack, 4., size, 2.),
            1 => rubble(tone, &crack, 7., size, 1.5),
            2 => ledge(tone, 9., size, 0.9),
            3 => cast(tone, size, 0.4, 0.4, 0.5),
            _ => look(ROCKS, tone, "stucco", (size, size), 0.95, 1.)
                .num(c"cells", 7.)
                .num(c"roughness", 1.),
        }
        .category(ROCKS);
        if moss {
            let green = pick(&["#66753c", "#536b35", "#7a8248"], t.n);
            let amount = if t.has(&["full"]) { 0.62 } else { 0.22 };
            out.color = blend(tone, green, amount);
            out.params.retain(|(key, _)| *key != c"palette");
            let mut mix = family(&out.color);
            mix.push(green.to_string());
            if !t.has(&["full"]) {
                mix.push(tone.to_string());
            }
            out = out.list(c"palette", mix);
        }
        return out;
    }
    let step = pick(&[1., 0.84, 1.14, 0.93], t.n);
    let size = 36. + 6. * (t.n % 5) as f64;
    // Series letters have no public key. Read them as clay, dirt, forest,
    // grass, leaves, mud, pebbles, rocky ground and sand.
    match t.at(0) {
        "grounda" => return soil("#8b7355", 0.4, 0., 48., 1.),
        "groundc" => return soil(&shade("#a27a58", step), 0.08, 0.2, size, 0.95),
        "groundd" => {
            let c = pick(&["#7a5c42", "#674b36", "#8d7053"], t.n);
            return soil(c, pick(&[0.15, 0.45, 0.3, 0.7], t.n), 0., size, 1.);
        }
        "groundf" => {
            let c = pick(&["#5e4630", "#6d5133", "#4d3d2b"], t.n);
            return litter(c, 24. + 6. * (t.n % 4) as f64);
        }
        "groundg" => {
            let c = pick(&["#5f8a3a", "#6d8541", "#4c7433", "#7f9150"], t.n);
            return grass(c, pick(&["#9a9a52", "#8a7650"], t.n), size + 24.);
        }
        "groundl" => {
            let c = pick(&["#a8622d", "#8a5a2a", "#b98534"], t.n);
            return look(EARTH, c, "foliage", (size, size), 0.95, 0.7)
                .list(c"palette", family(c))
                .num(c"cells", 22. + 4. * (t.n % 2) as f64);
        }
        "groundm" => {
            let c = pick(&["#4e3b2c", "#5e4937", "#3f3127"], t.n);
            return soil(c, 0.1 * (t.n % 4) as f64, 0.3, size, 0.42);
        }
        "groundp" => return pebble("#8d8475", 40., 30.),
        "groundr" => {
            let c = pick(&["#8a7a66", "#75706a", "#9b8468"], t.n);
            return soil(c, 0.95, 0., size, 0.97);
        }
        "grounds" => return soil("#d6c199", 0.04, 0.2, 60., 1.),
        // Beach sand carries shell fragments and tide ripples.
        "sandbea" => return soil("#deceaa", 0.16, 0.6, 60., 1.),
        "sandwav" => return soil("#d2b98a", 0., 1.2, 60., 1.),
        "roadmud" => return soil(&shade("#6a5440", step), 0.3, 1., 72., 0.5),
        "grasssh" => return grass("#678f3f", "#8fa052", 36.),
        "snowice" => {
            return look(
                "Nature",
                shade("#e9f0f4", step),
                "soil",
                (60., 60.),
                0.5,
                0.35,
            )
            .text(c"color2", "#d3e0e8")
            .num(c"pebbles", 0.)
        }
        "icefine" => {
            return look("Nature", "#c4dce6", "marble", (48., 48.), 0.08, 0.05)
                .text(c"color2", "#f3fafc")
                .num(c"veins", 3.)
                .num(c"sharp", 14.)
        }
        "pebbles" if t.has(&["beach"]) => {
            let mix = ["#a7a59d", "#d8d3c6", "#77797a", "#bfa88b", "#5f5d59"];
            return pebble("#a7a59d", 30., 30.).list(c"palette", mix.map(String::from).to_vec());
        }
        "pebbles" => return pebble(&shade("#a09786", step), 22. + 4. * t.n as f64, 30.),
        // Beside the plain and beach series, the short B label reads as brown.
        "stonesb" => return pebble("#85694f", 11., 48.),
        "stones" => return pebble(&shade("#8f8b84", step), 9. + t.n as f64, 48.),
        _ => {}
    }
    if t.has(&["autumn leaves"]) {
        look(
            "Nature/Foliage & Hedges",
            "#b5652a",
            "foliage",
            (24., 24.),
            0.95,
            0.6,
        )
        .list(
            c"palette",
            ["#c46b2b", "#a8432b", "#d99a3a", "#8a5a2a"]
                .map(String::from)
                .to_vec(),
        )
    } else if t.has(&["trees"]) {
        look(
            "Nature/Foliage & Hedges",
            "#3f652f",
            "foliage",
            (96., 96.),
            0.95,
            1.,
        )
        .num(c"cells", 18.)
    } else if t.has(&["mulch"]) {
        litter("#77736d", 32.)
    } else if t.has(&["lawn"]) {
        grass("#5b8f38", "#7ba34c", 48.)
    } else if t.has(&["muddy grass"]) && !t.has(&["forrest"]) {
        grass("#62703a", "#5a4632", 60.)
    } else if t.has(&["forrest ground-pair", "forest", "foliage", "twigs"]) {
        litter(
            if t.has(&["foliage"]) {
                "#6a6338"
            } else {
                "#5d4731"
            },
            20. + t.words.len() as f64 * 2.,
        )
    } else if t.has(&["gravel", "pebble"]) {
        let c = if t.has(&["sandy"]) {
            "#bda57e"
        } else {
            t_or(t, "#8d8374")
        };
        pebble(c, if t.has(&["heavy"]) { 18. } else { 48. }, 30.)
    } else if t.has(&["heavy rock"]) {
        pebble("#7f7a72", 9., 54.)
    } else if t.has(&["brush"]) {
        litter("#7b6a45", 18.)
    } else {
        let pebbles = if t.has(&["rock", "chunk"]) {
            0.85
        } else {
            0.25
        };
        let c = if t.has(&["roots"]) {
            "#65492f"
        } else {
            "#7d6045"
        };
        soil(c, pebbles, 0., 40. + 2. * t.text.len() as f64, 1.)
    }
}

/// Mud darkens the loose stones that lie in it.
fn t_or(t: &Label, fallback: &'static str) -> &'static str {
    if t.has(&["muddy"]) {
        "#6d5d4a"
    } else {
        fallback
    }
}

fn concrete(t: &Label) -> Look {
    let tones = [
        "#b8b4ab", "#9c9a95", "#c9c5bb", "#85847f", "#aba08f", "#6d6d6b", "#bfb39f", "#96a09f",
        "#d6d2c9",
    ];
    if t.at(0) == "concret" {
        let (c, (stain, pits, bump, size)) = matrix(
            &tones,
            &[
                (0.1, 0.3, 0.2, 60.),
                (0.32, 0.6, 0.3, 84.),
                (0.14, 2.4, 0.5, 48.),
                (0.45, 1.2, 0.45, 96.),
                (0.05, 0.05, 0.08, 72.),
            ],
            t.n,
        );
        return cast(c, size, stain, pits, bump);
    }
    if t.at(0) == "concrete" && t.n > 0 {
        let (c, size) = matrix(&tones[..6], &[48., 120.], t.n);
        return cast(c, size, 0.18, 0.7, 0.35).flag(c"joints", true);
    }
    if t.has(&["expansion"]) {
        return look(
            "Concrete & Paving/Broom & Exterior Slab",
            "#bdb8ae",
            "broom",
            (120., 120.),
            0.9,
            0.4,
        )
        .flag(c"joints", true);
    }
    if t.has(&["gold filled"]) {
        return look("Wall Tile", "#ece7dd", "marble", (24., 24.), 0.2, 0.05)
            .text(c"color2", "#c39a45")
            .num(c"veins", 2.)
            .num(c"warp", 5.)
            .num(c"sharp", 26.);
    }
    if t.has(&["grooved"]) {
        return look(
            "Concrete & Paving/Architectural Concrete",
            "#a9a7a1",
            "board-batten",
            (24., 24.),
            0.86,
            1.,
        )
        .num(c"battens", 8.)
        .num(c"width", 0.7)
        .num(c"grain", 0.05);
    }
    if t.has(&["perforated"]) {
        return perforated("#aaa8a2", 24., 1.).category("Concrete & Paving/Architectural Concrete");
    }
    if t.has(&["etched"]) {
        return cast("#b1ada4", 40., 0.3, 1.8, 0.7);
    }
    let second = usize::from(t.has(&["concrete1"]));
    cast(["#b3b0a8", "#a19e97"][second], 66., 0.16, 0.6, 0.3)
}

fn grunge(t: &Label) -> Look {
    let tones: &[&str] = match t.at(0) {
        "grungeb" => &[
            "#2c2b2a", "#3b3733", "#4a4540", "#24282b", "#443a33", "#565350", "#36312a", "#303538",
        ],
        "grunged" => &["#77695a", "#5f5448", "#8a7c69", "#6d6a63", "#7d5f47"],
        _ => &[
            "#e4e0d7", "#d3cec3", "#ece9e2", "#c4beb2", "#d9cfbd", "#cdd1d0", "#e1d6c6", "#b8b5ad",
            "#dcdcd8", "#cbbfaf",
        ],
    };
    let (c, form) = matrix(tones, &[0, 1, 2, 3, 4, 5], t.n);
    const CAT: &str = "Siding/Stucco & Plaster";
    match form {
        0 => cast(c, 72., 0.5, 1.5, 0.25).category(CAT),
        1 => look(CAT, c, "stucco", (48., 48.), 0.92, 0.45)
            .num(c"cells", 9.)
            .num(c"roughness", 1.),
        2 => look(CAT, c, "marble", (84., 84.), 0.85, 0.08)
            .text(c"color2", shade(c, 0.66))
            .num(c"veins", 1.)
            .num(c"warp", 5.)
            .num(c"sharp", 3.)
            .num(c"cloud", 0.3),
        3 => look(CAT, c, "fiber", (60., 60.), 0.95, 0.2).text(c"style", "batt"),
        4 => look(CAT, c, "brushed", (48., 48.), 0.7, 0.1).num(c"streak", 0.38),
        _ => look(CAT, c, "soil", (60., 60.), 0.96, 0.3)
            .text(c"color2", shade(c, 0.78))
            .num(c"pebbles", 0.12),
    }
}

fn stucco(t: &Label) -> Look {
    const CAT: &str = "Siding/Stucco & Plaster";
    let coat = |c: &str, cells: f64, rough: f64, bump: f64, size: f64| {
        look(CAT, c, "stucco", (size, size), 0.93, bump)
            .num(c"cells", cells)
            .num(c"roughness", rough)
    };
    if t.has(&["plaster 0"]) {
        let (c, (cells, rough, bump)) = matrix(
            &[
                "#ece6da", "#d8ccb6", "#c5bfb4", "#dcb999", "#b9a88e", "#a7aaa6", "#e3d9b9",
                "#c99b7c", "#8f9a92", "#f1efe9",
            ],
            &[
                (22., 0.5, 0.4),
                (6., 0.3, 0.2),
                (40., 0.8, 0.6),
                (11., 1., 0.8),
            ],
            t.n,
        );
        return coat(c, cells, rough, bump, 42.);
    }
    let fallback = if t.has(&["alice"]) {
        "#d9cbb1"
    } else if t.has(&["harry"]) {
        "#cdbb9b"
    } else if t.has(&["ralph"]) {
        "#b9ab97"
    } else if t.has(&["west coast"]) {
        "#dcc7a4"
    } else {
        "#e5ddce"
    };
    // "Sand Finish" is the texture. The color follows it.
    let named = t.swatches();
    let c = match named.last() {
        Some(last) if t.has(&["sand finish"]) => t.weather(last),
        _ => t.color(fallback),
    };
    if t.has(&["over stone"]) {
        let size = if t.has(&["filbert"]) { 72. } else { 60. };
        return rubble(&c, &blend(&c, "#f0eadf", 0.5), 5., size, 24.).category(CAT);
    }
    let size = 36. + 8. * (t.n % 4) as f64;
    if t.has(&["plaster wall"]) {
        coat(&c, 10., 0.2, 0.16, size)
    } else if t.has(&["trowel", "plaster"]) {
        coat(&c, 7., 0.45, 0.35, size)
    } else if t.has(&["sprayed", "rough"]) {
        coat(
            &c,
            if t.has(&["sprayed"]) { 48. } else { 16. },
            1.,
            0.9,
            size,
        )
    } else if t.has(&["sand finish"]) {
        coat(&c, 64., 0.5, 0.35, size)
    } else {
        coat(&c, 22., 0.65, 0.6, size)
    }
}

// Countertops and metals.

fn marble(color: &str, vein: &str, veins: f64, warp: f64, sharp: f64, size: f64) -> Look {
    look(
        "Countertops/Marble",
        color,
        "marble",
        (size, size),
        0.14,
        0.,
    )
    .text(c"color2", vein)
    .num(c"veins", veins)
    .num(c"warp", warp)
    .num(c"sharp", sharp)
}

fn counter(t: &Label) -> Look {
    const QUARTZ: &str = "Countertops/Quartz & Quartzite";
    if t.at(0) == "marble" && t.n > 0 {
        let ((c, v), (veins, warp, sharp, size)) = matrix(
            &[
                ("#f1efea", "#8f8e8b"),
                ("#e6dfd1", "#a98f69"),
                ("#262627", "#d2cec4"),
                ("#5a4335", "#c9ad8d"),
                ("#5d7263", "#cfdacb"),
                ("#d9b9a6", "#9a6350"),
                ("#9b9c9c", "#e4e4e1"),
                ("#7c2f2b", "#dcb9aa"),
                ("#c9b28c", "#8b6e46"),
                ("#34465a", "#b9c6cf"),
                ("#efe8dc", "#c29a4a"),
                ("#cfd3d2", "#5f676b"),
            ],
            &[
                (1., 2.4, 7., 60.),
                (2., 3.6, 4., 48.),
                (3., 1.6, 14., 72.),
                (1., 5.5, 3., 54.),
                (4., 2.8, 9., 60.),
                (2., 1.2, 22., 84.),
            ],
            t.n,
        );
        if t.has(&["tiles"]) {
            return squares("Flooring/Tile/Natural Stone", c, &shade(c, 0.8), 3., 36.)
                .text(c"surface", "marble")
                .text(c"vein", v);
        }
        return marble(c, v, veins, warp, sharp, size);
    }
    if t.has(&["butcher"]) {
        return planks(
            "Countertops/Butcher Block",
            ("#c99c66", "#94683c"),
            1.5,
            0.4,
            0.04,
        );
    }
    if t.has(&["terrazzo"]) {
        let pavilion = t.has(&["pavilion"]);
        return look(
            "Countertops/Quartz & Quartzite",
            if pavilion { "#e9e5db" } else { "#d5d2cb" },
            "terrazzo",
            (24., 24.),
            0.18,
            0.,
        )
        .num(c"cells", if pavilion { 30. } else { 52. })
        .num(c"density", 0.5);
    }
    if t.has(&["concrete counter", "excava"]) {
        let c = if t.has(&["excava"]) {
            "#8b8177"
        } else {
            "#a3a19b"
        };
        return cast(c, 48., 0.24, 0.4, 0.06).category("Countertops/Soapstone & Concrete");
    }
    if t.has(&["granite", "stonegr"]) {
        let c = if t.has(&["africa"]) {
            "#b98f69"
        } else {
            pick(&["#8d8a86", "#2c2c2d", "#6b4f41", "#b9b2a6"], t.n)
        };
        return look("Countertops/Granite", c, "granite", (24., 24.), 0.14, 0.)
            .list(
                c"palette",
                vec![
                    shade(c, 0.35),
                    shade(c, 1.35),
                    shade(c, 0.7),
                    "#d6cec0".into(),
                ],
            )
            .num(c"flecks", 0.5)
            .num(c"big", 0.2);
    }
    if t.has(&["alpine", "stonequ"]) {
        let c = if t.has(&["alpine"]) {
            "#dedbd3"
        } else {
            "#cbc6bb"
        };
        return look(QUARTZ, c, "speckle", (24., 24.), 0.14, 0.).num(c"density", 0.34);
    }
    if t.has(&["stoneso"]) {
        let c = pick(&["#464b4c", "#5a5f5d"], t.n);
        return marble(c, "#a0a6a3", 1., 2., 16., 54.).category("Countertops/Soapstone & Concrete");
    }
    if t.has(&["stonetr"]) {
        return squares("Stone", "#d3c2a2", "#c6b595", 1., 48.).text(c"surface", "travertine");
    }
    if t.has(&["tilesre"]) {
        return tile(t);
    }
    if t.has(&["fluted"]) {
        return look(
            "Countertops/Marble",
            "#ece9e3",
            "board-batten",
            (12., 12.),
            0.2,
            1.,
        )
        .num(c"battens", 10.)
        .num(c"width", 0.7)
        .num(c"grain", 0.05);
    }
    // Ground color, vein color, veins, waviness and vein sharpness.
    let designs: &[(&str, &str, &str, f64, f64, f64)] = &[
        ("espresso", "#3c2e28", "#59463c", 1., 1.6, 5.),
        ("wild rice", "#a2917f", "#c8baa8", 2., 2.2, 5.),
        ("piatra", "#6b6a66", "#cfccc4", 1., 2.8, 26.),
        ("calacatta-caesar", "#f0eee9", "#a19d95", 1., 2., 8.),
        ("woodlands", "#dfd8ca", "#8a7a63", 2., 3.4, 10.),
        ("himalayan", "#e5e1d8", "#b3a48c", 1., 3.8, 5.),
        ("collarada", "#eeece6", "#8d9193", 2., 4.2, 9.),
        ("baja", "#ece3d0", "#c69c4f", 1., 3., 12.),
        ("belvedere quart", "#59594f", "#b8a27c", 2., 4., 5.),
        ("belvedere", "#5c5b52", "#cbb58e", 1., 5., 7.),
        ("viola", "#efe9e2", "#6b3942", 2., 4.4, 5.),
        ("rose bay", "#eee6e0", "#c09488", 1., 2.8, 9.),
        ("eternal calacatta", "#f3f0ea", "#bf9850", 1., 2.4, 10.),
        ("huntley", "#e9e7e1", "#7d7f80", 1., 3.2, 14.),
        ("marble streak", "#dcd9d2", "#66625c", 5., 0.8, 8.),
        ("black quartzite", "#242526", "#8f8e88", 2., 3.8, 12.),
        ("blue tempest", "#4d6478", "#c8b28c", 2., 5.2, 4.),
        ("bookmatched 1", "#e9e4da", "#7a6d5c", 1., 5., 4.),
        ("bookmatched 2", "#d9d2c6", "#4f4b46", 2., 5., 5.),
        ("bookmatched 3", "#cfc3b1", "#8b5f3e", 1., 6., 4.),
        ("bookmatched marble", "#f0ede7", "#5d5e60", 1., 4.6, 6.),
        ("bookmatched quartz", "#efeeea", "#a7a49d", 2., 4.6, 8.),
        ("bookmatched-5", "#3a3d40", "#c6b694", 1., 5.6, 5.),
        ("quartz 1", "#eae8e2", "#c6c2b8", 1., 1.4, 5.),
        ("custom quartzite", "#d6cdbd", "#9a8361", 3., 3.4, 6.),
        ("quartzite-2", "#c3c4bf", "#6f7a7c", 3., 3., 5.),
        ("gold rush", "#c9a05c", "#5b3a22", 2., 5.4, 4.),
        ("cosention", "#e4e1da", "#98958d", 2., 2.6, 6.),
        ("dilly", "#d7d9d6", "#6d7b74", 1., 3.6, 7.),
        ("fusion", "#6b8086", "#c49a63", 3., 5.8, 4.),
        ("travella", "#d8c6a8", "#a07c50", 4., 1., 5.),
        ("venato", "#e9e9e6", "#83868a", 3., 2.6, 6.),
        ("vigil", "#474a4e", "#b7babc", 2., 3., 10.),
        ("white 1", "#f4f3ef", "#b2b0ab", 1., 1.8, 9.),
        ("white 2", "#f1f0ec", "#9a9a98", 2., 2.4, 9.),
        ("white 3", "#efece4", "#bca98a", 1., 3., 8.),
        ("white 4", "#f3f3f1", "#7d8184", 1., 3.8, 14.),
        ("white 5", "#ebeae6", "#a6a39c", 3., 2., 7.),
        ("wyatt", "#ddd6ca", "#6b5847", 2., 3.2, 8.),
        ("lumix", "#e8dfd2", "#cda86f", 2., 4.8, 6.),
        ("porcelain", "#e7e5df", "#bbb7ae", 1., 1.2, 12.),
        ("labrodyte", "#2c5e63", "#7fb2ae", 3., 6., 3.),
        ("wellington", "#e2ddd2", "#7c756a", 1., 2.8, 11.),
        ("white eagle", "#efeeea", "#6c6f73", 2., 3.6, 13.),
    ];
    if let Some((_, c, v, n, warp, sharp)) = designs.iter().find(|d| t.has(&[d.0])) {
        let mut out = marble(c, v, *n, *warp, *sharp, 72.);
        if t.has(&["quartz", "caesar", "huntley", "cambria"]) {
            out = out.category(QUARTZ);
        }
        return out;
    }
    let (c, v) = pick(
        &[
            ("#e8e5de", "#9b978f"),
            ("#cfc5b4", "#8f7a5c"),
            ("#7d7f80", "#cfcfca"),
        ],
        t.n,
    );
    marble(c, v, 2., 2.4 + 0.4 * t.n as f64, 7., 60.)
}

/// Round dark openings in a solid sheet.
fn perforated(color: &str, size: f64, stretch: f64) -> Look {
    look(
        "Metal",
        "#141516",
        "penny-tile",
        (size * stretch, size * 1.0104),
        0.4,
        0.5,
    )
    .text(c"joint", color)
    .num(c"pairs", 6.)
    .num(c"size", 0.62)
    .num(c"variation", 0.)
}

fn metal(t: &Label) -> Look {
    const BRUSHED: &str = "Metal/Brushed & Satin";
    const AGED: &str = "Metal/Galvanized & Patinated";
    let c = if t.has(&["dekton"]) {
        // Dekton is a sintered stone, although the list files it with metals.
        return cast("#58534e", 60., 0.4, 0.2, 0.06)
            .category("Countertops/Solid Surface & Laminate");
    } else if t.has(&["oil"]) {
        "#3e3027"
    } else if t.has(&["copper"]) {
        "#b87048"
    } else if t.has(&["bronze"]) {
        "#7d5b39"
    } else if t.has(&["brass"]) {
        "#c0994f"
    } else if t.has(&["gold"]) {
        "#d0a548"
    } else if t.has(&["chrome"]) {
        "#d4d7da"
    } else if t.has(&["nickel"]) {
        "#b5b0a5"
    } else if t.has(&["iron"]) {
        "#3b3a39"
    } else if t.has(&["aluminum"]) {
        "#c5c8ca"
    } else if t.has(&["black"]) {
        "#303133"
    } else if t.has(&["dark"]) {
        "#56585b"
    } else if t.has(&["brushed steal"]) {
        // Plain steel is darker than stainless.
        "#989b9e"
    } else if t.has(&["blue"]) {
        "#6d8398"
    } else if t.has(&["ivory"]) {
        "#e0d8c3"
    } else {
        "#afb1b2"
    };
    let c = shade(c, pick(&[1., 1.05, 0.92, 0.84], t.n.min(3)));
    let c = c.as_str();
    let screen = |size: f64, angle: f64| {
        look("Metal", c, "chain-link", (size, size), 0.4, 0.)
            .metal(0.7)
            .opacity(0.99)
            .angle(angle)
    };
    if t.has(&["diamond metal"]) {
        return screen(3., 0.);
    }
    if t.has(&["square mesh"]) {
        return screen(1.5, 45.);
    }
    if t.has(&["gold grid"]) {
        return screen(2., 45.);
    }
    if t.has(&["braided"]) {
        return look("Metal", c, "fabric", (2., 2.), 0.35, 0.8)
            .metal(0.8)
            .num(c"threads", 16.)
            .text(c"weave", "basket");
    }
    if t.has(&["diamond plate"]) {
        let rough = if t.has(&["stainless"]) { 0.24 } else { 0.42 };
        return look("Metal", c, "pavers", (12., 12.), rough, 0.9)
            .metal(0.8)
            .text(c"pattern", "basket")
            .text(c"surface", "plain")
            .text(c"joint", shade(c, 0.86))
            .num(c"cols", 8.)
            .num(c"jointWidth", 16.)
            .num(c"variation", 0.02)
            .angle(45.);
    }
    if t.has(&["oval"]) {
        return perforated(c, 6., 2.).metal(0.7);
    }
    if t.has(&["perforat"]) {
        return perforated(c, if t.has(&["panel"]) { 12. } else { 6. }, 1.).metal(0.7);
    }
    if t.has(&["corrugat", "wave", "roll up"]) {
        let (panels, size) = if t.has(&["mesh"]) {
            (12., 12.)
        } else if t.has(&["wave"]) {
            (4., 16.)
        } else {
            (8., 21.)
        };
        let out = look(
            "Siding/Architectural Metal",
            c,
            "board-batten",
            (size, size),
            0.4,
            1.,
        )
        .metal(0.7)
        .num(c"battens", panels)
        .num(c"width", 0.5)
        .num(c"grain", 0.);
        return if t.has(&["roll up"]) {
            out.angle(90.)
        } else {
            out
        };
    }
    if t.has(&["sequin"]) {
        return look("Metal", c, "penny-tile", (4., 4.04), 0.14, 0.8)
            .metal(0.9)
            .text(c"joint", shade(c, 0.4))
            .num(c"size", 0.98);
    }
    if t.has(&["fretted", "knob end"]) {
        return look("Metal", c, "board-batten", (2., 2.), 0.2, 1.)
            .metal(0.95)
            .num(c"battens", if t.has(&["knob end"]) { 8. } else { 16. })
            .num(c"width", 0.5)
            .num(c"grain", 0.);
    }
    if t.has(&["strapped"]) {
        return squares(AGED, c, &shade(c, 0.5), if t.n == 2 { 4. } else { 2. }, 24.).metal(0.6);
    }
    if t.has(&["mercury"]) {
        return look("Glass & Mirror", "#c9ccca", "spangle", (18., 18.), 0.06, 0.)
            .metal(0.95)
            .num(c"contrast", 0.22);
    }
    if t.has(&["galvanized"]) {
        let cells = if t.has(&["steel"]) { 9. } else { 14. };
        return look(AGED, "#a9adb0", "spangle", (18., 18.), 0.42, 0.05)
            .metal(0.7)
            .num(c"cells", cells)
            .num(c"contrast", 0.09);
    }
    if t.has(&["metallic", "flake"]) {
        let heavy = if t.has(&["heavy"]) { 0.55 } else { 0.24 };
        return look("Metal", c, "speckle", (6., 6.), 0.28, 0.)
            .metal(0.5)
            .list(
                c"palette",
                vec![shade(c, 1.3), shade(c, 0.7), "#f2f2ef".into()],
            )
            .num(c"density", heavy);
    }
    if t.has(&["rusty", "oxidized", "imperfect", "antique"]) {
        let patina = if t.has(&["oxidized"]) {
            "#4f9384"
        } else if t.has(&["rusty"]) {
            "#8b4a29"
        } else {
            "#5c4128"
        };
        let mix = if t.has(&["rusty", "oxidized"]) {
            0.5
        } else {
            0.12
        };
        return look(AGED, blend(c, patina, mix), "marble", (36., 36.), 0.62, 0.2)
            .metal(0.45)
            .text(c"color2", patina)
            .num(c"veins", if t.has(&["panel"]) { 3. } else { 1. })
            .num(c"warp", 6.)
            .num(c"sharp", 2.)
            .num(c"cloud", 0.25);
    }
    if t.has(&["hammered", "rough"]) {
        let cells = if t.has(&["hammered"]) { 10. } else { 30. };
        return look("Metal", c, "stucco", (12., 12.), 0.46, 0.7)
            .metal(0.85)
            .num(c"cells", cells)
            .num(c"roughness", 1.);
    }
    if t.has(&["polished", "059", "chrome"]) && !t.has(&["brushed"]) {
        return flat("Metal", c, if t.has(&["polished"]) { 0.05 } else { 0.09 }).metal(1.);
    }
    let rough = if t.has(&["brushed", "stainless", "appliance"]) {
        0.3
    } else {
        0.2
    };
    let size = if t.has(&["large flat"]) {
        48.
    } else {
        12. + t.n.min(9) as f64
    };
    look(BRUSHED, c, "brushed", (size, size), rough, 0.04)
        .metal(0.9)
        .num(
            c"streak",
            if t.has(&["brushed", "custom"]) {
                0.14
            } else {
                0.06
            },
        )
}

// Roofs, siding and cladding.

fn shingle(color: &str, rows: f64, tabs: f64, size: Size, bump: f64) -> Look {
    look(
        "Roofing/Architectural Shingles",
        color,
        "shingles",
        size,
        0.95,
        bump,
    )
    .list(c"palette", family(color))
    .num(c"rows", rows)
    .num(c"tabs", tabs)
}

fn roof(t: &Label) -> Look {
    const METAL: &str = "Roofing/Standing Seam Metal";
    const TILE: &str = "Roofing/Clay & Concrete Tile";
    if t.has(&["acoustic"]) {
        return squares("Building Materials", "#ecebe6", "#d6d5d0", 2., 48.)
            .text(c"surface", "travertine");
    }
    let c = t.color(if t.has(&["spanish", "clay"]) {
        "#b5623f"
    } else if t.has(&["cambridge"]) {
        "#5a5249"
    } else if t.has(&["seam"]) {
        "#7d8488"
    } else if t.has(&["metal"]) {
        "#8e9496"
    } else if t.has(&["wood"]) {
        "#8d6848"
    } else {
        "#4b4b4d"
    });
    if t.has(&["felt"]) {
        return look(
            "Roofing/Flat & Membrane",
            "#343537",
            "fiber",
            (36., 36.),
            0.95,
            0.12,
        )
        .text(c"style", "wrap");
    }
    if t.has(&["wood"]) {
        return look(
            "Roofing/Wood Shake",
            c.as_str(),
            "cedar-shake",
            (48., 56.),
            0.94,
            0.85,
        )
        .text(c"color2", shade(&c, 0.62))
        .num(
            c"weathered",
            if t.wear() > 0.2 || t.has(&["grey"]) {
                0.7
            } else {
                0.1
            },
        );
    }
    if t.has(&["comp shingle", "single", "shingle siding"])
        || (t.has(&["shingle"]) && !t.has(&["clay"]))
    {
        let bump = if t.has(&["displacement"]) { 1.5 } else { 0.75 };
        let tabs = if t.has(&["single", "siding"]) { 6. } else { 3. };
        return shingle(
            &c,
            8.,
            tabs,
            (36., if t.has(&["cambridge"]) { 45. } else { 40. }),
            bump,
        );
    }
    if t.has(&["metal", "steel", "seam", "plates"]) {
        if t.has(&["steel", "plates"]) {
            return squares(
                METAL,
                &c,
                &shade(&c, 0.6),
                4.,
                if t.has(&["plates"]) { 72. } else { 48. },
            )
            .metal(0.5)
            .num(c"bevel", 20.)
            .num(c"variation", t.wear() * 0.7);
        }
        let peak = t.has(&["peak", "eak "]);
        let mut out = look(METAL, c.as_str(), "standing-seam", (48., 48.), 0.38, 0.8)
            .metal(0.45)
            .num(c"panels", if peak { 6. } else { 3. })
            .num(c"ribs", if peak { 2. } else { 0. })
            .num(
                c"seam",
                if t.wear() > 0.2 || t.has(&["standing"]) {
                    9.
                } else {
                    6.
                },
            );
        if t.has(&["rusty", "flaked", "damaged", "dirty"]) {
            out.rough = 0.72;
            out.metal = if t.has(&["rusty"]) { 0.15 } else { 0.28 };
        }
        if t.has(&["flaked"]) {
            // Lost paint leaves a duller coat with gray primer showing.
            out.color = blend(&out.color, "#9a9790", 0.25);
            out.rough = 0.86;
            out.metal = 0.12;
        }
        return out;
    }
    if t.has(&["stone", "slate"]) {
        let size = if t.has(&["tile"]) { 60. } else { 48. };
        let c = if t.has(&["roof wi"]) {
            blend(&c, "#66753f", 0.25)
        } else {
            c
        };
        return look(
            "Roofing/Slate",
            c.as_str(),
            "slate",
            (size, size),
            0.86,
            0.7,
        )
        .list(c"palette", family(&c))
        .num(c"rows", 8.)
        .num(c"cols", 4.);
    }
    if t.has(&["eave end"]) {
        let size = if t.has(&["3d"]) { 24. } else { 36. };
        return look(TILE, c, "barrel-tile", (size, 12.), 0.86, 1.)
            .text(c"color2", "#6f3a28")
            .num(c"cols", 3.)
            .num(c"rows", 1.);
    }
    let (cols, rows, size) = if t.has(&["japanese"]) {
        (5., 6., 60.)
    } else if t.has(&["large"]) {
        (4., 3., 60.)
    } else if t.has(&["til"]) {
        (6., 5., 54.)
    } else {
        (6., 4., 48.)
    };
    look(
        TILE,
        c.as_str(),
        "barrel-tile",
        (size, size),
        if t.has(&["ceramic"]) { 0.4 } else { 0.85 },
        0.9,
    )
    .text(
        c"color2",
        shade(&c, if t.has(&["dust"]) { 1.25 } else { 0.8 }),
    )
    .num(c"cols", cols)
    .num(c"rows", rows)
    .num(c"variation", t.wear())
}

fn siding(t: &Label) -> Look {
    let boards = |c: &str, exposure: f64, profile: &str, grain: f64, bump: f64| {
        look(
            "Siding/Lap & Clapboard",
            c,
            "lap-siding",
            (exposure * 8., exposure * 8.),
            0.72,
            bump,
        )
        .text(c"profile", profile)
        .num(c"boards", 8.)
        .num(c"grain", grain)
    };
    let c = t.color("#a98a68");
    if t.has(&["shake"]) {
        let c = if t.has(&["color"]) {
            pick(&["#7d8c8a", "#6d7f8c", "#8a7f6b"], t.n)
        } else {
            "#a47a50"
        };
        return look(
            "Siding/Shakes & Shingles",
            c,
            "cedar-shake",
            (48., 56.),
            0.9,
            0.85,
        )
        .text(c"color2", shade(c, 0.66));
    }
    if t.has(&["gridded"]) {
        return squares("Siding/Architectural Metal", "#8b9195", "#3f4346", 2., 48.)
            .metal(0.6)
            .num(c"bevel", 3.);
    }
    if t.has(&["log"]) {
        return look(
            "Siding/Log & Timber",
            "#b0814f",
            "log",
            (72., 48.),
            0.85,
            0.9,
        )
        .text(c"joint", "#8a6a48")
        .num(c"chink", 0.04);
    }
    if t.has(&["stacked", "slat", "japanese cedar", "sugi", "brown plank"]) {
        let width = if t.has(&["maple"]) {
            2.
        } else if t.has(&["timber", "slat"]) {
            4.
        } else {
            6.
        };
        let (a, b) = timber(t);
        let a = if t.has(&["brown", "stained"]) {
            "#6f4c33".to_string()
        } else {
            a
        };
        return planks("Siding/Log & Timber", (&a, &b), width, 0.8, 0.2);
    }
    if t.has(&["vinyl"]) {
        let c = if t.has(&["mauve"]) {
            "#a48b95"
        } else {
            "#dcd6c8"
        };
        let deep = if t.has(&["v-notch"]) { 0.9 } else { 0.55 };
        return boards(
            c,
            if t.has(&["v-notch"]) { 5. } else { 4. },
            "vinyl",
            0.4,
            deep,
        )
        .category("Siding/Dutch Lap & Vinyl");
    }
    if t.has(&["rustic"]) {
        let c = if t.has(&["painted"]) {
            "#8c9a94"
        } else if t.has(&["stained"]) {
            "#7a4e30"
        } else {
            "#9c7f5f"
        };
        return boards(c, 8., "dutch", 1., 0.8);
    }
    boards(
        &c,
        if t.has(&["fiber"]) { 7. } else { 6. },
        "bevel",
        0.35,
        0.6,
    )
}

/// Real exposure sizes with extra relief, because these entries are used on
/// a wall or roof surface rather than as a flat paint.
fn cladding(t: &Label) -> Look {
    let mut out = if t.has(&["lattice", "ivy"]) {
        general(t)
    } else if t.has(&["shingle roof"]) {
        shingle("#2d2d2f", 8., 3., (36., 45.), 1.)
    } else if t.has(&["spanish"]) {
        look(
            "Roofing/Clay & Concrete Tile",
            "#b5623f",
            "barrel-tile",
            (60., 60.),
            0.86,
            1.,
        )
        .text(c"color2", "#cb8557")
        .num(c"cols", 6.)
        .num(c"rows", 4.)
    } else if t.has(&["standing seam"]) {
        look(
            "Roofing/Standing Seam Metal",
            "#6b7072",
            "standing-seam",
            (48., 48.),
            0.36,
            1.,
        )
        .metal(0.5)
        .num(c"panels", 3.)
    } else if t.has(&["brick"]) {
        let c = if t.has(&["rabs"]) {
            "#96452f"
        } else {
            "#a45540"
        };
        brick(c, "#bdb5a6", 12., 4., (32., 32.), 0.16)
    } else if t.has(&["ledge rock"]) {
        if t.n == 2 {
            ledge("#847a6d", 14., 54., 0.6)
        } else {
            ledge("#a39177", 20., 48., 0.4)
        }
    } else if t.has(&["paneling"]) {
        look(
            "Wood/Wall & Ceiling Paneling",
            "#96653c",
            "board-batten",
            (48., 48.),
            0.5,
            0.5,
        )
        .num(c"battens", 8.)
        .num(c"width", 0.95)
        .num(c"grain", 0.9)
    } else if t.has(&["batten"]) {
        let c = if t.has(&["cream"]) {
            "#e8dec6"
        } else {
            "#ecebe5"
        };
        look(
            "Siding/Board & Batten",
            c,
            "board-batten",
            (48., 48.),
            0.75,
            1.,
        )
        .num(c"battens", 4.)
        .num(c"width", 0.2)
    } else if t.has(&["shake"]) {
        look(
            "Siding/Shakes & Shingles",
            "#a47a50",
            "cedar-shake",
            (48., 56.),
            0.9,
            1.,
        )
        .text(c"color2", "#6d4b2f")
    } else if t.has(&["belly band"]) {
        look(
            "Trim & Millwork",
            "#f1efe8",
            "lap-siding",
            (48., 12.),
            0.55,
            0.8,
        )
        .num(c"boards", 1.)
        .num(c"grain", 0.1)
    } else {
        let vinyl = t.has(&["vinyl"]);
        let exposure = if t.has(&["11"]) {
            11.
        } else if vinyl {
            4.
        } else {
            7.
        };
        look(
            "Siding/Lap & Clapboard",
            if vinyl { "#d9d2c2" } else { "#e4e0d6" },
            "lap-siding",
            (exposure * 8., exposure * 8.),
            0.7,
            1.,
        )
        .text(c"profile", if vinyl { "vinyl" } else { "bevel" })
        .num(c"boards", 8.)
    };
    if out.texture != "chain-link" {
        out.bump = 1.6;
    }
    out
}

// Tile and wallpaper.

fn tile(t: &Label) -> Look {
    const WALL: &str = "Wall Tile";
    const MOSAIC: &str = "Wall Tile/Mosaic & Hex";
    const SUBWAY: &str = "Wall Tile/Subway";
    const PRINT: &str = "Flooring/Tile/Porcelain & Ceramic";
    let grid = |cat: &'static str, c: &str, count: f64, size: f64, surface: &str| {
        squares(cat, c, &blend(c, "#cfcac0", 0.6), count, size).text(c"surface", surface)
    };
    let bond = |c: &str, w: f64, h: f64, offset: f64, surface: &str| {
        look(SUBWAY, c, "subway", (w * 4., h * 8.), 0.16, 0.35)
            .text(c"joint", blend(c, "#dcd8cf", 0.65))
            .text(c"surface", surface)
            .num(c"offset", offset)
    };
    let hexes = |c: &str, across: f64, surface: &str| {
        // Seven rows of four pairs, measured across the flats.
        let size = (across * 12. / 3f64.sqrt(), across * 7.);
        look(MOSAIC, c, "hex-tile", size, 0.3, 0.35)
            .text(c"joint", blend(c, "#cfcac0", 0.6))
            .text(c"surface", surface)
    };
    let zigzag = |c: &str, size: f64, surface: &str| {
        look(WALL, c, "pavers", (size, size), 0.24, 0.35)
            .text(c"pattern", "herringbone")
            .text(c"surface", surface)
            .text(c"joint", blend(c, "#d5d1c7", 0.6))
            .num(c"rows", 8.)
            .num(c"variation", 0.06)
    };
    let print = |c: &str, ink: &str, size: f64| {
        look(PRINT, c, "damask", (size, size), 0.5, 0.05).text(c"color2", ink)
    };
    let mosaic = |c: &str, other: &str, count: f64, size: f64| {
        squares(MOSAIC, c, "#c9c5bb", count, size)
            .text(c"color2", other)
            .text(c"surface", "glazed")
            .num(c"mix", 0.45)
            .num(c"variation", 0.12)
    };
    let chess = |c: &str, other: &str, size: f64, angle: f64| {
        look(PRINT, c, "checker", (size, size), 0.36, 0.25)
            .text(c"color2", other)
            .angle(angle)
    };
    if t.at(0) == "tiles" {
        let ((c, other), form) = matrix(
            &[
                ("#e9e5dc", "#4b4f52"),
                ("#8fa6a3", "#e4e0d5"),
                ("#b9754f", "#e8d9bd"),
                ("#3f5f7d", "#dfe5e6"),
                ("#6f7f62", "#d9d6c2"),
                ("#57575a", "#bdbab3"),
                ("#cbb795", "#8c6d4b"),
            ],
            &[0, 1, 2, 3, 4, 5, 6],
            t.n,
        );
        return match form {
            0 => grid(WALL, c, 4., 16., "glazed"),
            1 => bond(c, 6., 3., 0.5, "glazed"),
            2 => hexes(c, 3., "plain")
                .text(c"color2", other)
                .num(c"mix", 0.3),
            3 => mosaic(c, other, 12., 12.),
            4 => print(c, other, 8.),
            5 => chess(c, other, 16., 0.),
            _ => zigzag(c, 24., "stone"),
        };
    }
    match t.at(0) {
        "tilesel" => return bond("#d8d2c4", 12., 3., 0.33, "plain"),
        "tilesex" => return grid(WALL, "#a5a39c", 2., 24., "concrete"),
        "tileshe" => return hexes("#e8e5dd", 2., "glazed"),
        "tilesle" => return look(MOSAIC, "#7d8f6a", "penny-tile", (8., 8.1), 0.25, 0.5),
        "tilespe" => {
            return look(
                "Wall Tile/Penny Round",
                "#ece9e2",
                "penny-tile",
                (12., 12.12),
                0.2,
                0.4,
            )
        }
        "tilesre" => return bond(pick(&["#cfc9bd", "#8b9ca0"], t.n), 8., 4., 0., "plain"),
        "tilessq" => return grid(WALL, "#dedad0", 3., 12., "glazed"),
        _ => {}
    }
    let c = t.color(if t.has(&["spanish", "terra", "earthenware"]) {
        "#b96f49"
    } else if t.has(&["marble", "carrera", "carrara", "calacatta", "thassos"]) {
        "#eceae5"
    } else if t.has(&["slate", "dark"]) {
        "#5d6264"
    } else if t.has(&["granite", "basalt", "concrete"]) {
        "#8c8d8b"
    } else if t.has(&["iodine"]) {
        "#7a4a2d"
    } else if t.has(&["lotus", "molly", "southern"]) {
        "#d9c9bd"
    } else if t.has(&["lumimous", "zellige", "cloe"]) {
        "#e8e3d7"
    } else if t.has(&["travertine", "natural stone"]) {
        "#d3c3a5"
    } else {
        "#d9d5ca"
    });
    let c = c.as_str();
    // Nameless brand lines keep a fixed pairing chosen from their label.
    let key = t.text.bytes().map(usize::from).sum::<usize>();
    let ink = t.second(pick(
        &[
            "#36454f", "#8a4f35", "#2f6f72", "#5f5a54", "#a57a35", "#4d6b48",
        ],
        key,
    ));
    let ink = ink.as_str();
    let marbled = t.has(&["marble", "carrera", "carrara", "calacatta", "statuary"]);
    let surface = if marbled {
        "marble"
    } else if t.has(&["zellige", "hand"]) {
        "zellige"
    } else if t.has(&["slate"]) {
        "slate"
    } else if t.has(&["travertine", "natural stone"]) {
        "travertine"
    } else if t.has(&["stone", "granite", "basalt"]) {
        "stone"
    } else if t.has(&["concrete", "cement"]) {
        "concrete"
    } else if t.has(&["terra", "spanish", "earthenware"]) {
        "terracotta"
    } else {
        "glazed"
    };
    if t.text == "grout" {
        return cast("#d3cec3", 12., 0.03, 0.5, 0.1).category("Building Materials");
    }
    // "White Grout" and "See-through Grout" describe a laid tile.
    if t.has(&["putty"]) {
        return cast("#c4bfb4", 24., 0.06, 0.3, 0.12).category("Building Materials");
    }
    if t.has(&["rusty copper"]) {
        return mosaic("#8f5a3c", "#4f8276", 6., 12.).metal(0.4);
    }
    if t.has(&["subway", "running bond", "cloe", "bullnose"]) {
        let (w, h) = if t.has(&["modern"]) {
            (12., 3.)
        } else if t.has(&["cloe", "zellige"]) {
            (8., 2.5)
        } else if t.has(&["costa"]) {
            (12., 6.)
        } else {
            (6., 3.)
        };
        let mut out = bond(
            c,
            w,
            h,
            if t.has(&["geometric"]) { 0.33 } else { 0.5 },
            surface,
        );
        out.rough = if t.has(&["matte"]) {
            0.7 + 0.05 * t.n as f64
        } else {
            0.12
        };
        if t.has(&["subway gloss"]) {
            out.color = "#f3f2ee".into();
            out.rough = 0.05;
        }
        if t.has(&["see-through"]) {
            // Open joints read as shadow. One finish cannot clear only them.
            out = out.text(c"joint", "#45423d").num(c"jointWidth", 5.);
        }
        if t.has(&["bullnose"]) {
            out = out.num(c"bevel", 14.);
        }
        if t.has(&["glass", "mixed", "diamonds"]) {
            out = out
                .text(c"color2", ink)
                .num(c"mix", if t.has(&["diamonds"]) { 0.12 } else { 0.4 });
        }
        if t.has(&["metal"]) {
            out = out.metal(0.6);
        }
        return if t.has(&["turned"]) {
            out.angle(90.)
        } else {
            out
        };
    }
    if t.has(&["chevron", "herringbone"]) {
        if t.has(&["chevron"]) {
            return look(WALL, c, "herringbone", (24., 24.), 0.2, 0.35)
                .text(c"color2", shade(c, 0.93))
                .text(c"joint", blend(c, "#d5d1c7", 0.6))
                .flag(c"chevron", true)
                .num(c"rows", if t.has(&["split"]) { 12. } else { 8. })
                .num(c"cols", 2.)
                .num(c"variation", 0.08)
                .opacity(if t.has(&["translucent"]) { 0.8 } else { 1. });
        }
        return zigzag(
            c,
            if t.n == 2 {
                17.
            } else {
                22.6 + (key % 4) as f64
            },
            surface,
        );
    }
    if t.has(&["hex", "honeycomb", "cube", "kaleid"]) {
        let across = if t.has(&["6 in", "allora"]) {
            6.
        } else if t.has(&["elongated"]) {
            4.
        } else if t.has(&["mosaic"]) {
            1.
        } else {
            3.
        };
        if t.has(&["kaleid"]) {
            return hexes("#3c7f8b", 2., surface)
                .text(c"color2", "#d58a4c")
                .num(c"mix", 0.5)
                .num(c"variation", 0.16);
        }
        let mut out = hexes(c, across, surface);
        if t.has(&["elongated"]) {
            out.tile.1 *= 1.8;
        }
        return if t.has(&["split", "cube"]) {
            out.text(c"color2", ink).num(c"mix", 0.5)
        } else {
            out
        };
    }
    if t.has(&["pebble"]) {
        return rubble("#a69c8a", "#cfc8ba", 9., 12., 8.).category(MOSAIC);
    }
    if t.has(&["diamond", "harlequin", "diagonal", "cross", "trapezoid"]) {
        if t.has(&["stone", "granite"]) {
            return grid(
                PRINT,
                c,
                4.,
                if t.has(&["pattern"]) { 32. } else { 24. },
                surface,
            )
            .angle(45.);
        }
        return chess(c, ink, 10. + (key % 5) as f64 * 2., 45.);
    }
    if t.has(&["checkered", "square cut", "square-cut"]) {
        return if t.has(&["checkered"]) {
            chess("#e8e3d7", "#7f8f80", 8., 0.).text(c"surface", "zellige")
        } else {
            setts(
                c,
                "#c9bda5",
                "random",
                5.,
                4.,
                if t.has(&["square-cut"]) { 64. } else { 48. },
            )
            .text(c"surface", "travertine")
            .category("Flooring/Tile/Natural Stone")
        };
    }
    if t.has(&["rectangle mosaic"]) {
        // Chips of 1 by 2 inches.
        return mosaic(c, ink, 6., 12.).num(c"rows", 12.);
    }
    if t.has(&["retrospace"]) {
        return mosaic("#d8923f", "#3b7a7e", 6., 12.);
    }
    if t.has(&["spaz"]) {
        return mosaic("#c4553f", "#2f7c9c", 14., 14.).num(c"variation", 0.22);
    }
    if t.has(&["mosaic", "nabi", "owl"]) {
        return mosaic(
            c,
            ink,
            if t.has(&["mini", "slate"]) { 16. } else { 10. },
            12.,
        );
    }
    if t.has(&[
        "arabesque",
        "ogee",
        "fan-",
        "picket",
        "oval",
        "collar",
        "tubage",
        "arches",
        "teepee",
        "leaf",
    ]) {
        let long = if t.has(&["picket", "oval", "tubage"]) {
            2.2
        } else {
            1.1
        };
        let glass = t.has(&["glass"]);
        let c = if glass { "#cfe2dd" } else { c };
        let rough = if glass { 0.06 } else { 0.2 };
        return look(WALL, c, "penny-tile", (24., 24. * long), rough, 0.5)
            .text(c"joint", blend(c, "#d5d1c7", 0.6))
            .num(c"pairs", if t.has(&["fan-", "leaf"]) { 6. } else { 4. })
            .num(c"size", 0.97 - 0.01 * (key % 6) as f64);
    }
    if t.has(&["wolf striped", "wow-stripes"]) {
        // One column with alternate rows gives unbroken stripes.
        let wolf = t.has(&["wolf"]);
        let (c, ink) = if wolf {
            ("#d6d5d1", "#7d8083")
        } else {
            (c, ink)
        };
        return look(SUBWAY, c, "subway", (12., 16.), 0.16, 0.35)
            .text(c"color2", ink)
            .text(c"joint", blend(c, "#dcd8cf", 0.65))
            .text(c"surface", surface)
            .num(c"cols", 1.)
            .num(c"offset", 0.)
            .flag(c"checker", true)
            .angle(if wolf { 90. } else { 0. });
    }
    if t.text == "arrow tile" {
        // Opposed slanted pieces make rows of arrowheads.
        return look(PRINT, c, "herringbone", (24., 24.), 0.36, 0.25)
            .text(c"color2", shade(c, 0.94))
            .text(c"joint", ink)
            .flag(c"chevron", true)
            .num(c"rows", 6.)
            .num(c"cols", 2.)
            .num(c"jointWidth", 5.);
    }
    if t.has(&[
        "ribbon",
        "stripe",
        "flow",
        "zellige long",
        "6x36",
        "exe",
        "eichler",
    ]) {
        let out = bond(
            c,
            if t.has(&["6x36"]) { 36. } else { 12. },
            if t.has(&["6x36"]) { 6. } else { 2. },
            0.,
            surface,
        );
        let out = if t.has(&["white grout"]) {
            out.text(c"joint", "#f2f0ea")
        } else {
            out
        };
        return if t.has(&["turned"]) {
            out.angle(90.)
        } else {
            out
        };
    }
    if t.has(&[
        "star",
        "spanish",
        "moracco",
        "portuguese",
        "print",
        "peel",
        "casino",
        "fornaci",
        "arquivo",
        "stil",
        "pattern",
        "lace",
        "razzo",
        "cuadro",
        "crown",
        "rebecca",
        "stardust",
        "village",
        "geometr",
        "arrow",
        "triangle",
        "inlay",
    ]) {
        if t.has(&["floor tile"]) {
            return grid(PRINT, c, 2., 24., "terracotta");
        }
        if t.has(&["triangle", "arrow", "geometr", "inlay"]) {
            let out = chess(c, ink, 12. + (key % 4) as f64 * 3., 45.).num(c"bevel", 20.);
            return if t.has(&["gold", "copper"]) {
                out.metal(0.4)
            } else {
                out
            };
        }
        // Colors for the names that suggest one.
        let named = [
            ("moracco", "#e8e2d2", "#24557a"),
            ("north star", "#eceae4", "#2f4a6b"),
            ("stardust", "#e3e2df", "#8b97a3"),
            ("wild razzo", "#eadfca", "#b5532f"),
        ];
        let (c, ink) = named
            .iter()
            .find(|d| t.has(&[d.0]) && t.swatches().is_empty())
            .map_or((c, ink), |d| (d.1, d.2));
        return print(c, ink, 8. + (key % 5) as f64 * 2. + t.n as f64);
    }
    let (count, size) = if t.has(&["24x48"]) {
        let mut out = grid(PRINT, c, 1., 24., "marble").num(c"veins", 1.);
        out.tile = (24., 48.);
        return out;
    } else if t.has(&["7.75"]) {
        (3., 23.25)
    } else if t.has(&[
        "12 in",
        "stone tile",
        "granite",
        "travertine",
        "marble 1",
        "marble 2",
    ]) {
        (2., 24.)
    } else if t.has(&["2x2"]) {
        (6., 12.)
    } else if t.has(&["6 in"]) {
        (4., 24.)
    } else {
        (3., 12. + (key % 5) as f64 * 1.5)
    };
    if t.has(&["southern nest"]) {
        // Woven strips stand in for the nest drawing.
        return look(WALL, c, "pavers", (16., 16.), 0.2, 0.35)
            .text(c"pattern", "basket")
            .text(c"surface", surface)
            .text(c"joint", blend(c, "#cfcac0", 0.6))
            .num(c"cols", 4.);
    }
    let c = if t.has(&["jacob"]) { "#c3cfcb" } else { c };
    let mut out = grid(
        if surface == "glazed" {
            WALL
        } else {
            "Flooring/Tile/Natural Stone"
        },
        c,
        count,
        size,
        surface,
    );
    if t.has(&["bevel"]) {
        out = out.num(c"bevel", 24.);
    }
    if t.text == "marble 2 tile" {
        out = out
            .text(c"vein", "#6f6a63")
            .num(c"veins", 3.)
            .num(c"warp", 3.6);
    }
    if t.has(&["jolie", "glass"]) {
        out = out.metal(0.35);
    }
    out.rough = if surface == "glazed" { 0.14 } else { 0.5 };
    out
}

fn wallpaper(t: &Label) -> Look {
    const CAT: &str = "Wallpaper";
    // Label, ground, ink, repeat and pattern type.
    let papers: &[(&str, &str, &str, f64, u8)] = &[
        ("baby bells", "#e8e4d6", "#8fa7a0", 12., 0),
        ("ogee", "#f1f0ec", "#1f1f20", 14., 0),
        ("brown damask", "#7a5c43", "#a98a68", 21., 0),
        ("cactus", "#efe9da", "#64845c", 18., 1),
        ("damarose", "#e4cfc7", "#a8646a", 24., 0),
        ("fable", "#2f4a4a", "#c1a262", 27., 0),
        ("floral roll", "#eee6d8", "#b7788a", 20., 1),
        ("gold hex", "#f0ece1", "#bd9648", 12., 2),
        ("gold ornate", "#d8c089", "#a57c31", 18., 0),
        ("infinite tri", "#d9dbd8", "#56626a", 12., 3),
        ("jungle love", "#24443a", "#77a26a", 27., 1),
        ("antler", "#e7dfce", "#83694d", 25., 0),
        ("lamildecor", "#4b3225", "#bf9850", 21., 0),
        ("nomalanga", "#c97843", "#33251f", 24., 3),
        ("orainage", "#e9ddc3", "#99684f", 30., 1),
        ("marigold", "#d9a43c", "#77732f", 24., 1),
        ("scalamandre", "#9c2f2c", "#e8dfcf", 25., 0),
        ("squares-green", "#7f9a78", "#d9e0cf", 12., 3),
        ("squares", "#d8d3c8", "#8c877d", 12., 3),
        ("sunflower", "#f0dfae", "#c9902b", 20., 1),
        ("majestic", "#3b5668", "#c7d0cf", 20.5, 0),
        ("katsura", "#dfe3dc", "#6d8796", 27., 0),
        ("jungle wallpaper v2", "#e6dcc3", "#a9652f", 27., 1),
        ("tiger", "#2a3d30", "#c57d36", 27., 1),
        ("triangle meeting", "#8c6a4e", "#d6bf9c", 14., 3),
        ("poppies", "#e8e0cc", "#b83f30", 21., 1),
        ("upc", "#e4e4e0", "#7b8791", 20.5, 0),
        ("currant", "#ece3d2", "#7d3343", 25., 1),
        ("willow", "#d9d7b8", "#5f7a4d", 18., 1),
    ];
    let (_, c, ink, size, kind) = *papers
        .iter()
        .find(|p| t.has(&[p.0]))
        .unwrap_or(&("", "#e8e1d0", "#b9a986", 21., 0));
    let base = |texture: &'static str| look(CAT, c, texture, (size, size), 0.84, 0.03);
    match kind {
        // Leaf and flower drawings use a scattered botanical layer.
        1 => base("foliage")
            .list(
                c"palette",
                vec![blend(c, ink, 0.45), blend(c, ink, 0.7), c.to_string()],
            )
            .list(c"flowers", vec![ink.to_string(), shade(ink, 1.25)])
            .num(c"density", 0.4)
            .num(c"cells", 14.),
        2 => base("hex-tile").text(c"joint", ink).num(c"jointWidth", 5.),
        3 => base("checker")
            .text(c"color2", ink)
            .num(c"cols", 4.)
            .num(c"rows", 4.)
            .num(c"jointWidth", 0.)
            .angle(if t.has(&["tri", "nomal"]) { 45. } else { 0. }),
        _ => base("damask").text(c"color2", ink),
    }
}

// Textiles, rugs and artwork.

/// The source labels cut color names short. Group, code, color
/// and, for plaids, the second color.
const DYES: &[(&str, &str, &str, &str)] = &[
    ("damask", "ber", "#7a2f4a", ""),
    ("damask", "bla", "#29292b", ""),
    ("damask", "bor", "#5d2230", ""),
    ("damask", "bro", "#6e4c35", ""),
    ("damask", "bur", "#6b2333", ""),
    ("damask", "cel", "#a9bfa5", ""),
    ("damask", "fuc", "#b0407c", ""),
    ("damask", "gol", "#bd9648", ""),
    ("damask", "gra", "#8d8e8f", ""),
    ("damask", "ind", "#34406e", ""),
    ("damask", "ivo", "#e7dec8", ""),
    ("damask", "mad", "#a23b34", ""),
    ("damask", "mil", "#ede6d8", ""),
    ("damask", "mon", "#5e6c78", ""),
    ("damask", "nan", "#7d95a6", ""),
    ("damask", "nav", "#29365a", ""),
    ("damask", "ora", "#c66b33", ""),
    ("damask", "ori", "#a6503a", ""),
    ("damask", "pur", "#654a80", ""),
    ("damask", "red", "#9d2f2e", ""),
    ("damask", "sag", "#8f9c7c", ""),
    ("damask", "sil", "#b8babc", ""),
    ("damask", "tau", "#8f8071", ""),
    ("damask", "tur", "#3b9a9b", ""),
    ("damask", "umb", "#6b5540", ""),
    ("damask", "whi", "#efece5", ""),
    ("felt", "astra", "#3a4a78", ""),
    ("felt", "black", "#262628", ""),
    ("felt", "coppe", "#a9643f", ""),
    ("felt", "delug", "#2f7488", ""),
    ("felt", "don", "#8b3a5c", ""),
    ("felt", "gray", "#8a8b8c", ""),
    ("felt", "makar", "#8d6d63", ""),
    ("felt", "malta", "#b8a690", ""),
    ("felt", "mongo", "#b3a27f", ""),
    ("felt", "nutme", "#7c5238", ""),
    ("felt", "roti", "#c2a453", ""),
    ("felt", "sangu", "#8e2424", ""),
    ("felt", "sea", "#3f8f6d", ""),
    ("felt", "viola", "#75539a", ""),
    ("felt", "white", "#efeeea", ""),
    ("felt", "wool", "#a59d90", ""),
    ("hessian", "am", "#bf8a3a", ""),
    ("hessian", "ba", "#6d553f", ""),
    ("hessian", "be", "#cbb994", ""),
    ("hessian", "bl", "#2d2c2b", ""),
    ("hessian", "ce", "#a9ad6d", ""),
    ("hessian", "ch", "#4b4a49", ""),
    ("hessian", "de", "#4f6784", ""),
    ("hessian", "do", "#a7a29b", ""),
    ("hessian", "gu", "#5c6164", ""),
    ("hessian", "le", "#d2bb52", ""),
    ("hessian", "mo", "#6d7446", ""),
    ("hessian", "pl", "#67415c", ""),
    ("hessian", "si", "#a5593a", ""),
    ("hessian", "sp", "#94512f", ""),
    ("hessian", "wh", "#e9e4d8", ""),
    ("rib", "b", "#28282a", ""),
    ("rib", "c", "#b98d5e", ""),
    ("rib", "e", "#2f7a56", ""),
    ("rib", "h", "#a3a19f", ""),
    ("rib", "k", "#9f946f", ""),
    ("rib", "n", "#2b385a", ""),
    ("rib", "p", "#6c3f63", ""),
    ("rib", "s", "#a4302d", ""),
    ("rib", "t", "#2f7375", ""),
    ("rib", "v", "#6f5596", ""),
    ("pique", "blac", "#29292a", ""),
    ("pique", "blue", "#4a6f9b", ""),
    ("pique", "bott", "#234a38", ""),
    ("pique", "brow", "#6f4d37", ""),
    ("pique", "burg", "#6a2434", ""),
    ("pique", "casp", "#adc0c4", ""),
    ("pique", "corn", "#6a86c2", ""),
    ("pique", "dark", "#3b3d42", ""),
    ("pique", "eggp", "#4d3150", ""),
    ("pique", "emer", "#2c7c57", ""),
    ("pique", "gold", "#c29a45", ""),
    ("pique", "gray", "#8f9091", ""),
    ("pique", "gree", "#568052", ""),
    ("pique", "khak", "#a4976f", ""),
    ("pique", "lead", "#5e6266", ""),
    ("pique", "mauv", "#9d7f92", ""),
    ("pique", "navy", "#29355a", ""),
    ("pique", "oliv", "#6e6c40", ""),
    ("pique", "pea", "#8fa556", ""),
    ("pique", "plum", "#69405f", ""),
    ("pique", "red", "#a63431", ""),
    ("pique", "rust", "#9b502e", ""),
    ("pique", "taup", "#8f8172", ""),
    ("pique", "viol", "#70569a", ""),
    ("pique", "whit", "#efede7", ""),
    ("plaid", "abbe", "#5c6b4d", "#d8cfae"),
    ("plaid", "autu", "#a7572e", "#dcb36a"),
    ("plaid", "blue", "#3f5f8a", "#d5dce3"),
    ("plaid", "bran", "#7d4a32", "#d3b58c"),
    ("plaid", "bucc", "#a03030", "#2d2a2a"),
    ("plaid", "cosm", "#4b4470", "#a6a0c2"),
    ("plaid", "ding", "#61747a", "#cfc4a5"),
    ("plaid", "lotu", "#b9798a", "#ecdcd8"),
    ("plaid", "nand", "#37564c", "#a5423a"),
    ("plaid", "nova", "#2e4468", "#a94442"),
    ("plaid", "purp", "#644a7d", "#cbbdd4"),
    ("plaid", "roma", "#8c3a35", "#c9a86a"),
    ("plaid", "rosa", "#c47f86", "#f0e2da"),
    ("plaid", "scho", "#26365a", "#c9a044"),
    ("plaid", "tuna", "#56646e", "#c8745a"),
    ("quilted", "aq", "#5fafb1", ""),
    ("quilted", "ch", "#4a4a4c", ""),
    ("quilted", "co", "#bf7257", ""),
    ("quilted", "em", "#2e7b57", ""),
    ("quilted", "fo", "#3a5a3f", ""),
    ("quilted", "go", "#bf9848", ""),
    ("quilted", "ma", "#7a2c33", ""),
    ("quilted", "na", "#2a385c", ""),
    ("quilted", "pl", "#6b4262", ""),
    ("quilted", "pu", "#6a4e88", ""),
    ("quilted", "ru", "#9a5130", ""),
    ("quilted", "wa", "#c7b79f", ""),
    ("quilted", "wh", "#eeebe4", ""),
];

fn dye(group: &str, code: &str) -> Option<(&'static str, &'static str)> {
    DYES.iter()
        .find(|d| d.0 == group && d.1 == code)
        .map(|d| (d.2, d.3))
}

fn weave(
    category: &'static str,
    color: &str,
    other: &str,
    threads: f64,
    style: &str,
    size: f64,
) -> Look {
    let out = look(category, color, "fabric", (size, size), 0.94, 0.28)
        .text(c"color2", other)
        .num(c"threads", threads);
    if style.is_empty() {
        out
    } else {
        out.text(c"weave", style)
    }
}

fn hide(color: &str, cells: f64, crease: f64, rough: f64) -> Look {
    look(
        "Leather/Smooth Nappa & Pebbled",
        color,
        "leather",
        (10., 10.),
        rough,
        0.4,
    )
    .num(c"cells", cells)
    .num(c"crease", crease)
}

/// Blinds, shades, shutters and curtains.
fn window(t: &Label) -> Look {
    const CAT: &str = "Fabric/Drapery & Sheers";
    let c = t.color(if t.has(&["wood"]) {
        "#a87e53"
    } else {
        "#b9b1a3"
    });
    let c = c.as_str();
    let slats = |pitch: f64, rough: f64, metal: f64, grain: f64| {
        look(CAT, c, "lap-siding", (pitch * 8., pitch * 8.), rough, 0.9)
            .metal(metal)
            .num(c"boards", 8.)
            .num(c"grain", grain)
            .num(c"shadow", 0.7)
    };
    let folds = |count: f64, size: f64, rough: f64| {
        look(CAT, c, "board-batten", (size, size), rough, 0.9)
            .num(c"battens", count)
            .num(c"width", 0.5)
            .num(c"grain", 0.04)
    };
    if t.has(&["day and"]) {
        // Day and night shades alternate sheer and solid bands.
        let ratio = if t.has(&["wavy"]) { 0.36 } else { 0.5 };
        let out = look(CAT, c, "wallpaper-stripes", (24., 24.), 0.85, 0.1)
            .text(c"color2", blend(c, "#f5f3ee", 0.6))
            .num(c"stripes", if t.has(&["wavy"]) { 6. } else { 4. })
            .num(c"ratio", ratio)
            .angle(90.);
        return if t.has(&["patterned"]) {
            out.num(c"stripes", 8.)
        } else {
            out
        };
    }
    let other = t.second("#eeebe3");
    if t.has(&["checkered"]) {
        return look(CAT, c, "checker", (8., 8.), 0.92, 0.1)
            .text(
                c"color2",
                if other == "#8f8f8c" {
                    "#eeebe3"
                } else {
                    other.as_str()
                },
            )
            .num(c"jointWidth", 0.)
            .num(c"cols", 4.)
            .num(c"rows", 4.);
    }
    if t.has(&["striped"]) {
        return look(CAT, c, "wallpaper-stripes", (18., 18.), 0.92, 0.1)
            .text(c"color2", other)
            .num(c"stripes", 4.);
    }
    if t.has(&["pattern"]) {
        let size = if t.has(&["leaf"]) {
            12.
        } else if t.has(&["patterned blue and"]) {
            // Its second color is cut from the label.
            24.
        } else if t.has(&["flower", "sunflow", "rose"]) {
            16.
        } else {
            20.
        };
        let ink = if t.swatches().len() > 1 {
            other
        } else {
            blend(c, "#f5f1e6", 0.55)
        };
        let rough = if t.has(&["flat"]) { 0.7 } else { 0.92 };
        // The print hides most creases, so they show as deeper relief.
        let bump = if t.has(&["wrin"]) { 0.5 } else { 0.1 };
        return look(CAT, c, "damask", (size, size), rough, bump).text(c"color2", ink);
    }
    if t.has(&["wooden window 50", "metal window 50"]) {
        // The label is cut before "Shutters". Blinds have their own entries.
        return if t.has(&["metal"]) {
            slats(3.5, 0.36, 0.55, 0.)
        } else {
            slats(3.5, 0.45, 0., 0.8)
        };
    }
    if t.has(&["shut", "window s"]) && !t.has(&["roller"]) {
        return slats(3.5, 0.45, 0., if t.has(&["wood"]) { 0.8 } else { 0.05 });
    }
    if t.has(&["roller"]) {
        return slats(1.5, 0.42, 0.5, 0.);
    }
    if t.has(&["roman"]) {
        return slats(8., 0.94, 0., 0.1);
    }
    if t.has(&["pleat", "plea"]) {
        if t.has(&["white and red"]) {
            return look(CAT, "#ebe8e0", "wallpaper-stripes", (12., 12.), 0.9, 0.4)
                .text(c"color2", "#9c4031")
                .num(c"stripes", 6.)
                .angle(90.);
        }
        return slats(1., 0.93, 0., 0.);
    }
    if t.has(&["metal"]) {
        return slats(1., 0.34, 0.6, 0.);
    }
    if t.has(&["wood"]) {
        return slats(2., 0.5, 0., 0.9);
    }
    if t.has(&["flat"]) {
        return weave(CAT, c, &shade(c, 0.94), 64., "", 6.);
    }
    if t.has(&["satin"]) {
        return folds(6., 30., 0.36);
    }
    if t.has(&["wrinkl", "wri "]) {
        return folds(9., 27., 0.9);
    }
    folds(
        6.,
        if t.has(&["curtains", "curtain"]) {
            36.
        } else {
            30.
        },
        0.94,
    )
}

fn carpet(t: &Label) -> Look {
    let step = pick(&[1., 0.82, 1.14, 0.7, 0.92], t.n);
    let (c, category, pile, loops, size) = if t.has(&["commercial"]) {
        (
            pick(&["#5f6a75", "#6d675e", "#4a4d52", "#7a5a4e"], t.n),
            "Flooring/Carpet/Berber & Loop",
            0.09,
            true,
            18.,
        )
    } else if t.has(&["loop", "multi", "jute"]) {
        (
            pick(&["#bcab8f", "#9a8f80", "#d2c5ae"], t.n),
            "Flooring/Carpet/Berber & Loop",
            0.16,
            true,
            24.,
        )
    } else if t.has(&["plush"]) {
        let list: &[&str] = if t.has(&["desi"]) {
            &["#7d8a92", "#8d6f7b"]
        } else {
            &["#cbbda5", "#b09c80"]
        };
        (
            pick(list, t.n),
            "Flooring/Carpet/Plush & Cut Pile",
            0.12,
            false,
            30.,
        )
    } else if t.has(&["twist"]) {
        (
            pick(&["#b6a58c", "#8f7f6b", "#cdbfa9", "#a2958a"], t.n),
            "Flooring/Carpet/Frieze & Textured",
            0.26,
            false,
            24.,
        )
    } else {
        (
            pick(&["#a89a86", "#7f8388"], t.n),
            "Flooring/Carpet/Plush & Cut Pile",
            0.16,
            false,
            24.,
        )
    };
    let c = shade(c, step);
    if t.has(&["check", "pat "]) {
        return look(category, c.as_str(), "checker", (12., 12.), 1., 0.4)
            .text(c"color2", shade(&c, 0.72))
            .num(c"jointWidth", 0.);
    }
    let (pile, size, bump) = if t.has(&["loop pile"]) {
        // Level loops are lower and tighter than cut and loop.
        (0.1, 18., 0.38)
    } else if t.has(&["multi"]) {
        (0.3, 30., 0.8)
    } else if t.has(&["carpet fin"]) {
        (0.08, 14., 0.3)
    } else {
        (pile, size, 0.45)
    };
    let out = look(category, c, "carpet", (size, size), 1., bump)
        .num(c"pile", pile + 0.01 * t.n as f64)
        .num(c"variation", 0.06);
    if loops {
        out.text(c"pattern", "berber")
    } else {
        out
    }
}

fn textile(t: &Label) -> Look {
    const LINEN: &str = "Fabric/Linen & Cotton";
    const TWILL: &str = "Fabric/Twill & Wool";
    const THICK: &str = "Fabric/Boucle & Basketweave";
    const VELVET: &str = "Fabric/Velvet & Suede";
    const SHEER: &str = "Fabric/Drapery & Sheers";
    if t.at(0) == "carpet" || (t.at(0) == "fabric" && t.at(1) == "carpet") {
        return carpet(t);
    }
    if t.word(&["50"]) {
        return window(t);
    }
    if t.at(0) == "interior" {
        return weave(THICK, "#8a7d6d", "#c9bda8", 24., "basket", 5.);
    }
    if t.has(&["suede"]) {
        let c = if t.has(&["patc"]) {
            "#8b6a4c"
        } else {
            t_suede(t)
        };
        let size = if t.has(&["patc"]) { 12. } else { 24. };
        return look(VELVET, c, "velvet", (size, size), 0.96, 0.12).num(c"sheen", 0.1);
    }
    if t.has(&["leather"]) {
        let base = if t.has(&["leather bl"]) {
            "#29282a"
        } else if t.has(&["natural", "douglas"]) {
            "#b98a5c"
        } else if t.has(&["tintable"]) {
            "#d9d4ca"
        } else if t.has(&["stamped"]) {
            "#6a3f28"
        } else {
            "#7b4c30"
        };
        let c = t.color(base);
        if t.has(&["stamped"]) {
            return look(
                "Leather/Full-Grain & Saddle",
                c.as_str(),
                "damask",
                (12., 12.),
                0.45,
                0.5,
            )
            .text(c"color2", shade(&c, 0.72));
        }
        if t.text == "leather 1" {
            // Also filed with the closet finishes.
            return general(t);
        }
        if t.has(&["aged"]) {
            let cells = if t.has(&["brown2"]) { 40. } else { 56. };
            return hide(&c, cells, 0.9, 0.62).category("Leather/Distressed & Pull-Up");
        }
        let soft = if t.has(&["soft", "natural"]) {
            0.6
        } else {
            0.4
        };
        return hide(&c, 60. + 8. * t.n as f64, 0.4, soft);
    }
    if t.at(0) != "fabric" {
        return upholstery(t);
    }
    let code = t.at(2);
    if t.at(1) == "knit" && code == "rib" {
        let (c, _) = dye("rib", t.at(3)).unwrap_or(("#8f8c86", ""));
        return look(THICK, c, "board-batten", (4., 4.), 0.95, 0.8)
            .num(c"battens", 12.)
            .num(c"width", 0.55)
            .num(c"grain", 0.15);
    }
    if let Some((c, other)) = dye(t.at(1), code) {
        let deep = shade(c, 0.78);
        return match t.at(1) {
            "damask" => {
                let ink = if t.n == 11 {
                    blend(c, "#f0e8d4", 0.3)
                } else {
                    deep
                };
                look(
                    TWILL,
                    c,
                    "damask",
                    (if t.n == 11 { 14. } else { 9. }, 14.),
                    0.6,
                    0.12,
                )
                .text(c"color2", ink)
            }
            "felt" => look(TWILL, c, "fiber", (18., 18.), 1., 0.25).text(c"style", "batt"),
            "hessian" => weave(THICK, c, &deep, 28., "", 4.).num(c"slub", 0.6),
            "pique" => weave(
                LINEN,
                c,
                &shade(c, 0.88),
                if t.n == 32 { 40. } else { 56. },
                "basket",
                3.,
            ),
            "plaid" => look(TWILL, c, "checker", (6., 6.), 0.95, 0.12)
                .text(c"color2", other)
                .num(c"cols", 6.)
                .num(c"rows", 6.)
                .num(c"jointWidth", 2.)
                .text(c"joint", blend(c, other, 0.5)),
            _ => quilt(c, 12.),
        };
    }
    // Remaining fiber types: ground, weft, threads, weave and repeat.
    let cloths: &[(&str, &str, &str, f64, &str, f64, &'static str)] = &[
        (
            "basket wea 002",
            "#8c7a63",
            "#b9a88c",
            16.,
            "basket",
            4.,
            THICK,
        ),
        ("basket", "#b7a588", "#a08e72", 24., "basket", 4., THICK),
        ("boucle", "#d8cfbf", "#bfb4a2", 18., "basket", 5., THICK),
        ("canvas wea", "#a79a80", "#c5baa1", 32., "basket", 4., LINEN),
        ("canvas", "#cdc2a9", "#bbb097", 40., "", 4., LINEN),
        ("cashmere", "#b9a58f", "#ae9a84", 96., "twill", 5., TWILL),
        ("chenille c", "#8c5f58", "#7a514b", 22., "", 4., THICK),
        ("chenille f", "#6f7f86", "#5f6e75", 26., "", 4., THICK),
        ("chenille t", "#a3906c", "#8f7d5b", 20., "twill", 4., THICK),
        ("cotton bro", "#e0dace", "#d2ccc0", 88., "", 4., LINEN),
        ("cotton twi", "#9d9074", "#b3a78c", 64., "twill", 4., TWILL),
        ("cotton 001", "#e9e5db", "#dcd7cc", 56., "", 4., LINEN),
        ("cotton 002", "#a9b4ba", "#98a4ab", 60., "", 4., LINEN),
        ("cotton 003", "#cda79a", "#bf988b", 60., "", 4., LINEN),
        ("cotton 01", "#ddd5c2", "#cbc3b0", 48., "", 5., LINEN),
        ("creases", "#c8c3b8", "#bbb6ab", 48., "", 18., LINEN),
        ("denim 001", "#3f587a", "#aab6c4", 64., "twill", 3., TWILL),
        ("denim 002", "#2c3b55", "#8492a6", 64., "twill", 3., TWILL),
        ("denim 003", "#7f97b2", "#d3dbe3", 64., "twill", 3., TWILL),
        ("denim plai", "#4d6787", "#b7c2ce", 72., "twill", 4., TWILL),
        ("denim prin", "#36506f", "#c9b98f", 56., "twill", 5., TWILL),
        ("fleece", "#c9c4bb", "#bdb8af", 20., "", 6., THICK),
        ("knit brush", "#a99c92", "#9b8e84", 24., "", 4., THICK),
        ("knit cable", "#e2d9c6", "#cfc5b0", 10., "basket", 6., THICK),
        ("knit inter", "#737c85", "#666f78", 32., "", 3., THICK),
        ("linen 001", "#d8cfbd", "#c7bda9", 40., "", 3., LINEN),
        ("linen 002", "#a89f8c", "#c0b7a4", 40., "", 3., LINEN),
        ("linen coar", "#bfae8e", "#a99878", 24., "", 4., LINEN),
        ("linen plai", "#dfd8c9", "#d3cbbb", 52., "", 3., LINEN),
        ("modeled co", "#d5cab4", "#c4b9a3", 52., "", 8., LINEN),
        ("modeled de", "#45597a", "#9cabbd", 60., "twill", 8., TWILL),
        ("modeled li", "#cfc4ae", "#bcb19a", 36., "", 8., LINEN),
        ("modeled ny", "#3c4a45", "#33403c", 110., "", 6., LINEN),
        ("modeled po", "#8792a0", "#7a8593", 90., "", 6., LINEN),
        ("modeled wo", "#6d5f54", "#83756a", 34., "twill", 8., TWILL),
        ("muslin", "#ece5d4", "#ddd5c3", 44., "", 5., SHEER),
        ("panama", "#c6b795", "#ab9c7b", 28., "basket", 3., LINEN),
        ("polyester 001", "#5b6b7d", "#526172", 100., "", 4., LINEN),
        ("polyester 002", "#8b8d8c", "#7e807f", 100., "", 4., LINEN),
        ("polyester 003", "#a5604f", "#965445", 100., "", 4., LINEN),
        ("polyester 004", "#4f6f5f", "#466355", 100., "", 4., LINEN),
        ("polyester 005", "#d1c6b2", "#c2b7a3", 100., "", 4., LINEN),
        ("rope", "#b7a07a", "#957f5b", 8., "twill", 5., THICK),
        ("string", "#cbbd9f", "#a99b7d", 12., "", 4., THICK),
        ("towel", "#dfe3e2", "#d1d6d5", 30., "", 4., THICK),
        ("tweed", "#75695b", "#b5a892", 36., "twill", 4., TWILL),
        ("twill weav", "#7d8472", "#969d8b", 48., "twill", 3., TWILL),
        ("twining", "#a58d68", "#7d6846", 14., "twill", 5., THICK),
        ("weave rug", "#a3563f", "#d1b48a", 16., "basket", 8., THICK),
        ("wicker", "#a87a49", "#7f5831", 10., "basket", 6., THICK),
        ("wool 001", "#8f8778", "#7f7768", 40., "twill", 4., TWILL),
        ("wool 002", "#4f545b", "#5f656c", 40., "twill", 4., TWILL),
        ("tarp", "#3f6f9f", "#4d7dad", 24., "basket", 6., LINEN),
        ("metallic", "#a9a49a", "#d6d1c4", 72., "twill", 3., TWILL),
        ("taffeta", "#7d5168", "#94677e", 110., "", 5., SHEER),
        ("silk shant", "#c9b489", "#bba67b", 100., "", 6., SHEER),
        ("silk tussa", "#b38d55", "#c59f66", 84., "", 6., SHEER),
    ];
    let body = t.words[1..].join(" ");
    if let Some((_, c, other, threads, style, size, cat)) =
        cloths.iter().find(|d| body.starts_with(d.0))
    {
        let mut out = weave(*cat, c, other, *threads, style, *size);
        if t.has(&["boucle", "string", "tussa", "shant", "towel", "fleece"]) {
            out = out.num(c"slub", 0.7);
        }
        if t.has(&["boucle"]) {
            out.tile = (*size + (t.n % 2) as f64, *size);
        }
        if t.has(&["silk", "taffeta", "metallic"]) {
            out.rough = 0.34;
            out.metal = if t.has(&["metallic"]) { 0.45 } else { 0. };
        }
        return out;
    }
    if t.has(&["corduroy", "rib weave"]) {
        let (c, count) = if t.has(&["corduroy c"]) {
            ("#8a6440", 16.)
        } else if t.has(&["corduroy"]) {
            ("#5d6a4b", 8.)
        } else {
            ("#8c8a86", 20.)
        };
        return look(TWILL, c, "board-batten", (4., 4.), 0.94, 0.8)
            .num(c"battens", count)
            .num(c"width", 0.6)
            .num(c"grain", 0.12);
    }
    if t.has(&["velvet"]) {
        let (c, sheen) = if t.has(&["coa"]) {
            ("#6b2f3b", 0.12)
        } else if t.has(&["cru"]) {
            ("#2f5a52", 0.34)
        } else {
            ("#374a78", 0.2)
        };
        return look(VELVET, c, "velvet", (24., 24.), 0.8, 0.12).num(c"sheen", sheen);
    }
    if t.has(&["jacquard"]) {
        let (c, ink) = pick(
            &[
                ("#5a4a6b", "#b7a6c4"),
                ("#8c3f3a", "#d6ac7a"),
                ("#36596a", "#a9c2c4"),
                ("#6f6a45", "#cfc593"),
                ("#77593f", "#cdb18a"),
            ],
            t.n,
        );
        return look(TWILL, c, "damask", (8. + (t.n % 5) as f64, 10.), 0.6, 0.15)
            .text(c"color2", ink);
    }
    if t.has(&["silk diamo"]) {
        return look(SHEER, "#c4aa72", "checker", (3., 3.), 0.34, 0.1)
            .text(c"color2", "#d6be88")
            .num(c"jointWidth", 0.)
            .angle(45.);
    }
    if t.has(&["vichy", "stri"]) {
        return if t.has(&["squa"]) {
            look(LINEN, "#b7403c", "checker", (2., 2.), 0.94, 0.1)
                .text(c"color2", "#f1ede4")
                .num(c"jointWidth", 0.)
        } else {
            look(LINEN, "#4a6d9b", "wallpaper-stripes", (4., 4.), 0.94, 0.1)
                .text(c"color2", "#f1ede4")
                .num(c"stripes", 8.)
        };
    }
    if t.has(&["zigzag twi 049"]) {
        // A twill zigzag is finer than the woven one.
        return look(TWILL, "#5c544b", "herringbone", (3., 3.), 0.95, 0.24)
            .text(c"color2", "#8b8072")
            .text(c"joint", "#3f3a34")
            .flag(c"chevron", true)
            .num(c"rows", 12.)
            .num(c"jointWidth", 2.);
    }
    if t.has(&["zig"]) {
        let (c, size) = pick(&[("#8a7a62", 5.), ("#4f5d6b", 6.), ("#9a5640", 8.)], t.n);
        return look(TWILL, c, "herringbone", (size, size), 0.95, 0.3)
            .text(c"color2", shade(c, 0.72))
            .text(c"joint", "#e6dfcf")
            .flag(c"chevron", true)
            .num(c"rows", 12.)
            .num(c"jointWidth", 4.);
    }
    // Wrinkled cloth: broad soft relief rather than visible threads.
    let c = pick(
        &[
            "#c9c3b7", "#8d9aa3", "#a98d78", "#6f7668", "#d9cdb9", "#57565c",
        ],
        t.n,
    );
    look(LINEN, c, "stucco", (30., 30.), 0.92, 0.45)
        .num(c"cells", 4.)
        .num(c"roughness", 0.8)
}

fn t_suede(t: &Label) -> &'static str {
    if t.has(&["tan"]) {
        "#b08a5e"
    } else if t.has(&["faux"]) {
        "#8f7a66"
    } else {
        "#6d594a"
    }
}

fn quilt(color: &str, size: f64) -> Look {
    squares(
        "Fabric/Boucle & Basketweave",
        color,
        &shade(color, 0.6),
        4.,
        size,
    )
    .num(c"bevel", 46.)
    .num(c"jointWidth", 2.)
    .num(c"variation", 0.01)
    .angle(45.)
}

fn upholstery(t: &Label) -> Look {
    const LINEN: &str = "Fabric/Linen & Cotton";
    const THICK: &str = "Fabric/Boucle & Basketweave";
    if t.has(&["kravet"]) {
        look(
            "Fabric/Twill & Wool",
            "#56779c",
            "checker",
            (12., 12.),
            0.94,
            0.12,
        )
        .text(c"color2", "#ded5c2")
        .num(c"cols", 6.)
        .num(c"rows", 6.)
    } else if t.has(&["jacquard"]) {
        look(
            "Fabric/Twill & Wool",
            "#7a6a55",
            "damask",
            (13., 13.),
            0.6,
            0.15,
        )
        .text(c"color2", "#c3b08d")
    } else if t.has(&["speaker"]) {
        perforated("#38393b", 2., 1.6).category(THICK)
    } else if t.has(&["tufted"]) {
        quilt("#8a7a68", 24.)
    } else if t.has(&["reeded"]) {
        look(LINEN, "#d9d2c3", "board-batten", (10., 10.), 0.94, 0.7)
            .num(c"battens", 10.)
            .num(c"width", 0.6)
    } else if t.has(&["pillow case", "pillow-"]) {
        let (c, size) = if t.has(&["large"]) {
            ("#e4dfd3", 6.)
        } else if t.has(&["small"]) {
            ("#dcd6c9", 3.)
        } else if t.has(&["stretch"]) {
            ("#e0dbd0", 9.)
        } else {
            ("#7f8f95", 4.)
        };
        weave(LINEN, c, &shade(c, 0.94), 60., "", size)
    } else if t.has(&["fluffy"]) {
        look(THICK, "#e6dfd2", "carpet", (12., 12.), 1., 0.9).num(c"pile", 0.3)
    } else if t.has(&["neon"]) {
        weave(LINEN, "#5ff02e", "#4cd61f", 48., "", 4.)
    } else if t.has(&["shade"]) {
        weave("Fabric/Drapery & Sheers", "#efe5d2", "#e2d7c2", 52., "", 4.)
            .opacity(0.72)
            .class("translucent")
    } else if t.has(&["linen curtain"]) {
        weave("Fabric/Drapery & Sheers", "#e3dac8", "#d6ccb8", 40., "", 5.).num(c"slub", 0.5)
    } else if t.has(&["linen sofa"]) {
        weave(LINEN, "#c3b69f", "#aea189", 30., "", 4.).num(c"slub", 0.5)
    } else if t.has(&["linen"]) {
        weave(LINEN, "#d9d0bf", "#cbc1ae", 40., "", 3.).num(c"slub", 0.45)
    } else if t.has(&["bi-directional"]) {
        weave(THICK, "#8d8576", "#cbc2b0", 24., "basket", 4.)
    } else if t.has(&["dark"]) {
        weave(LINEN, "#45454a", "#36363b", 48., "", 4.)
    } else if t.has(&["taupe"]) {
        weave(LINEN, "#8f8071", "#7f7062", 48., "", 4.)
    } else if t.has(&["couch"]) {
        weave(THICK, "#8c9396", "#a4abad", 32., "twill", 5.)
    } else {
        weave(THICK, "#b5a890", "#9c8f78", 28., "", 4.)
    }
}

fn rug(t: &Label) -> Look {
    const CAT: &str = "Decor/Rugs";
    if t.has(&["tatami"]) {
        return look(CAT, "#c2b27a", "grasscloth", (36., 72.), 0.95, 0.35);
    }
    if t.has(&["cubes"]) {
        return look(CAT, "#9db8c9", "hex-tile", (48., 48.5), 1., 0.2)
            .text(c"color2", "#d4e1e8")
            .text(c"joint", "#c3d3dc")
            .num(c"mix", 0.5)
            .num(c"jointWidth", 0.);
    }
    if t.has(&["patchwork", "colca", "elk", "frans", "aeside"]) {
        let (c, ink) = if t.has(&["patchwork"]) {
            ("#8f5a4b", "#c9b48f")
        } else if t.has(&["colca"]) {
            ("#d8cdb8", "#6b625a")
        } else if t.has(&["elk"]) {
            ("#6e5a47", "#d9ccb4")
        } else if t.has(&["frans"]) {
            ("#ccbfa9", "#a7977f")
        } else {
            ("#8ba3ab", "#dfe2dc")
        };
        return look(
            CAT,
            c,
            "damask",
            (if t.has(&["patchwork"]) { 24. } else { 40. }, 40.),
            1.,
            0.25,
        )
        .text(c"color2", ink);
    }
    if t.has(&["kids"]) {
        // Bright play squares, 12 inches each.
        return look(CAT, "#e6b04a", "tile-grid", (72., 72.), 1., 0.2)
            .text(c"color2", "#4f9fc0")
            .text(c"joint", "#f1ece0")
            .num(c"cols", 6.)
            .num(c"rows", 6.)
            .num(c"mix", 0.5);
    }
    if t.has(&["lemaster"]) {
        return look(CAT, "#b7a68c", "carpet", (24., 24.), 1., 0.5)
            .text(c"pattern", "berber")
            .num(c"pile", 0.2);
    }
    if t.has(&["west elm rug2"]) {
        return look(CAT, "#e7e0d2", "checker", (48., 48.), 1., 0.2)
            .text(c"color2", "#59616a")
            .num(c"cols", 4.)
            .num(c"rows", 4.)
            .num(c"jointWidth", 0.)
            .angle(45.);
    }
    let persian = t.has(&["persi", "aztec", "tree", "medallion"]);
    let (style, size) = if t.has(&["lotus"]) {
        ("round", (96., 96.))
    } else if persian {
        (
            if t.has(&["aztec"]) {
                "runner"
            } else {
                "bordered"
            },
            (96., 120.),
        )
    } else if t.has(&["arizona"]) {
        ("runner", (60. + 12. * t.n as f64, 96.))
    } else {
        ("modern", (72. + 12. * t.n as f64, 108.))
    };
    // The tint recolors the shared rug weave without another image.
    let tint = match t.swatches().first() {
        Some(c) => blend(c, "#ffffff", 0.45),
        None => {
            let key = t.text.bytes().map(usize::from).sum::<usize>();
            pick(
                &[
                    "#e9d9c4", "#c9d6dc", "#e6c4b0", "#d3dcc6", "#f4efe4", "#d5cbe0", "#efe0ad",
                ],
                key,
            )
            .to_string()
        }
    };
    let tint = if t.has(&["worn"]) {
        blend(&tint, "#d8ccb8", 0.5)
    } else {
        tint
    };
    let mut out = look(CAT, "#ffffff", "furn-rug", size, 1., 0.).text(c"style", style);
    out.tint = tint;
    out
}

fn art(t: &Label, index: usize) -> Look {
    let (style, tint) = if t.has(&["egyptian"]) {
        ("geometric", pick(&["#f0d9a4", "#e6c58c", "#f3e6c4"], t.n))
    } else if t.has(&["mid-century", "starburst", "vector", "wall"]) {
        (
            "geometric",
            pick(&["#ffffff", "#fff0dc", "#e4eef0", "#f6e2d2"], t.n),
        )
    } else if t.has(&["bw", "black"]) {
        // The painter has no monochrome mode, so these are cool gray toned.
        (
            if t.has(&["photograph"]) {
                "landscape"
            } else {
                "abstract"
            },
            "#b9bcc0",
        )
    } else if t.has(&[
        "mountain", "sunset", "road", "cactus", "cattle", "grass", "forrest", "woods", "house",
        "distant", "balcony",
    ]) {
        let tint = if t.has(&["sunset"]) {
            "#f2c6a8"
        } else {
            pick(
                &["#ffffff", "#ffe9cf", "#dce9f2", "#e7f0d8", "#f0dcd6"],
                t.n,
            )
        };
        ("landscape", tint)
    } else if t.has(&["blue"]) {
        ("abstract", "#bcd3ea")
    } else if t.has(&["blood", "fire", "orange"]) {
        ("abstract", "#f3bda2")
    } else {
        (
            "abstract",
            pick(&["#ffffff", "#fdf1de", "#e9eef2", "#f1e4ea"], index),
        )
    };
    let size = if t.has(&[
        "portrait", "girl", "poster", "egyptian", "face", "geisha", "mother",
    ]) {
        (24., 36.)
    } else if style == "landscape" {
        (48., 30. + 2. * (t.n % 4) as f64)
    } else {
        (36., 36.)
    };
    let mut out = look("Decor/Art", "#ffffff", "furn-art", size, 0.8, 0.).text(c"style", style);
    out.tint = tint.to_string();
    out.seed = Some(100 + index as u32);
    out
}

// Everything that is filed by use rather than by substance.

fn glass(t: &Label) -> Look {
    const CAT: &str = "Glass & Mirror";
    let pane = |c: &str, rough: f64, opacity: f64| flat(CAT, c, rough).opacity(opacity);
    if t.has(&["filament"]) {
        return flat("Lighting", "#ffc46b", 0.4).glow(4.);
    }
    if t.has(&["troffer"]) {
        return squares("Lighting", "#eef0ee", "#b8bcbc", 4., 24.)
            .num(c"bevel", 40.)
            .glow(0.8);
    }
    if t.has(&["pool"]) {
        return pool(t);
    }
    if t.has(&["mercury"]) {
        return metal(t);
    }
    if t.has(&["curtain"]) {
        return weave("Fabric/Drapery & Sheers", "#fbf8f2", "#efece5", 72., "", 4.)
            .opacity(0.45)
            .class("translucent");
    }
    if t.has(&["brick"]) {
        return squares(CAT, "#cfe3e2", "#e9eae6", 4., 32.)
            .num(c"bevel", 18.)
            .num(c"jointWidth", 5.)
            .opacity(0.6);
    }
    if t.has(&["gridded"]) {
        let bar = if t.has(&["gold"]) {
            "#bd9648"
        } else {
            "#2b2c2d"
        };
        return squares(CAT, "#cfe2e6", bar, 4., 48.)
            .num(c"jointWidth", 9.)
            .opacity(0.5);
    }
    if t.has(&["fluted", "reeded", "striped"]) {
        let count = if t.has(&["striped"]) { 6. } else { 16. };
        return look(
            CAT,
            if t.has(&["reeded"]) {
                "#dbe8e6"
            } else {
                "#d5e6ea"
            },
            "board-batten",
            (12., 12.),
            0.12,
            0.9,
        )
        .num(c"battens", count)
        .num(c"width", 0.5)
        .num(c"grain", 0.)
        .opacity(0.5);
    }
    if t.has(&["diamond"]) {
        return squares(CAT, "#dcebef", "#c4d9df", 6., 3.)
            .num(c"bevel", 30.)
            .angle(45.)
            .opacity(0.45);
    }
    if t.has(&["obscured", "front door"]) {
        return look(CAT, "#dce8e8", "stucco", (10., 10.), 0.3, 0.7)
            .num(c"cells", if t.has(&["door"]) { 6. } else { 14. })
            .opacity(0.62);
    }
    if t.has(&["frosted clear"]) {
        return pane("#edf2f3", 0.6, 0.55).category("Plastic & Ceramic");
    }
    if t.has(&["frosted"]) {
        return pane("#e6eef1", 0.52, 0.64);
    }
    if t.has(&["ghost"]) {
        return pane("#ffffff", 0.9, 0.12);
    }
    if t.has(&["acrylic"]) {
        return pane("#eef6f8", 0.08, 0.38).category("Plastic & Ceramic");
    }
    if t.has(&["plastic"]) {
        return flat("Plastic & Ceramic", "#dfe0de", 0.35);
    }
    pane(
        if t.has(&["glassware"]) {
            "#e8f4f6"
        } else {
            "#c9e4ee"
        },
        0.04,
        if t.has(&["item"]) { 0.34 } else { 0.26 },
    )
}

fn pool(t: &Label) -> Look {
    if t.has(&["mosaic"]) {
        return squares("Wall Tile/Mosaic & Hex", "#3f8fae", "#d7e4e6", 12., 12.)
            .text(c"color2", "#79bccb")
            .text(c"surface", "glazed")
            .num(c"mix", 0.5);
    }
    if t.has(&["tile"]) {
        let c = if t.has(&["v2"]) { "#4fa3b8" } else { "#2f7fa3" };
        return squares("Wall Tile", c, "#dbe6e7", 4., 24.).text(c"surface", "glazed");
    }
    let c = if t.has(&["v2"]) {
        "#5fbfd0"
    } else if t.has(&["rabs"]) {
        "#4fb0c8"
    } else {
        "#6cc4d4"
    };
    look("Ground/Water", c, "water", (96., 96.), 0.05, 0.4)
        .text(c"color2", shade(c, 0.76))
        .opacity(0.8)
        .class("water")
}

/// Color-coded tags mark rooms and parts for a later rendering step.
fn tags(t: &Label, index: usize) -> Look {
    const CAT: &str = "Basic";
    if t.has(&["uv mapper"]) {
        return look(CAT, "#f0f0ee", "checker", (24., 24.), 0.9, 0.)
            .text(
                c"color2",
                if t.has(&["073"]) {
                    "#c0392b"
                } else {
                    "#2f6fae"
                },
            )
            .num(c"cols", 4.)
            .num(c"rows", 4.)
            .num(c"jointWidth", 0.);
    }
    if t.has(&["neon"]) {
        let c = [
            ("teal", "#00f5d4"),
            ("red", "#ff1744"),
            ("green", "#39ff14"),
            ("pink", "#ff4fc3"),
            ("orange", "#ff7a00"),
            ("aqua", "#00e5ff"),
            ("blue", "#1f51ff"),
            ("lime", "#c6ff00"),
            ("magenta", "#ff00d4"),
            ("purple", "#a100ff"),
            ("violet", "#7f3cff"),
            ("yellow", "#fff200"),
        ]
        .iter()
        .find(|(key, _)| t.word(&[key]))
        .map_or("#39ff14", |(_, c)| *c);
        return flat(CAT, c, 0.6).glow(0.8);
    }
    let light = if t.has(&["mold", "trim", "casing"]) {
        0.95
    } else {
        0.76
    };
    flat(CAT, hue(index as f64 * 137.508, light), 0.9)
}

fn general(t: &Label) -> Look {
    const BOARD: &str = "Building Materials";
    let sheet = |c: &str, style: &str, size: f64, rough: f64| {
        look(BOARD, c, "fiber", (size, size), rough, 0.12).text(c"style", style)
    };
    if t.has(&["comp shingle", "eave", "spanish roof", "overview shingle"]) {
        return roof(t);
    }
    if t.has(&["chain link"]) {
        return look(
            "Site/Fencing",
            "#c9cdcb",
            "chain-link",
            (4.5, 4.5),
            0.45,
            0.,
        )
        .metal(0.3)
        .opacity(0.99);
    }
    if t.has(&["lattice"]) {
        // The mesh is the open lattice. Labels only differ in cell and turn.
        let (size, angle) = if t.has(&["turned"]) {
            (6., 90.)
        } else if t.has(&["support"]) {
            (12., 45.)
        } else if t.has(&["generator"]) {
            (6., 0.)
        } else if t.has(&["lattice 1"]) {
            (5., 0.)
        } else if t.has(&["lattice 2"]) {
            (5., 45.)
        } else {
            (8., 0.)
        };
        let c = if t.has(&["ivy"]) {
            "#4f7a3a"
        } else {
            "#e9e4d8"
        };
        return look("Site/Fencing", c, "chain-link", (size, size), 0.8, 0.)
            .opacity(0.99)
            .angle(angle);
    }
    if t.has(&["ivy"]) {
        return look(
            "Nature/Foliage & Hedges",
            "#3f6a32",
            "foliage",
            (24., 24.),
            0.8,
            0.8,
        )
        .num(c"cells", 26.);
    }
    if t.has(&["osb"]) {
        return look("Lumber & Sheathing", "#c8a46e", "osb", (48., 48.), 0.9, 0.3);
    }
    if t.has(&["building paper"]) {
        return sheet("#3a3632", "wrap", 36., 0.95);
    }
    if t.has(&["gaco"]) {
        return flat(BOARD, "#3f6fa3", 0.35);
    }
    if t.has(&["lathe"]) {
        return look(BOARD, "#d8cfbd", "lap-siding", (12., 12.), 0.95, 0.8)
            .num(c"boards", 8.)
            .num(c"grain", 0.6);
    }
    if t.has(&["pegboard"]) {
        // One inch hole spacing on the pattern's six pair tile.
        let out = perforated(
            if t.has(&["metal"]) {
                "#a9adb0"
            } else {
                "#b48a5c"
            },
            10.4,
            1.,
        );
        return if t.has(&["metal"]) {
            out.metal(0.6)
        } else {
            out.category(BOARD)
        };
    }
    if t.has(&["troba", "ditra"]) {
        let c = if t.has(&["ditra"]) {
            "#d9763a"
        } else {
            "#6f7f86"
        };
        return squares(BOARD, c, &shade(c, 0.62), 8., 12.)
            .num(c"bevel", 12.)
            .num(c"jointWidth", 14.);
    }
    if t.has(&["kerdi"]) {
        return sheet("#dc7436", "wrap", 24., 0.8);
    }
    if t.has(&["thinset"]) {
        return look(BOARD, "#a9a7a1", "broom", (24., 24.), 0.95, 0.8).num(c"broom", 2.);
    }
    if t.has(&["gypsum", "drywall"]) {
        return if t.has(&["textured"]) {
            look(
                "Building Materials",
                "#efede7",
                "stucco",
                (36., 36.),
                0.95,
                0.3,
            )
            .num(c"cells", 26.)
        } else {
            sheet("#ecebe6", "paper", 48., 0.95)
        };
    }
    if t.has(&["crack"]) {
        return marble("#c9c5bc", "#25221f", 1., 5.5, 60., 72.)
            .num(c"secondary", 0.)
            .category("Concrete & Paving/Architectural Concrete");
    }
    if t.has(&["diode", "lighting"]) {
        let (c, power) = if t.has(&["area"]) {
            ("#fff4e2", 5.)
        } else if t.has(&["low emission"]) {
            ("#f3f6ff", 0.6)
        } else if t.has(&["diode"]) {
            ("#eef4ff", 3.)
        } else {
            ("#ffffff", 2.)
        };
        return flat("Lighting", c, 0.4).glow(power);
    }
    if t.has(&["whiteboard"]) {
        let c = pick(
            &["#f8f9f8", "#f4f6f6", "#f7f4ea", "#e9eff2", "#eef3ea"],
            t.n,
        );
        return flat("Decor", c, 0.08 + 0.03 * t.n as f64);
    }
    if t.has(&["graffitti"]) {
        let mut out = look(
            "Decor/Art",
            "#ffffff",
            "furn-art",
            if t.has(&["door"]) {
                (36., 80.)
            } else {
                (120., 96.)
            },
            0.9,
            0.,
        )
        .text(c"style", "abstract");
        out.seed = Some(if t.has(&["door"]) { 71 } else { 73 });
        return out;
    }
    if t.has(&["victorian"]) {
        return look("Trim & Millwork", "#efeade", "damask", (8., 8.), 0.55, 0.9)
            .text(c"color2", "#d6cdb9");
    }
    if t.has(&["wainscot"]) {
        return look(
            "Trim & Millwork",
            "#f1eee6",
            "board-batten",
            (36., 36.),
            0.5,
            0.8,
        )
        .num(c"battens", 2.)
        .num(c"width", 0.25)
        .num(c"grain", 0.05);
    }
    if t.has(&["rope", "wicker"]) {
        let (c, threads, size) = if t.has(&["rope"]) {
            ("#b9a27a", 6., 4.)
        } else if t.has(&["basket"]) {
            ("#9a6d3f", 12., 9.)
        } else {
            ("#b78a54", 14., 6.)
        };
        let style = if t.has(&["rope"]) { "twill" } else { "basket" };
        return weave(
            "Fabric/Boucle & Basketweave",
            c,
            &shade(c, 0.72),
            threads,
            style,
            size,
        );
    }
    if t.has(&["rain wall"]) {
        return look(
            "Glass & Mirror",
            "#a9c6cf",
            "brushed",
            (48., 48.),
            0.06,
            0.4,
        )
        .num(c"streak", 0.3)
        .angle(90.)
        .opacity(0.6);
    }
    if t.has(&["leather"]) {
        return hide("#6f452d", 64., 0.5, 0.45);
    }
    if t.has(&["hay"]) {
        return look("Ground", "#c9a952", "mulch", (36., 36.), 1., 0.8)
            .list(c"palette", family("#c9a952"))
            .num(c"cells", 40.);
    }
    if t.has(&["carpet"]) {
        return look(
            "Flooring/Carpet",
            pick(&["#bcae98", "#8f949a", "#bcae98"], t.n / 2),
            "carpet",
            (36., 36.),
            1.,
            0.4,
        );
    }
    if t.has(&["pavement grid", "overview tile", "shower tile"]) {
        let (c, count, size) = if t.has(&["pavement"]) {
            ("#a19e96", 2., 48.)
        } else if t.has(&["shower"]) {
            ("#dfe6e6", 6., 24.)
        } else {
            ("#d8d1c2", 2., 24.)
        };
        return squares("Flooring/Tile", c, &shade(c, 0.78), count, size).text(c"surface", "stone");
    }
    if t.has(&["octagon"]) {
        return look(
            "Siding/Shakes & Shingles",
            "#c99c69",
            "slate",
            (24., 24.),
            0.75,
            0.7,
        )
        .list(c"palette", family("#c99c69"));
    }
    if t.has(&["medievel"]) {
        return if t.has(&["ceiling"]) {
            planks(
                "Wood/Wall & Ceiling Paneling",
                ("#5e4330", "#35241a"),
                9.,
                0.9,
                0.34,
            )
        } else {
            rubble("#8d8270", "#b9ad97", 6., 66., 12.)
        };
    }
    if t.has(&["rammed"]) {
        let c = pick(&["#b58660", "#a8744f", "#c29a72"], t.n);
        return look(
            "Siding/Stucco & Plaster",
            c,
            "grasscloth",
            (96., 48.),
            0.96,
            0.45,
        );
    }
    if t.has(&["peeled"]) {
        return cast("#b9b8a8", 72., 0.6, 1.6, 0.5).category("Siding/Stucco & Plaster");
    }
    if t.has(&[
        "plaster",
        "sand finish",
        "old world",
        "washed wall",
        "creme board",
    ]) {
        return stucco(t);
    }
    if t.has(&["taupe spec"]) {
        return look(
            "Paint/Interior",
            "#9d9184",
            "speckle",
            (24., 24.),
            0.85,
            0.02,
        )
        .num(c"density", 0.2);
    }
    if t.has(&["concrete"]) {
        return concrete(t);
    }
    if t.has(&["oak"]) {
        return flooring(t);
    }
    if t.has(&["wellington"]) {
        return counter(t);
    }
    // Control panel faces and printed appliance symbols.
    if t.has(&["cafe", "graphic", "controls", "precise"]) {
        let (c, power) = if t.has(&["light g"]) {
            ("#f2e6b8", 0.9)
        } else if t.has(&["water"]) {
            ("#5ec8f2", 0.9)
        } else if t.has(&["lock"]) {
            ("#e2574c", 0.7)
        } else if t.has(&["precise"]) {
            ("#8fd3c5", 0.7)
        } else if t.has(&["dispenser"]) {
            ("#24272a", 0.)
        } else {
            ("#17191b", 0.)
        };
        return flat("Appliances", c, 0.3).glow(power);
    }
    if t.has(&["fridge interior"]) {
        return flat("Appliances", "#f2f5f6", 0.3);
    }
    // Plain paint: named colors, sheen names and solid swatches.
    let c = if t.has(&["endless sea"]) {
        "#32586a".to_string()
    } else if t.has(&["coastal fog"]) {
        "#bdb8a6".to_string()
    } else if t.has(&["beige grey"]) {
        "#b9ae9d".to_string()
    } else {
        t.color("#f1efe9")
    };
    let (category, rough) = if t.has(&["semi gloss", "trim"]) {
        ("Trim & Millwork", 0.35)
    } else if t.has(&["satin"]) {
        ("Paint/Interior", 0.5)
    } else if t.has(&["eggshell"]) {
        ("Paint/Interior", 0.72)
    } else if t.has(&["cab"]) {
        ("Cabinets/Painted & Textured", 0.42)
    } else {
        ("Paint/Interior", 0.94)
    };
    flat(category, c, rough)
}

fn bark(t: &Label) -> Look {
    if t.has(&["birch"]) {
        return look("Nature/Bark", "#ddd8cc", "bark", (24., 36.), 0.9, 0.6)
            .text(c"color2", "#3a3530")
            .text(c"style", "birch");
    }
    if t.has(&["crabapple"]) {
        return look(
            "Nature/Foliage & Hedges",
            "#c9862f",
            "foliage",
            (18., 18.),
            0.9,
            0.7,
        )
        .list(c"palette", family("#c9862f"));
    }
    let (c, w, h) = [
        ("aged", "#5d4b3c", 36., 60.),
        ("dry pine", "#8a5b40", 24., 30.),
        ("big tree", "#6b5442", 40., 54.),
        ("neem", "#74695a", 20., 36.),
        ("oak", "#675a4b", 22., 44.),
        ("palm", "#93795a", 30., 14.),
        ("peeling", "#a08a72", 28., 40.),
        ("plane", "#a9a184", 32., 32.),
        ("fir", "#5a4a40", 18., 40.),
    ]
    .iter()
    .find(|d| t.has(&[d.0]))
    .map_or(("#54463a", 26., 48.), |d| (d.1, d.2, d.3));
    look("Nature/Bark", c, "bark", (w, h), 0.98, 1.).text(c"color2", shade(c, 0.5))
}

fn design(row: Row, t: &Label) -> Look {
    let filed = |part: &str| t.within(part);
    match row.kind {
        "Backdrop" => return flat("Basic", "#f4f4f2", 1.).class("matte"),
        "3D Cladding" | "Material Region" => return cladding(t),
        _ => {}
    }
    if filed("door color coding") || filed("material tags") {
        tags(t, row.index)
    } else if filed("art photos") {
        art(t, row.index)
    } else if filed("rugs-rd") {
        rug(t)
    } else if filed("upholstery") || filed("sofa builder") {
        textile(t)
    } else if filed("rabs wallpaper") {
        wallpaper(t)
    } else if filed("tile material") {
        tile(t)
    } else if filed("brick & stone") || filed("brick cladding") || filed("masonry wall") {
        if t.has(&["stucco"]) {
            stucco(t)
        } else if t.has(&["lattice"]) {
            general(t)
        } else {
            masonry(t)
        }
    } else if filed("countertops") {
        counter(t)
    } else if filed("grates") || filed("metals-") || filed("metal surfaces") || t.has(&["strapped"])
    {
        metal(t)
    } else if filed("grunge textures") {
        grunge(t)
    } else if filed("concrete-mtl") || t.has(&["expansion joint"]) {
        concrete(t)
    } else if filed("/hardscaping-mtl") || filed("pavements,") {
        paving(t)
    } else if t.folder.ends_with("/landscaping-mtl") {
        landscape(t)
    } else if filed("seasonal tree") {
        bark(t)
    } else if filed("flooring-mtl") {
        flooring(t)
    } else if filed("wood-mtl") {
        wood(t)
    } else if filed("roof and ceiling") || filed("spanish roof") {
        roof(t)
    } else if filed("glass") || filed("entry door") {
        glass(t)
    } else if filed("siding pack") {
        siding(t)
    } else if filed("/stucco") {
        stucco(t)
    } else if filed("water-mtl") || filed("pool materials") {
        pool(t)
    } else {
        general(t)
    }
}

// Catalog output.

/// The compiled catalog needs the original spelling of every number.
fn spelling(value: f64) -> String {
    assert!(value.is_finite());
    let mut text = format!("{value:.4}");
    text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    if text == "-0" {
        "0".into()
    } else {
        text
    }
}

fn number(value: f64) -> Owned {
    Owned::from_bytes(spelling(value).as_bytes()).expect("JSON number")
}

fn string(value: &str) -> CString {
    CString::new(value).expect("catalog text")
}

fn strings<'a>(values: impl IntoIterator<Item = &'a str>) -> Owned {
    let mut list = Owned::empty_array();
    let mut edit = list.edit();
    for value in values {
        edit.append_owned(Owned::text(&string(value)));
    }
    list
}

fn seed(id: &str) -> u32 {
    let hash = id.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    hash % 899_999_999 + 1000
}

/// The same product appears in several folders, sometimes without the Rabs
/// prefix or with other punctuation.
fn product(name: &str) -> String {
    let name = name.to_lowercase();
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let skip = usize::from(words.len() > 1 && words[0] == "rabs");
    words[skip..].join(" ")
}

fn entry(row: Row, id: &str, look: &Look, grain: u32) -> Owned {
    let mut item = Owned::empty_object();
    let mut e = item.edit();
    e.set_text(c"id", &string(id));
    e.set_text(c"name", &string(row.name));
    e.set_text(c"category", &string(look.category));
    e.set_text(c"color", &string(&look.color));
    e.replace(c"roughness", number(look.rough.clamp(0.02, 1.)));
    e.replace(c"metalness", number(look.metal));
    let place = row.folder.rsplit('/').next().unwrap_or(row.folder);
    e.replace(c"keywords", strings([row.kind, place]));
    if look.opacity < 1. {
        e.replace(c"opacity", number(look.opacity));
        e.set_flag(c"doubleSided", true);
    }
    if !look.class.is_empty() {
        e.set_text(c"materialClass", &string(look.class));
    }
    if look.glow > 0. {
        e.set_text(c"emissive", &string(&look.color));
        e.replace(c"emissiveIntensity", number(look.glow));
    }
    if look.texture.is_empty() {
        return item;
    }
    e.set_text(c"texture", &string(look.texture));
    e.set_text(c"tint", &string(&look.tint));
    let mut tile = Owned::empty_array();
    let mut pair = tile.edit();
    pair.append_owned(number(look.tile.0));
    pair.append_owned(number(look.tile.1));
    e.replace(c"tile", tile);
    if look.bump > 0. {
        e.replace(c"bump", number(look.bump));
    }
    if look.angle != 0. {
        e.replace(c"angle", number(look.angle));
    }
    let mut params = Owned::empty_object();
    let mut p = params.edit();
    p.set_text(c"color", &string(&look.color));
    // A later setting replaces an earlier default with the same key.
    for (key, value) in &look.params {
        match value {
            Value::Num(v) => p.replace(key, number(*v)),
            Value::Text(v) => p.set_text(key, &string(v)),
            Value::Flag(v) => p.set_flag(key, *v),
            Value::List(v) => p.replace(key, strings(v.iter().map(String::as_str))),
        }
    }
    p.replace(c"seed", number(f64::from(look.seed.unwrap_or(grain))));
    e.replace(c"textureParams", params);
    item
}

pub(super) fn extend(mut root: PlanEdit<'_>) {
    // These four are painted by textures.rs and have no generator record.
    let painted = ["chain-link", "furn-art", "furn-rug", "fx-flame"];
    let generators: HashSet<String> = root
        .view()
        .field(c"generators")
        .children()
        .map(|g| g.id().to_string_lossy().into_owned())
        .collect();
    let mut materials = root.field(c"materials");
    // A product keeps the grain of its first entry wherever it is filed.
    let mut grains: HashMap<String, u32> = HashMap::new();
    let mut added = 0;
    for row in rows() {
        if !matches!(
            row.kind,
            "Material" | "3D Cladding" | "Material Region" | "Backdrop"
        ) {
            continue;
        }
        let look = design(row, &Label::new(row));
        assert!(
            look.texture.is_empty()
                || painted.contains(&look.texture)
                || generators.contains(look.texture),
            "Unknown texture {:?} for {:?}",
            look.texture,
            row.name
        );
        let id = row.id();
        let key = string(&id);
        assert!(
            materials.view().field(&key).is_null(),
            "Repeated material {id}"
        );
        let grain = *grains.entry(product(row.name)).or_insert_with(|| seed(&id));
        materials.replace(&key, entry(row, &id, &look, grain));
        added += 1;
    }
    println!(
        "X18 finishes: {added} added for {} named products",
        grains.len()
    );
}
