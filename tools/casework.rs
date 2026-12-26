//! Original residential casework for the object catalog: kitchens, closets,
//! pantries and shelving. Everything here is authored in code at build time.
//!
//! There are two kinds of entry. A preset is a cabinet type with its own
//! fronts, sizes and finishes, drawn and edited by the ordinary cabinet
//! engine. A model is a generated mesh, for joinery that engine cannot
//! describe, such as closet rods, wine racks and freestanding shelves.
//!
//! Lengths are inches. A model is authored with X to the right, Y up and Z
//! toward the room, with its back at zero depth and its width centered.
use super::json::{Owned, PlanEdit};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::ffi::CString;
use std::fmt::Write;

type P3 = [f64; 3];

/// Pulls may project this far in front of the stated depth.
const PULL_REACH: f64 = 2.5;
const MAX_FACES: usize = 9000;
const MAX_MARKS: usize = 40;

const INK: &str = "#2b2a27";
const FAINT: &str = "#8d887e";

pub(super) fn extend(mut root: PlanEdit<'_>) {
    let mut kit = Kit::new(&root);
    kitchen_presets(&mut kit);
    suite_presets(&mut kit);
    storage_presets(&mut kit);
    kitchen_models(&mut kit);
    hood_models(&mut kit);
    island_models(&mut kit);
    seating_models(&mut kit);
    closet_models(&mut kit);
    wardrobe_models(&mut kit);
    closet_accessories(&mut kit);
    mudroom_models(&mut kit);
    pantry_models(&mut kit);
    wall_shelf_models(&mut kit);
    bookcase_models(&mut kit);
    utility_models(&mut kit);
    kit.publish(root.reborrow());
}

// ---------------------------------------------------------------------------
// Catalog entries

#[derive(Clone, Copy)]
enum Place {
    Floor,
    /// Stands away from walls, such as an island.
    Free,
    /// Hangs with its underside at this height.
    Wall(f64),
}

/// Default finishes for the paintable slots of a model.
type Theme = &'static [(&'static str, &'static str)];

const SLOTS: Theme = &[
    ("body", "cabinet-white"),
    ("door", "cabinet-white"),
    ("shelf", "cabinet-white"),
    ("interior", "wood-maple"),
    ("top", "counter-quartz-white"),
    ("hardware", "metal-brushed"),
    ("rod", "metal-chrome"),
    ("glass", "glass-clear"),
    ("mirror", "mirror"),
    ("frame", "metal-black"),
    ("wire", "metal-white"),
    ("basket", "wood-pine"),
    ("bin", "fabric-linen"),
    ("cushion", "fabric-gray"),
    ("leg", "wood-white-oak"),
    ("sink", "metal-stainless"),
    ("cooktop", "plastic-black"),
    ("caster", "rubber-black"),
];
const WHITE: Theme = &[];
macro_rules! timber {
    ($name:ident, $finish:literal) => {
        const $name: Theme = &[("body", $finish), ("door", $finish), ("shelf", $finish)];
    };
}
timber!(OAK, "wood-white-oak");
timber!(WALNUT, "wood-walnut");
timber!(MAPLE, "cabinet-maple");
timber!(CHERRY, "cabinet-cherry");
timber!(PINE, "wood-pine");
timber!(NAVY, "cabinet-navy");
timber!(SAGE, "cabinet-sage");
timber!(GRAY, "cabinet-gray");
timber!(CREAM, "cabinet-cream");
timber!(BLACK, "cabinet-black");
timber!(ESPRESSO, "cabinet-espresso");
timber!(GREEN, "cabinet-green");
timber!(BLUE, "cabinet-blue-gray");
const BUTCHER: Theme = &[
    ("body", "cabinet-sage"),
    ("door", "cabinet-sage"),
    ("shelf", "cabinet-sage"),
    ("top", "counter-butcher-block"),
];
const IRON_OAK: Theme = &[("shelf", "wood-oak"), ("body", "wood-oak"), ("frame", "metal-iron")];
const BRASS_GLASS: Theme = &[("frame", "metal-brass"), ("shelf", "glass-clear")];
const STEEL: Theme = &[("frame", "metal-galvanized"), ("shelf", "plywood")];
const CHROME_WIRE: Theme = &[("frame", "metal-chrome"), ("wire", "metal-chrome")];

struct Model<'a> {
    id: &'a str,
    name: &'a str,
    folder: &'a str,
    size: [f64; 3],
    theme: Theme,
    place: Place,
    /// Height at which this can carry other objects.
    surface: Option<f64>,
    words: &'a str,
}

struct Preset<'a> {
    id: &'a str,
    name: &'a str,
    folder: &'static str,
    family: &'static str,
    kind: &'static str,
    size: [f64; 3],
    elevation: f64,
    widths: &'a [f64],
    heights: &'a [f64],
    /// Rows from the top down, in the notation of `rows`.
    face: &'a str,
    /// Further default properties, already encoded as JSON members.
    props: &'a str,
    /// Finishes which differ from the cabinet family defaults.
    finish: Theme,
    words: &'a str,
}

struct Entry {
    id: String,
    item: String,
    /// The mesh fields are completed once its offset is known.
    mesh: Option<(Vec<u8>, String)>,
    kind: Option<String>,
}

struct Kit {
    ids: HashSet<String>,
    names: HashSet<String>,
    materials: HashSet<String>,
    entries: Vec<Entry>,
    originals: i32,
}

fn quoted(text: &str) -> String {
    assert!(text.is_ascii() && !text.bytes().any(|b| b < 32 || b == b'\\'));
    format!("\"{}\"", text.replace('"', "\\\""))
}

/// Short decimal text. Plan symbols need no more than hundredths.
fn num(x: f64) -> String {
    assert!(x.is_finite());
    let rounded = (x * 1000.).round() / 1000.;
    if rounded == 0. {
        "0".into()
    } else {
        format!("{rounded}")
    }
}

fn list(values: &[f64]) -> String {
    let text: Vec<_> = values.iter().map(|&x| num(x)).collect();
    format!("[{}]", text.join(","))
}

fn keywords(words: &str) -> String {
    let mut seen = HashSet::new();
    let text: Vec<_> = words
        .split(',')
        .map(str::trim)
        .filter(|w| !w.is_empty() && seen.insert(*w))
        .map(quoted)
        .collect();
    assert!(text.len() >= 2, "Too few search terms in {words}");
    format!("[{}]", text.join(","))
}

fn finish_of(theme: Theme, slot: &str) -> &'static str {
    theme
        .iter()
        .chain(SLOTS)
        .find(|(name, _)| *name == slot)
        .unwrap_or_else(|| panic!("No default finish for {slot}"))
        .1
}

impl Kit {
    fn new(root: &PlanEdit<'_>) -> Self {
        let view = root.view();
        let items = view.field(c"items");
        let text = |s: &std::ffi::CStr| s.to_str().unwrap().to_owned();
        Self {
            ids: items.children().filter_map(|i| i.key()).map(text).collect(),
            names: items.children().map(|i| text(i.text(c"name"))).collect(),
            materials: view
                .field(c"materials")
                .children()
                .filter_map(|m| m.key())
                .map(text)
                .collect(),
            entries: Vec::new(),
            originals: items.count(),
        }
    }

    fn check(&mut self, id: &str, name: &str) -> String {
        let id = format!("hc-case-{id}");
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "Invalid ID {id}"
        );
        // Kitchen placement treats any ID with this word as an appliance.
        assert!(!id.contains("fridge"), "Reserved word in {id}");
        assert!(self.ids.insert(id.clone()), "Repeated ID {id}");
        assert!(self.names.insert(name.into()), "Repeated name {name}");
        id
    }

    fn material(&self, name: &str) -> String {
        assert!(self.materials.contains(name), "Unknown material {name}");
        quoted(name)
    }

    fn model(&mut self, model: Model<'_>, build: impl FnOnce(&mut Solid)) {
        let id = self.check(model.id, model.name);
        let mut solid = Solid::new(model.size);
        build(&mut solid);
        let (bytes, mesh, symbol) = solid.finish(&id);
        // Furniture tops match the case. Kitchens and pantries have counters.
        let counters = model.folder.starts_with("Kitchen") || model.folder.starts_with("Pantry");
        let matched = !counters && model.theme.iter().all(|(slot, _)| *slot != "top");
        let source = |slot| if matched && slot == "top" { "body" } else { slot };
        let slots: Vec<_> = solid
            .slots
            .iter()
            .map(|&slot| {
                let finish = finish_of(model.theme, source(slot));
                format!("\"{slot}\":{}", self.material(finish))
            })
            .collect();
        let [w, h, d] = model.size;
        // An allowance from the face area, like the stock library prices.
        let cost = ((45. + w * h / 144. * 26. + w * d / 144. * 9.) / 5.).round() * 5.;
        let labor = ((25. + cost * 0.18) / 5.).round() * 5.;
        let mut item = format!(
            "{{\"id\":\"{id}\",\"name\":{},\"category\":\"Cabinets/{}\",\"width\":{},\"height\":{},\
             \"depth\":{},\"layer\":\"cabinets\"",
            quoted(model.name),
            model.folder,
            num(w),
            num(h),
            num(d)
        );
        match model.place {
            Place::Floor => {}
            Place::Free => item.push_str(",\"snapToWalls\":false"),
            Place::Wall(z) => {
                write!(item, ",\"mount\":\"wall\",\"elevation\":{}", num(z)).unwrap()
            }
        }
        if let Some(z) = model.surface {
            assert!(z > 0. && z <= h);
            write!(item, ",\"surface\":{}", num(z)).unwrap();
        }
        write!(
            item,
            ",\"slots\":{{{}}},\"keywords\":{},\"symbol\":[{symbol}],\
             \"price\":{{\"unitCost\":{},\"labor\":{}}}",
            slots.join(","),
            keywords(model.words),
            num(cost),
            num(labor)
        )
        .unwrap();
        self.entries.push(Entry {
            id,
            item,
            mesh: Some((bytes, mesh)),
            kind: None,
        });
    }

    fn preset(&mut self, p: Preset<'_>) {
        let id = self.check(p.id, p.name);
        let [w, h, d] = p.size;
        assert!(p.widths.contains(&w), "{id} lacks its own width");
        assert!(p.heights.is_empty() || p.heights.contains(&h));
        assert!(p.widths.windows(2).all(|x| x[0] < x[1]));
        let front = matches!(
            p.kind,
            "base" | "drawer" | "sink" | "wall" | "pantry" | "linen" | "island" | "oven"
        );
        assert!(front || p.face.is_empty(), "{id} cannot have custom rows");
        let mut props = String::new();
        if !p.face.is_empty() {
            let rows = rows(p.face);
            // Leave room for a flexible row above the default toe kick.
            let fixed: f64 = rows.iter().map(|r| r.height).sum();
            assert!(rows.iter().any(|r| r.height == 0.) && fixed < h - 6., "{id}");
            let text: Vec<_> = rows.iter().map(Row::json).collect();
            write!(props, ",\"face\":[{}]", text.join(",")).unwrap();
        }
        if !p.props.is_empty() {
            write!(props, ",{}", p.props).unwrap();
        }
        if !p.finish.is_empty() {
            let text: Vec<_> = p
                .finish
                .iter()
                .map(|(slot, name)| format!("\"{slot}\":{}", self.material(name)))
                .collect();
            write!(props, ",\"mat\":{{{}}}", text.join(",")).unwrap();
        }
        let slots: Vec<_> = [
            ("box", "cabinet-white"),
            ("door", "cabinet-white"),
            ("countertop", "counter-quartz-white"),
            ("backsplash", "tile-subway-white"),
            ("hardware", "metal-brushed"),
            ("sink", "metal-stainless"),
            ("faucet", "metal-chrome"),
            ("glass", "glass-clear"),
            ("appliance", "metal-stainless"),
            ("cooktop", "plastic-black"),
        ]
        .iter()
        .map(|&(slot, name)| {
            let chosen = p.finish.iter().find(|(key, _)| *key == slot);
            format!("\"{slot}\":{}", self.material(chosen.map_or(name, |f| f.1)))
        })
        .collect();
        let size = format!(
            "\"width\":{},\"height\":{},\"depth\":{}{}",
            num(w),
            num(h),
            num(d),
            if p.elevation > 0. {
                format!(",\"elevation\":{}", num(p.elevation))
            } else {
                String::new()
            }
        );
        let heading = format!(
            "{{\"id\":\"{id}\",\"name\":{},\"category\":\"Cabinets/Configurable/{}\"",
            quoted(p.name),
            p.folder
        );
        let words = keywords(p.words);
        let item = format!(
            "{heading},{size},\"layer\":\"cabinets\",\"mount\":\"floor\",\
             \"defaultProps\":{{\"_place\":true{props}}},\"slots\":{{{}}},\"keywords\":{words},\
             \"symbol\":[{}]",
            slots.join(","),
            preset_symbol(&p)
        );
        let mut kind = format!(
            "{heading},\"preset\":true,\"family\":\"{}\",\"type\":\"{}\",\"typeLabel\":{},{size},\"widths\":{}",
            p.family,
            p.kind,
            quoted(p.name),
            list(p.widths)
        );
        if !p.heights.is_empty() {
            write!(kind, ",\"heights\":{}", list(p.heights)).unwrap();
        }
        if !props.is_empty() {
            write!(kind, ",\"defaultProps\":{{{}}}", &props[1..]).unwrap();
        }
        write!(kind, ",\"keywords\":{words}}}").unwrap();
        self.entries.push(Entry {
            id,
            item,
            mesh: None,
            kind: Some(kind),
        });
    }

    fn publish(self, mut root: PlanEdit<'_>) {
        let stamps = |view: super::json::PlanRef<'_>, n: i32| -> Vec<u64> {
            (0..n).map(|i| view.at(i).stamp(0)).collect()
        };
        let types = |root: &PlanEdit<'_>| root.view().field(c"cabinets").field(c"types").count();
        let kinds = types(&root);
        let before = (
            stamps(root.view().field(c"items"), self.originals),
            stamps(root.view().field(c"cabinets").field(c"types"), kinds),
        );
        let (models, presets) = (
            self.entries.iter().filter(|e| e.mesh.is_some()).count(),
            self.entries.iter().filter(|e| e.kind.is_some()).count(),
        );
        assert!(models >= 200 && presets >= 90, "{models} models, {presets} presets");
        for entry in self.entries {
            let key = CString::new(entry.id).unwrap();
            let read = |text: &str| {
                Owned::from_bytes(text.as_bytes())
                    .unwrap_or_else(|| panic!("Invalid catalog entry {key:?}"))
            };
            let mut item = entry.item;
            if let Some((bytes, mesh)) = entry.mesh {
                let offset = super::append_mesh(&bytes);
                write!(item, ",\"mesh\":{{\"offset\":{offset},{mesh}}}").unwrap();
            }
            item.push('}');
            root.field(c"items").replace(&key, read(&item));
            if let Some(kind) = entry.kind {
                root.field(c"cabinets")
                    .field(c"types")
                    .replace(&key, read(&kind));
            }
        }
        assert!(root.view().field(c"items").count() == self.originals + (models + presets) as i32);
        assert!(types(&root) == kinds + presets as i32);
        let after = (
            stamps(root.view().field(c"items"), self.originals),
            stamps(root.view().field(c"cabinets").field(c"types"), kinds),
        );
        assert!(before == after, "Casework changed an existing catalog entry");
    }
}

// ---------------------------------------------------------------------------
// Fronts

/// One row of a front. The text form lists rows from the top down. Each has a
/// kind, an optional height, an optional number of equal cells and an optional
/// door style: "D6x2 R:glass" is two drawers side by side over a glass door.
/// A row without a height shares what is left.
struct Row {
    kind: u8,
    height: f64,
    cells: usize,
    style: String,
}

fn rows(text: &str) -> Vec<Row> {
    let rows: Vec<_> = text
        .split_whitespace()
        .map(|token| {
            let (shape, style) = token.split_once(':').unwrap_or((token, ""));
            let (size, cells) = shape[1..].split_once('x').unwrap_or((&shape[1..], "1"));
            let row = Row {
                kind: shape.as_bytes()[0],
                height: if size.is_empty() { 0. } else { size.parse().unwrap() },
                cells: cells.parse().unwrap(),
                style: style.into(),
            };
            assert!(b"DFRWOPA".contains(&row.kind) && (1..=6).contains(&row.cells));
            assert!(matches!(style, "" | "glass" | "slab" | "shaker" | "raised"));
            row
        })
        .collect();
    assert!((1..=12).contains(&rows.len()));
    rows
}

impl Row {
    fn json(&self) -> String {
        let kind = match self.kind {
            b'D' => "drawer",
            b'F' => "false-drawer",
            b'R' => "door",
            b'W' => "double-door",
            b'O' => "opening",
            b'P' => "blank",
            _ => "appliance",
        };
        let mut text = format!("{{\"type\":\"{kind}\"");
        if self.height > 0. {
            write!(text, ",\"h\":{}", num(self.height)).unwrap();
        }
        if self.cells > 1 {
            write!(text, ",\"n\":{}", self.cells).unwrap();
        }
        if !self.style.is_empty() {
            write!(text, ",\"style\":\"{}\"", self.style).unwrap();
        }
        text + "}"
    }
}

/// The cabinet engine draws placed presets. This is the browser icon.
fn preset_symbol(p: &Preset<'_>) -> String {
    let [w, h, d] = p.size;
    let mut s = Solid::new([w, h, d]);
    if p.kind == "corner" && !p.props.contains("blind") {
        s.polygon(&corner_outline(w, d, 24.), true);
        return s.symbol();
    }
    if p.kind == "wall-corner" {
        s.polygon(&diagonal_outline(w, d, 12.), true);
        return s.symbol();
    }
    s.rect(-w / 2., w / 2., 0., d);
    if matches!(p.kind, "shelf" | "partition") {
        return s.symbol();
    }
    s.line(-w / 2., d - 0.75, w / 2., d - 0.75);
    if p.kind == "sink" || p.props.contains("\"fixture\":\"sink\"") {
        let half = (w / 2. - 4.).min(15.);
        s.polygon(&round_rect(-half, half, d * 0.22, d * 0.82, 2.), false);
        s.disc(0., d * 0.5, 1.2, false);
    }
    if p.props.contains("cooktop") {
        for (x, z) in [(-7., 0.4), (7., 0.4), (-7., 0.75), (7., 0.75)] {
            s.disc(x, d * z, 3.6, false);
        }
    }
    let cells = if p.face.is_empty() {
        1
    } else {
        rows(p.face).iter().map(|r| r.cells).max().unwrap()
    };
    for i in 1..cells {
        let x = w * (i as f64 / cells as f64 - 0.5);
        s.line(x, d - 3., x, d);
    }
    s.symbol()
}

// ---------------------------------------------------------------------------
// Solids

enum Mark {
    Line(Vec<[f64; 2]>, bool, &'static str),
    Disc([f64; 2], f64, bool),
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Slab,
    Shaker,
    /// A flat panel with a small bead inside its frame.
    Beaded,
    /// Glass behind bars, with this many panes across and up.
    Panes(u8, u8),
    Louver,
    Plank,
    Reeded,
    Arch,
    Cross,
    Mirror,
}

#[derive(Clone, Copy, PartialEq)]
enum Pull {
    None,
    Bar,
    Knob,
    Cup,
}

#[derive(Clone, Copy, PartialEq)]
enum Hand {
    Left,
    Right,
    Center,
}

struct Solid {
    size: [f64; 3],
    points: Vec<P3>,
    faces: Vec<([usize; 3], usize)>,
    slots: Vec<&'static str>,
    marks: Vec<Mark>,
    origin: P3,
    turn: f64,
    style: Style,
    pull: Pull,
    /// Upper doors have their pulls near the bottom.
    upper: bool,
}

impl Solid {
    fn new(size: [f64; 3]) -> Self {
        assert!(size.iter().all(|x| *x > 0.2 && *x < 300.));
        Self {
            size,
            points: Vec::new(),
            faces: Vec::new(),
            slots: Vec::new(),
            marks: Vec::new(),
            origin: [0.; 3],
            turn: 0.,
            style: Style::Shaker,
            pull: Pull::Bar,
            upper: false,
        }
    }

    fn world(&self, [x, y, z]: P3) -> P3 {
        let (s, c) = self.turn.sin_cos();
        let [ox, oy, oz] = self.origin;
        [ox + x * c - z * s, oy + y, oz + x * s + z * c]
    }

    /// Build in a frame moved to a point and turned about its vertical axis.
    /// A turn of -90 degrees faces the right, and 90 degrees faces the left.
    fn within(&mut self, at: P3, degrees: f64, build: impl FnOnce(&mut Self)) {
        let saved = (self.origin, self.turn);
        self.origin = self.world(at);
        self.turn += degrees.to_radians();
        build(self);
        (self.origin, self.turn) = saved;
    }

    /// Add a closed solid. Its faces may all have either orientation, since
    /// the sign of the enclosed volume shows which way is out.
    fn solid(&mut self, slot: &'static str, points: &[P3], faces: &[[usize; 3]]) {
        let slot = self.slots.iter().position(|&s| s == slot).unwrap_or_else(|| {
            self.slots.push(slot);
            self.slots.len() - 1
        });
        let first = self.points.len();
        let placed: Vec<_> = points.iter().map(|&p| self.world(p)).collect();
        let anchor = placed[0];
        let volume: f64 = faces
            .iter()
            .map(|f| {
                let [a, b, c] = f.map(|i| minus(placed[i], anchor));
                dot(a, cross(b, c)) / 6.
            })
            .sum();
        assert!(volume.abs() > 1e-6, "Flat solid in slot {slot}");
        self.points.extend(placed);
        for &[a, b, c] in faces {
            let (b, c) = if volume < 0. { (c, b) } else { (b, c) };
            self.faces.push(([first + a, first + b, first + c], slot));
        }
    }

    /// Eight corners: a ring around the bottom, then the ring above it.
    fn hexa(&mut self, slot: &'static str, corners: [P3; 8]) {
        const FACES: [[usize; 3]; 12] = [
            [0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4],
            [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7],
        ];
        self.solid(slot, &corners, &FACES);
    }

    fn block(&mut self, slot: &'static str, x: [f64; 2], y: [f64; 2], z: [f64; 2]) {
        assert!(
            x[1] > x[0] && y[1] > y[0] && z[1] > z[0],
            "Empty block {slot} {x:?} {y:?} {z:?}"
        );
        self.taper(slot, x, z, y, x, z);
    }

    /// A block whose top differs from its bottom in plan.
    fn taper(
        &mut self,
        slot: &'static str,
        x: [f64; 2],
        z: [f64; 2],
        y: [f64; 2],
        x1: [f64; 2],
        z1: [f64; 2],
    ) {
        let ring = |x: [f64; 2], z: [f64; 2], y| {
            [[x[0], y, z[0]], [x[1], y, z[0]], [x[1], y, z[1]], [x[0], y, z[1]]]
        };
        let (a, b) = (ring(x, z, y[0]), ring(x1, z1, y[1]));
        self.hexa(slot, [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]]);
    }

    /// Extrude a simple polygon. `lift` places its two coordinates and depth.
    fn extrude(
        &mut self,
        slot: &'static str,
        ring: &[[f64; 2]],
        [from, to]: [f64; 2],
        lift: impl Fn([f64; 2], f64) -> P3,
    ) {
        let n = ring.len();
        // The caps and sides must agree, so every outline runs one way.
        let twice: f64 = (0..n)
            .map(|i| {
                let ([a, b], [c, d]) = (ring[i], ring[(i + 1) % n]);
                a * d - b * c
            })
            .sum();
        let mut ring = ring.to_vec();
        if twice < 0. {
            ring.reverse();
        }
        let ring = &ring[..];
        let points: Vec<_> = [from, to]
            .iter()
            .flat_map(|&t| ring.iter().map(move |&p| (p, t)))
            .map(|(p, t)| lift(p, t))
            .collect();
        let mut faces = Vec::new();
        for [a, b, c] in triangulate(ring) {
            faces.push([a, c, b]);
            faces.push([n + a, n + b, n + c]);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push([i, j, n + j]);
            faces.push([i, n + j, n + i]);
        }
        self.solid(slot, &points, &faces);
    }

    /// A horizontal board with a plan outline given as X and Z.
    fn plate(&mut self, slot: &'static str, ring: &[[f64; 2]], y: [f64; 2]) {
        self.extrude(slot, ring, y, |[x, z], y| [x, y, z]);
    }

    /// An upright board parallel to the wall, with an outline in X and Y.
    fn facing(&mut self, slot: &'static str, ring: &[[f64; 2]], z: [f64; 2]) {
        self.extrude(slot, ring, z, |[x, y], z| [x, y, z]);
    }

    /// A side board or a molding, with a profile in Z and Y.
    fn profile(&mut self, slot: &'static str, ring: &[[f64; 2]], x: [f64; 2]) {
        self.extrude(slot, ring, x, |[z, y], x| [x, y, z]);
    }

    fn cone(&mut self, slot: &'static str, a: P3, b: P3, r: [f64; 2], sides: usize) {
        let axis = unit(minus(b, a));
        let other = if axis[1].abs() > 0.9 { [1., 0., 0.] } else { [0., 1., 0.] };
        let u = unit(cross(axis, other));
        let v = cross(axis, u);
        let mut points = Vec::with_capacity(sides * 2);
        for (center, r) in [(a, r[0]), (b, r[1])] {
            for i in 0..sides {
                let (s, c) = (TAU * (i as f64 + 0.5) / sides as f64).sin_cos();
                points.push([0, 1, 2].map(|k| center[k] + r * (u[k] * c + v[k] * s)));
            }
        }
        let mut faces = Vec::new();
        for i in 0..sides {
            let j = (i + 1) % sides;
            faces.push([i, j, sides + j]);
            faces.push([i, sides + j, sides + i]);
            if i > 0 && j > 0 {
                faces.push([0, j, i]);
                faces.push([sides, sides + i, sides + j]);
            }
        }
        self.solid(slot, &points, &faces);
    }

    fn rod(&mut self, slot: &'static str, a: P3, b: P3, r: f64) {
        self.cone(slot, a, b, [r, r], if r < 0.2 { 5 } else { 10 });
    }

    fn path(&mut self, slot: &'static str, points: &[P3], r: f64) {
        for pair in points.windows(2) {
            self.rod(slot, pair[0], pair[1], r);
        }
    }

    // Plan symbol

    fn flat(&self, [x, z]: [f64; 2]) -> [f64; 2] {
        let [x, _, z] = self.world([x, 0., z]);
        [x, z]
    }

    fn polygon(&mut self, ring: &[[f64; 2]], outline: bool) {
        let ring = ring.iter().map(|&p| self.flat(p)).collect();
        self.marks
            .push(Mark::Line(ring, true, if outline { INK } else { FAINT }));
    }

    fn rect(&mut self, x0: f64, x1: f64, z0: f64, z1: f64) {
        self.polygon(&rectangle(x0, x1, z0, z1), true);
    }

    fn line(&mut self, x0: f64, z0: f64, x1: f64, z1: f64) {
        let ends = vec![self.flat([x0, z0]), self.flat([x1, z1])];
        self.marks.push(Mark::Line(ends, false, FAINT));
    }

    fn disc(&mut self, x: f64, z: f64, r: f64, outline: bool) {
        let center = self.flat([x, z]);
        self.marks.push(Mark::Disc(center, r, outline));
    }

    fn symbol(&self) -> String {
        assert!((1..=MAX_MARKS).contains(&self.marks.len()), "{} marks", self.marks.len());
        let back = self.size[2] / 2.;
        let point = |[x, z]: [f64; 2]| {
            format!("{{\"x\":{},\"y\":{}}}", hundredth(x), hundredth(z - back))
        };
        let marks: Vec<_> = self
            .marks
            .iter()
            .map(|mark| match mark {
                Mark::Line(points, closed, color) => {
                    let pts: Vec<_> = points.iter().map(|&p| point(p)).collect();
                    let fill = if *closed && *color == INK {
                        ",\"fill\":\"#ffffff\""
                    } else {
                        ""
                    };
                    let closed = if *closed { ",\"closed\":true" } else { "" };
                    format!(
                        "{{\"k\":\"poly\",\"pts\":[{}]{closed}{fill},\"stroke\":{{\"color\":\"{color}\",\
                         \"width\":{}}}}}",
                        pts.join(","),
                        if *color == INK { "1" } else { "0.5" }
                    )
                }
                Mark::Disc(center, r, outline) => format!(
                    "{{\"k\":\"arc\",\"c\":{},\"r\":{},\"a0\":0,\"a1\":6.283185{},\
                     \"stroke\":{{\"color\":\"{}\",\"width\":{}}}}}",
                    point(*center),
                    hundredth(*r),
                    if *outline { ",\"fill\":\"#ffffff\"" } else { "" },
                    if *outline { INK } else { FAINT },
                    if *outline { "1" } else { "0.5" }
                ),
            })
            .collect();
        marks.join(",")
    }

    /// Check a finished model, then encode it like the original mesh bank:
    /// positions as three i16, followed by faces as three indices and a slot.
    fn finish(&self, id: &str) -> (Vec<u8>, String, String) {
        let [w, h, d] = self.size;
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &self.points {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        // Resizing and the plan symbol depend on the stated dimensions.
        let near = |a: f64, b: f64| (a - b).abs() < 0.26;
        assert!(
            near(lo[0], -w / 2.)
                && near(hi[0], w / 2.)
                && near(lo[1], 0.)
                && near(hi[1], h)
                && near(lo[2], 0.)
                && hi[2] > d - 1.01
                && hi[2] < d + PULL_REACH,
            "{id} is {lo:?} to {hi:?}, not {w} x {h} x {d}"
        );
        for mark in &self.marks {
            let inside = |[x, z]: [f64; 2], r: f64| {
                x - r > -w / 2. - 0.3 && x + r < w / 2. + 0.3 && z - r > -0.3 && z + r < d + 0.3
            };
            assert!(
                match mark {
                    Mark::Line(points, ..) => points.iter().all(|&p| inside(p, 0.)),
                    Mark::Disc(center, r, _) => inside(*center, *r),
                },
                "Symbol of {id} leaves its footprint"
            );
        }
        assert!(self.points.len() <= 65535, "{id} has {} points", self.points.len());
        assert!((12..=MAX_FACES).contains(&self.faces.len()), "{id}: {} faces", self.faces.len());
        let reach = [w / 2. + 0.3, h + 0.3, d / 2. + PULL_REACH + 0.3]
            .into_iter()
            .fold(0., f64::max);
        let scale = reach / 32767.;
        let grid = |p: &P3| {
            [p[0], p[1], p[2] - d / 2.].map(|x| i16::try_from((x / scale).round() as i64).unwrap())
        };
        let points: Vec<_> = self.points.iter().map(grid).collect();
        let mut bytes = Vec::with_capacity(points.len() * 6 + self.faces.len() * 8);
        for x in points.iter().flatten() {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        for (face, slot) in &self.faces {
            let [a, b, c] = face.map(|i| points[i].map(f64::from));
            assert!(
                cross(minus(b, a), minus(c, a)) != [0.; 3],
                "{id} has an empty face in {}",
                self.slots[*slot]
            );
            for i in face.iter().chain([slot]) {
                bytes.extend_from_slice(&u16::try_from(*i).unwrap().to_le_bytes());
            }
        }
        // Every solid is closed and faces outward.
        let mut edges = HashMap::new();
        for (face, _) in &self.faces {
            for k in 0..3 {
                let (a, b) = (points[face[k]], points[face[(k + 1) % 3]]);
                *edges.entry((a, b)).or_insert(0) += 1;
                *edges.entry((b, a)).or_insert(0) -= 1;
            }
        }
        assert!(edges.values().all(|&n| n == 0), "{id} has an open solid");
        let slots: Vec<_> = self.slots.iter().map(|s| format!("\"{s}\"")).collect();
        let mesh = format!(
            "\"count\":{},\"triangles\":{},\"scale\":{scale},\"slots\":[{}]",
            points.len(),
            self.faces.len(),
            slots.join(",")
        );
        (bytes, mesh, self.symbol())
    }
}

fn hundredth(x: f64) -> String {
    num((x * 100.).round() / 100.)
}
fn minus(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: P3) -> P3 {
    let n = dot(a, a).sqrt();
    assert!(n > 1e-9);
    a.map(|x| x / n)
}

fn rectangle(x0: f64, x1: f64, y0: f64, y1: f64) -> [[f64; 2]; 4] {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Points on an arc, with both ends included.
fn arc(center: [f64; 2], r: [f64; 2], degrees: [f64; 2], steps: usize) -> Vec<[f64; 2]> {
    (0..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            let a = (degrees[0] + (degrees[1] - degrees[0]) * t).to_radians();
            [center[0] + r[0] * a.cos(), center[1] + r[1] * a.sin()]
        })
        .collect()
}

fn round_rect(x0: f64, x1: f64, y0: f64, y1: f64, r: f64) -> Vec<[f64; 2]> {
    [
        ([x1 - r, y0 + r], -90.),
        ([x1 - r, y1 - r], 0.),
        ([x0 + r, y1 - r], 90.),
        ([x0 + r, y0 + r], 180.),
    ]
    .into_iter()
    .flat_map(|(c, a)| arc(c, [r, r], [a, a + 90.], 3))
    .collect()
}

/// An L with both legs of depth `leg` along the back and the left.
fn corner_outline(w: f64, d: f64, leg: f64) -> [[f64; 2]; 6] {
    let (a, b) = (-w / 2., w / 2.);
    [[a, 0.], [b, 0.], [b, leg], [a + leg, leg], [a + leg, d], [a, d]]
}

fn diagonal_outline(w: f64, d: f64, leg: f64) -> [[f64; 2]; 5] {
    let (a, b) = (-w / 2., w / 2.);
    [[a, 0.], [b, 0.], [b, leg], [a + leg, d], [a, d]]
}

/// A quarter round, from the back left corner.
fn quarter(w: f64, d: f64, inset: f64) -> Vec<[f64; 2]> {
    let mut ring = vec![[-w / 2. + inset, inset]];
    ring.extend(arc([-w / 2. + inset, inset], [w - 2. * inset, d - 2. * inset], [0., 90.], 10));
    ring
}

/// Clip ears from a simple polygon in either orientation.
fn triangulate(ring: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let area = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let total: f64 = (1..ring.len() - 1)
        .map(|i| area(ring[0], ring[i], ring[i + 1]))
        .sum();
    let mut left: Vec<_> = (0..ring.len()).collect();
    if total < 0. {
        left.reverse();
    }
    let mut faces = Vec::new();
    while left.len() > 2 {
        let n = left.len();
        let ear = (0..n)
            .find(|&i| {
                let [p, q, r] = [(i + n - 1) % n, i, (i + 1) % n].map(|k| left[k]);
                let [a, b, c] = [p, q, r].map(|k| ring[k]);
                area(a, b, c) > 1e-9
                    && !left.iter().any(|&k| {
                        ![p, q, r].contains(&k)
                            && area(a, b, ring[k]) >= -1e-12
                            && area(b, c, ring[k]) >= -1e-12
                            && area(c, a, ring[k]) >= -1e-12
                    })
            })
            .expect("simple polygon");
        faces.push([left[(ear + n - 1) % n], left[ear], left[(ear + 1) % n]]);
        left.remove(ear);
    }
    faces
}

// ---------------------------------------------------------------------------
// Joinery

const BOARD: f64 = 0.75;

impl Solid {
    /// Four mitre-free members around an opening, in front of plane `z`.
    fn frame(&mut self, slot: &'static str, x: [f64; 2], y: [f64; 2], z: [f64; 2], f: f64) {
        self.block(slot, [x[0], x[0] + f], y, z);
        self.block(slot, [x[1] - f, x[1]], y, z);
        self.block(slot, [x[0] + f, x[1] - f], [y[0], y[0] + f], z);
        self.block(slot, [x[0] + f, x[1] - f], [y[1] - f, y[1]], z);
    }

    fn door(&mut self, x: [f64; 2], y: [f64; 2], z: f64, style: Style, hand: Hand) {
        let gap = 0.0625;
        let x = [x[0] + gap, x[1] - gap];
        let y = [y[0] + gap, y[1] - gap];
        let (w, h) = (x[1] - x[0], y[1] - y[0]);
        let f = (0.24 * w.min(h)).min(2.25);
        let (a, b) = ([x[0] + f, x[1] - f], [y[0] + f, y[1] - f]);
        let front = z + BOARD;
        if !matches!(style, Style::Slab | Style::Reeded | Style::Arch) {
            self.frame("door", x, y, [z, front], f);
        }
        match style {
            Style::Slab => self.block("door", x, y, [z, front]),
            Style::Shaker => self.block("door", a, b, [z + 0.15, z + 0.4]),
            Style::Beaded => {
                self.block("door", a, b, [z + 0.1, z + 0.35]);
                self.frame("door", a, b, [z + 0.35, z + 0.6], (f * 0.2).min(0.35));
            }
            Style::Mirror => self.block("mirror", a, b, [z + 0.15, z + 0.4]),
            Style::Panes(across, up) => {
                self.block("glass", a, b, [z + 0.3, z + 0.42]);
                for i in 1..across {
                    let c = a[0] + (a[1] - a[0]) * f64::from(i) / f64::from(across);
                    self.block("door", [c - 0.35, c + 0.35], b, [z + 0.15, z + 0.65]);
                }
                for i in 1..up {
                    let c = b[0] + (b[1] - b[0]) * f64::from(i) / f64::from(up);
                    self.block("door", a, [c - 0.35, c + 0.35], [z + 0.15, z + 0.6]);
                }
            }
            Style::Louver => {
                let n = ((b[1] - b[0]) / 2.).round().max(2.) as usize;
                let pitch = (b[1] - b[0]) / n as f64;
                for i in 0..n {
                    let y = b[0] + pitch * i as f64;
                    let ring = [
                        [z + 0.08, y + pitch * 0.72],
                        [z + 0.08, y + pitch * 0.95],
                        [z + 0.68, y + pitch * 0.32],
                        [z + 0.68, y + pitch * 0.08],
                    ];
                    self.profile("door", &ring, a);
                }
            }
            Style::Plank | Style::Cross => {
                let n = ((a[1] - a[0]) / 2.6).round().max(2.) as usize;
                let pitch = (a[1] - a[0]) / n as f64;
                self.block("door", a, b, [z + 0.05, z + 0.2]);
                for i in 0..n {
                    let c = a[0] + pitch * i as f64;
                    self.block("door", [c + 0.09, c + pitch - 0.09], b, [z + 0.2, z + 0.42]);
                }
                if style == Style::Cross {
                    let t = (f * 0.4).min((a[1] - a[0]) * 0.2);
                    for flip in [false, true] {
                        let (l, r) = if flip { (a[1], a[0]) } else { (a[0], a[1]) };
                        let s = if flip { -t } else { t };
                        let ring = [
                            [l, b[0]], [l + s, b[0]], [r, b[1] - t],
                            [r, b[1]], [r - s, b[1]], [l, b[0] + t],
                        ];
                        let raise = if flip { 0.02 } else { 0. };
                        self.facing("door", &ring, [z + 0.42, z + 0.68 + raise]);
                    }
                }
            }
            Style::Reeded => {
                self.block("door", x, y, [z, z + 0.45]);
                let n = (w / 1.1).round().max(3.) as usize;
                let pitch = w / n as f64;
                for i in 0..n {
                    let c = x[0] + pitch * (i as f64 + 0.5);
                    let r = pitch * 0.46;
                    let ring = [
                        [c - r, z + 0.45],
                        [c + r, z + 0.45],
                        [c + r * 0.6, front - 0.04],
                        [c, front],
                        [c - r * 0.6, front - 0.04],
                    ];
                    self.plate("door", &ring, y);
                }
            }
            Style::Arch => {
                let rise = ((a[1] - a[0]) * 0.18).min(3.).min((b[1] - b[0]) * 0.3);
                self.block("door", [x[0], a[0]], y, [z, front]);
                self.block("door", [a[1], x[1]], y, [z, front]);
                self.block("door", a, [y[0], b[0]], [z, front]);
                let middle = (a[0] + a[1]) / 2.;
                let mut ring = vec![[a[0], y[1]], [a[1], y[1]]];
                ring.extend(arc([middle, b[1] - rise], [(a[1] - a[0]) / 2., rise], [0., 180.], 10));
                self.facing("door", &ring, [z, front]);
                self.block("door", a, b, [z + 0.05, z + 0.25]);
                // A fielded panel follows the arch.
                let e = f * 0.45;
                let (l, r) = (a[0] + e, a[1] - e);
                let mut panel = vec![[l, b[0] + e], [r, b[0] + e]];
                panel.extend(arc(
                    [middle, b[1] - rise - e * 0.7],
                    [(r - l) / 2., rise],
                    [0., 180.],
                    10,
                ));
                self.facing("door", &panel, [z + 0.25, z + 0.55]);
            }
        }
        self.handle(x, y, front, hand);
    }

    fn handle(&mut self, x: [f64; 2], y: [f64; 2], z: f64, hand: Hand) {
        let (w, h) = (x[1] - x[0], y[1] - y[0]);
        let side = (w * 0.2).min(1.2);
        let cx = match hand {
            Hand::Left => x[0] + side,
            Hand::Right => x[1] - side,
            Hand::Center => (x[0] + x[1]) / 2.,
        };
        let drawer = hand == Hand::Center;
        let end = (h * 0.3).min(4.5);
        let cy = if drawer {
            (y[0] + y[1]) / 2.
        } else if h > 50. {
            // Tall doors are gripped at the same height from the floor.
            (y[0] + y[1]) / 2.
        } else if self.upper {
            y[0] + end
        } else {
            y[1] - end
        };
        match self.pull {
            Pull::None => {}
            Pull::Cup if drawer => {
                let half = (w * 0.2).min(1.7);
                let ring = [[z, cy - 0.5], [z + 1., cy - 0.5], [z + 0.8, cy + 0.2], [z, cy + 0.6]];
                self.profile("hardware", &ring, [cx - half, cx + half]);
            }
            Pull::Knob | Pull::Cup => {
                self.cone("hardware", [cx, cy, z - 0.05], [cx, cy, z + 0.6], [0.2, 0.25], 8);
                self.cone("hardware", [cx, cy, z + 0.6], [cx, cy, z + 1.05], [0.6, 0.45], 10);
            }
            Pull::Bar => {
                let half = if drawer { (w * 0.3).min(5.) } else { (h * 0.25).min(3.) };
                let at = |t: f64, out: f64| {
                    if drawer { [cx + t, cy, z + out] } else { [cx, cy + t, z + out] }
                };
                for t in [-half * 0.8, half * 0.8] {
                    self.cone("hardware", at(t, -0.05), at(t, 1.1), [0.17, 0.17], 6);
                }
                self.cone("hardware", at(-half, 1.1), at(half, 1.1), [0.24, 0.24], 8);
            }
        }
    }

    fn drawer(&mut self, x: [f64; 2], y: [f64; 2], z: f64) {
        let style = match self.style {
            Style::Reeded => Style::Reeded,
            Style::Shaker | Style::Beaded if y[1] - y[0] > 6.5 => self.style,
            _ => Style::Slab,
        };
        self.door(x, y, z, style, Hand::Center);
    }

    fn pair(&mut self, x: [f64; 2], y: [f64; 2], z: f64, style: Style) {
        let c = (x[0] + x[1]) / 2.;
        self.door([x[0], c], y, z, style, Hand::Right);
        self.door([c, x[1]], y, z, style, Hand::Left);
    }

    /// Fill a rectangle with fronts whose backs lie on plane `z`.
    fn fronts(&mut self, x: [f64; 2], y: [f64; 2], z: f64, text: &str) {
        let rows = rows(text);
        let fixed: f64 = rows.iter().map(|r| r.height).sum();
        let flexible = rows.iter().filter(|r| r.height == 0.).count();
        assert!(flexible > 0 && fixed < y[1] - y[0] - 2., "{text}");
        let share = (y[1] - y[0] - fixed) / flexible as f64;
        let mut top = y[1];
        for row in rows {
            let low = top - if row.height > 0. { row.height } else { share };
            let step = (x[1] - x[0]) / row.cells as f64;
            let style = match (row.style.as_str(), self.style) {
                ("glass", Style::Panes(..)) => self.style,
                ("glass", _) => Style::Panes(1, 1),
                ("slab", _) => Style::Slab,
                _ => self.style,
            };
            for i in 0..row.cells {
                let x0 = x[0] + step * i as f64;
                let cell = [x0, x0 + step];
                match row.kind {
                    b'D' | b'F' => self.drawer(cell, [low, top], z),
                    b'P' => {
                        let pull = std::mem::replace(&mut self.pull, Pull::None);
                        self.door(cell, [low, top], z, self.style, Hand::Center);
                        self.pull = pull;
                    }
                    b'O' => {}
                    b'W' => self.pair(cell, [low, top], z, style),
                    b'R' if step > 24.5 => self.pair(cell, [low, top], z, style),
                    b'R' => {
                        let hand = if row.cells > 1 && i % 2 == 1 { Hand::Left } else { Hand::Right };
                        self.door(cell, [low, top], z, style, hand);
                    }
                    _ => panic!("Appliances belong to presets"),
                }
            }
            top = low;
        }
    }

    /// Sides, top, bottom and back, with evenly spaced shelves.
    fn carcass(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2], shelves: usize) {
        let a = [x[0] + BOARD, x[1] - BOARD];
        self.block("body", [x[0], a[0]], y, z);
        self.block("body", [a[1], x[1]], y, z);
        self.block("body", a, [y[0], y[0] + BOARD], z);
        self.block("body", a, [y[1] - BOARD, y[1]], z);
        self.block("body", a, [y[0] + BOARD, y[1] - BOARD], [z[0], z[0] + 0.25]);
        self.shelves(a, [y[0] + BOARD, y[1] - BOARD], [z[0] + 0.25, z[1] - 0.5], shelves);
    }

    fn shelves(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2], n: usize) {
        for i in 1..=n {
            let c = y[0] + (y[1] - y[0]) * i as f64 / (n + 1) as f64;
            self.block("shelf", x, [c - 0.375, c + 0.375], z);
        }
    }

    /// A floor cabinet with a recessed kick. Fronts end at depth `d`.
    fn cabinet(&mut self, x: [f64; 2], h: f64, d: f64, face: &str, shelves: usize) {
        self.block("body", x, [0., 4.], [0., d - 3.75]);
        self.carcass(x, [4., h], [0., d - BOARD], shelves);
        self.fronts(x, [4., h], d - BOARD, face);
    }

    fn counter(&mut self, x: [f64; 2], d: f64, y: f64) {
        self.block("top", x, [y, y + 1.2], [0., d]);
        // The eased lower edge casts a line below the slab.
        self.block("top", [x[0] + 0.12, x[1] - 0.12], [y + 1.2, y + 1.5], [0., d - 0.12]);
        self.rect(x[0], x[1], 0., d);
    }

    /// A stepped cornice three inches high. It ends at `x` and depth `d`.
    fn cornice(&mut self, x: [f64; 2], d: f64, y: f64) {
        for (inset, lo, hi) in [(1.5, 0., 1.), (0.75, 1., 2.), (0., 2., 3.)] {
            self.block(
                "body",
                [x[0] + inset, x[1] - inset],
                [y + lo, y + hi],
                [0., d - inset],
            );
        }
    }

    /// A lined drawer or crate, open at the top.
    fn tray(&mut self, slot: &'static str, x: [f64; 2], y: [f64; 2], z: [f64; 2]) {
        let t = 0.5;
        self.block(slot, x, [y[0], y[0] + 0.4], z);
        let y = [y[0] + 0.4, y[1]];
        self.block(slot, [x[0], x[0] + t], y, z);
        self.block(slot, [x[1] - t, x[1]], y, z);
        self.block(slot, [x[0] + t, x[1] - t], y, [z[0], z[0] + t]);
        self.block(slot, [x[0] + t, x[1] - t], y, [z[1] - t, z[1]]);
    }

    /// A slatted crate with a gap between its boards.
    fn crate_box(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2]) {
        let t = 0.4;
        self.block("basket", x, [y[0], y[0] + t], z);
        let rise = (y[1] - y[0] - t) / 3.;
        for i in 0..3 {
            let lo = y[0] + t + rise * i as f64 + 0.15;
            let y = [lo, lo + rise - 0.3];
            self.block("basket", x, y, [z[0], z[0] + t]);
            self.block("basket", x, y, [z[1] - t, z[1]]);
            self.block("basket", [x[0], x[0] + t], y, [z[0] + t, z[1] - t]);
            self.block("basket", [x[1] - t, x[1]], y, [z[0] + t, z[1] - t]);
        }
        for x in [[x[0] + t, x[0] + 2. * t], [x[1] - 2. * t, x[1] - t]] {
            self.block("basket", x, [y[0] + t, y[1]], [z[1] - 2. * t, z[1] - t]);
        }
    }

    fn fabric_bin(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2]) {
        let e = 0.5;
        self.taper("bin", [x[0] + e, x[1] - e], [z[0] + e, z[1] - e], y, x, z);
        let c = (x[0] + x[1]) / 2.;
        let top = y[1] - (y[1] - y[0]) * 0.25;
        self.block("hardware", [c - 1.4, c + 1.4], [top - 0.5, top + 0.5], [z[1] - 0.3, z[1] + 0.3]);
    }

    fn wire_basket(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2]) {
        let r = 0.1;
        for y in [y[0] + r, (y[0] + y[1]) / 2., y[1] - r] {
            let ring = [[x[0], y, z[0]], [x[1], y, z[0]], [x[1], y, z[1]], [x[0], y, z[1]], [x[0], y, z[0]]];
            self.path("wire", &ring, r);
        }
        let n = ((x[1] - x[0]) / 3.).round().max(2.) as usize;
        for i in 0..=n {
            let c = x[0] + (x[1] - x[0]) * i as f64 / n as f64;
            let hoop = [[c, y[1] - r, z[0]], [c, y[0] + r, z[0]], [c, y[0] + r, z[1]], [c, y[1] - r, z[1]]];
            self.path("wire", &hoop, r);
        }
    }

    /// A ventilated shelf: long rails with a deck of closely spaced wires.
    fn wire_shelf(&mut self, x: [f64; 2], y: f64, z: [f64; 2], lip: f64) {
        let r = 0.14;
        for (y, z) in [(y, z[0] + r), (y, (z[0] + z[1]) / 2.), (y, z[1] - r), (y - lip, z[1] - r)] {
            self.rod("wire", [x[0], y, z], [x[1], y, z], r);
        }
        let n = ((x[1] - x[0]) / 2.).round() as usize;
        for i in 0..=n {
            let c = x[0] + 0.1 + (x[1] - x[0] - 0.2) * i as f64 / n as f64;
            self.cone("wire", [c, y + r, z[0]], [c, y + r, z[1]], [0.08, 0.08], 4);
            if i % 2 == 0 {
                self.cone("wire", [c, y - lip, z[1] - r], [c, y, z[1] - r], [0.08, 0.08], 4);
            }
        }
    }

    /// A closet pole in its end sockets.
    fn pole(&mut self, x: [f64; 2], y: f64, z: f64) {
        for (a, b) in [(x[0], x[0] + 0.4), (x[1] - 0.4, x[1])] {
            self.cone("hardware", [a, y, z], [b, y, z], [1.1, 1.1], 10);
        }
        self.cone("rod", [x[0] + 0.1, y, z], [x[1] - 0.1, y, z], [0.62, 0.62], 12);
        self.line(x[0], z, x[1], z);
    }

    /// A turned leg with a square block at the top.
    fn turned_leg(&mut self, x: f64, z: f64, h: f64, w: f64) {
        let r = w / 2.;
        self.block("leg", [x - r, x + r], [h * 0.78, h], [z - r, z + r]);
        for (a, b, r0, r1) in [
            (0., 0.04, 0.45, 0.6),
            (0.04, 0.1, 0.8, 0.8),
            (0.1, 0.14, 0.55, 0.55),
            (0.14, 0.45, 0.6, 0.95),
            (0.45, 0.7, 0.95, 0.65),
            (0.7, 0.74, 0.9, 0.9),
            (0.74, 0.78, 0.65, 0.65),
        ] {
            self.cone("leg", [x, h * a, z], [x, h * b, z], [r * r0, r * r1], 12);
        }
    }

    fn square_leg(&mut self, x: f64, z: f64, h: f64, w: f64) {
        let (r, s) = (w / 2., w / 3.2);
        self.taper(
            "leg",
            [x - s, x + s],
            [z - s, z + s],
            [0., h],
            [x - r, x + r],
            [z - r, z + r],
        );
    }

    fn caster(&mut self, x: f64, z: f64, h: f64) {
        let r = h * 0.4;
        self.cone("caster", [x - 0.5, r, z], [x + 0.5, r, z], [r, r], 12);
        self.block("hardware", [x - 0.75, x - 0.55], [r, h], [z - 0.5, z + 0.5]);
        self.block("hardware", [x + 0.55, x + 0.75], [r, h], [z - 0.5, z + 0.5]);
        self.block("hardware", [x - 0.9, x + 0.9], [h - 0.3, h], [z - 0.9, z + 0.9]);
    }

    /// Crossed boards for bottles, clipped to a square opening.
    fn bottle_cross(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2]) {
        let t = 0.55;
        let [a, b] = x;
        let [c, d] = y;
        self.facing("shelf", &[[a, c], [a + t, c], [b, d - t], [b, d], [b - t, d], [a, c + t]], z);
        let z = [z[0], z[1] - 0.05];
        self.facing("shelf", &[[b, c], [b - t, c], [a, d - t], [a, d], [a + t, d], [b, c + t]], z);
    }

    /// Diagonal bottle bins across a whole opening.
    fn wine_lattice(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2], cells: [usize; 2]) {
        let (w, h) = ((x[1] - x[0]) / cells[0] as f64, (y[1] - y[0]) / cells[1] as f64);
        for i in 0..cells[0] {
            for j in 0..cells[1] {
                let (a, b) = (x[0] + w * i as f64, y[0] + h * j as f64);
                self.bottle_cross([a, a + w], [b, b + h], z);
            }
        }
    }

    fn grid(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2], cells: [usize; 2], t: f64) {
        for i in 1..cells[0] {
            let c = x[0] + (x[1] - x[0]) * i as f64 / cells[0] as f64;
            self.block("shelf", [c - t / 2., c + t / 2.], y, z);
        }
        for i in 1..cells[1] {
            let c = y[0] + (y[1] - y[0]) * i as f64 / cells[1] as f64;
            self.block("shelf", x, [c - t / 2., c + t / 2.], [z[0], z[1] - 0.05]);
        }
    }

    /// A curved bracket below a shelf. Its back is on the wall.
    fn corbel(&mut self, slot: &'static str, x: f64, w: f64, top: f64, h: f64, d: f64) {
        let mut ring = vec![[0., top], [d, top], [d, top - h * 0.12]];
        ring.extend(arc([d, top - h * 0.95], [d * 0.8, h * 0.83], [90., 180.], 8).into_iter().skip(1));
        ring.push([0., top - h]);
        self.profile(slot, &ring, [x - w / 2., x + w / 2.]);
    }

    fn angle_bracket(&mut self, slot: &'static str, x: f64, top: f64, h: f64, d: f64) {
        self.block(slot, [x - 0.5, x + 0.5], [top - h, top], [0., 0.25]);
        self.block(slot, [x - 0.5, x + 0.5], [top - 0.25, top], [0.25, d]);
        self.rod(slot, [x, top - h * 0.85, 0.2], [x, top - 0.2, d * 0.85], 0.19);
    }
}

// ---------------------------------------------------------------------------
// Closet runs

#[derive(Clone, Copy)]
enum Bay {
    /// One pole for coats and dresses.
    Long,
    Double,
    Shelves(usize),
    /// Drawers with a pole above them.
    Drawers(usize),
    /// Drawers with open shelves above them.
    Chest(usize, usize),
    Shoes(usize),
    Cubbies(usize, usize),
    /// A tilting hamper front below shelves.
    Hamper,
    Baskets(usize),
    Doors(Style),
}

impl Solid {
    fn bay(&mut self, x: [f64; 2], y: [f64; 2], d: f64, bay: Bay) {
        let middle = d * 0.52;
        let hat = y[1] - 11.;
        let span = [0.25, d - 0.3];
        let backing = |m: &mut Self, y: [f64; 2]| m.block("body", x, y, [0., 0.25]);
        let drawers = |m: &mut Self, n: usize| {
            let top = y[0] + 9. * n as f64;
            backing(m, [y[0], top]);
            for i in 0..n {
                let low = y[0] + 9. * i as f64;
                m.drawer(x, [low, low + 9.], d - BOARD);
            }
            m.block("shelf", x, [top, top + BOARD], [0., d]);
            m.line(x[0], d - 1., x[1], d - 1.);
            top + BOARD
        };
        // Open hanging space shows the wall, with only a fixing rail.
        let rail = |m: &mut Self, top: f64| m.block("body", x, [top - 3., top], [0., BOARD]);
        match bay {
            Bay::Long => {
                self.block("shelf", x, [hat, hat + BOARD], span);
                rail(self, hat);
                self.pole(x, hat - 2.5, middle);
            }
            Bay::Double => {
                self.block("shelf", x, [hat, hat + BOARD], span);
                rail(self, hat);
                self.pole(x, hat - 2.5, middle);
                let low = y[0] + (hat - y[0]) * 0.52;
                self.block("shelf", x, [low, low + BOARD], span);
                rail(self, low);
                self.pole(x, low - 2.5, middle);
            }
            Bay::Shelves(n) => {
                backing(self, y);
                self.shelves(x, y, span, n);
            }
            Bay::Drawers(n) => {
                drawers(self, n);
                self.block("shelf", x, [hat, hat + BOARD], span);
                rail(self, hat);
                self.pole(x, hat - 2.5, middle);
            }
            Bay::Chest(n, shelves) => {
                let top = drawers(self, n);
                backing(self, [top, y[1]]);
                self.shelves(x, [top, y[1]], span, shelves);
            }
            Bay::Shoes(n) => {
                backing(self, y);
                let pitch = (y[1] - y[0] - 6.) / n as f64;
                for i in 0..n {
                    let low = y[0] + 1.5 + pitch * i as f64;
                    let rise = 3.;
                    let ring = [
                        [0.3, low + rise],
                        [0.3, low + rise + 0.6],
                        [d - 0.8, low + 0.6],
                        [d - 0.8, low],
                    ];
                    self.profile("shelf", &ring, x);
                    self.rod("rod", [x[0], low + 1.5, d - 1.1], [x[1], low + 1.5, d - 1.1], 0.18);
                }
                for z in [0.35, 0.65] {
                    self.line(x[0], d * z, x[1], d * z);
                }
            }
            Bay::Cubbies(across, up) => {
                backing(self, y);
                self.grid(x, y, span, [across, up], 0.6);
            }
            Bay::Hamper => {
                backing(self, y);
                let top = y[0] + 26.;
                let pull = std::mem::replace(&mut self.pull, Pull::Bar);
                self.door(x, [y[0], top], d - BOARD, self.style, Hand::Center);
                self.pull = pull;
                self.block("shelf", x, [top, top + BOARD], [0.25, d]);
                self.shelves(x, [top + BOARD, y[1]], span, 3);
            }
            Bay::Baskets(n) => {
                backing(self, y);
                for i in 0..n {
                    let low = y[0] + 1. + 10. * i as f64;
                    let inner = [x[0] + 0.6, x[1] - 0.6];
                    self.wire_basket(inner, [low, low + 7.], [1., d - 1.]);
                    for x in [[x[0], x[0] + 0.45], [x[1] - 0.45, x[1]]] {
                        self.block("hardware", x, [low + 6.4, low + 7.], [1., d - 1.]);
                    }
                }
                let top = y[0] + 1. + 10. * n as f64;
                self.block("shelf", x, [top, top + BOARD], span);
                self.shelves(x, [top + BOARD, y[1]], span, 3);
            }
            Bay::Doors(style) => {
                backing(self, y);
                self.shelves(x, y, [0.25, d - 1.2], 4);
                if x[1] - x[0] > 24.5 {
                    self.pair(x, y, d - BOARD, style);
                } else {
                    self.door(x, y, d - BOARD, style, Hand::Right);
                }
                self.line(x[0], d - 1., x[1], d - 1.);
            }
        }
    }

    /// Bays between shared partitions, starting at `x0`. Returns the far end.
    fn run(&mut self, x0: f64, y: [f64; 2], d: f64, bays: &[(f64, Bay)]) -> f64 {
        let width: f64 = bays.iter().map(|b| b.0).sum();
        let end = x0 + width;
        self.rect(x0, end, 0., d);
        let kick = if y[0] == 0. { 3. } else { 0. };
        if kick > 0. {
            self.block("body", [x0 + 0.75, end - 0.75], [0., kick], [d - 2.75, d - 2.]);
        }
        let low = y[0] + kick;
        let inside = [low + BOARD, y[1] - BOARD];
        self.block("body", [x0, end], [y[1] - BOARD, y[1]], [0., d]);
        self.block("body", [x0 + BOARD, end - BOARD], [low, low + BOARD], [0., d]);
        let mut x = x0;
        for (i, &(w, bay)) in bays.iter().enumerate() {
            let half = BOARD / 2.;
            let left = x + if i == 0 { BOARD } else { half };
            let right = x + w - if i + 1 == bays.len() { BOARD } else { half };
            let start = if i == 0 { x } else { x - half };
            // Partitions stand on the base board. The two ends reach the floor.
            let foot = if i == 0 { y[0] } else { inside[0] };
            self.block("body", [start, left], [foot, inside[1]], [0., d]);
            if i > 0 {
                self.line(x, 0., x, d);
            }
            self.bay([left, right], inside, d, bay);
            x += w;
        }
        self.block("body", [end - BOARD, end], [y[0], inside[1]], [0., d]);
        end
    }
}

// ---------------------------------------------------------------------------
// Configurable presets

const BASE_WIDTHS: &[f64] = &[12., 15., 18., 21., 24., 27., 30., 33., 36., 39., 42., 45., 48.];
const NARROW: &[f64] = &[6., 9., 12., 15., 18., 21., 24.];
const WIDE: &[f64] = &[24., 27., 30., 33., 36., 39., 42., 45., 48., 54., 60.];
const WALL_HEIGHTS: &[f64] = &[12., 15., 18., 24., 30., 36., 39., 42., 48.];
const TALL_HEIGHTS: &[f64] = &[84., 90., 96.];
const ISLANDS: &[f64] = &[36., 42., 48., 54., 60., 66., 72., 78., 84., 90., 96., 108., 120.];

fn kitchen_presets(kit: &mut Kit) {
    let words = |more: &str| format!("configurable,kitchen,cabinet,{more}");
    // Base cabinets: ID, name, type, size, fronts, properties, search terms.
    for (id, name, kind, size, face, props, more) in [
        ("base-pot-drawers", "Two-Drawer Pot Base", "drawer", [36., 34.5, 24.], "D D", "", "pots,pans,deep drawer"),
        ("base-pot-three", "Utensil and Pot Drawer Base", "drawer", [30., 34.5, 24.], "D5 D D", "", "utensil,pots,drawer bank"),
        ("base-pot-split", "Split-Top Pot Drawer Base", "drawer", [36., 34.5, 24.], "D6x2 D D", "", "utensil,pots,double drawer"),
        ("base-pot-four", "Four-Drawer Graduated Base", "drawer", [24., 34.5, 24.], "D5 D6.5 D8.5 D", "", "drawer bank,graduated"),
        ("base-pot-five", "Five-Drawer Base", "drawer", [18., 34.5, 24.], "D4.5 D5 D5.5 D6.5 D", "", "drawer bank,narrow"),
        ("base-six-drawer", "Six-Drawer Base (Two Banks)", "drawer", [48., 34.5, 24.], "D6x2 Dx2 Dx2", "", "drawer bank,wide"),
        ("base-full-doors", "Full-Height Door Base", "base", [30., 34.5, 24.], "R", "", "no drawer,door"),
        ("base-three-doors", "Three-Bay Base", "base", [48., 34.5, 24.], "D6x3 Rx3", "", "wide,door,drawer"),
        ("base-two-over-doors", "Two Drawer Rows over Doors", "base", [30., 34.5, 24.], "D5 D6 W", "", "door,drawer"),
        ("base-cubby-doors", "Open Cubby over Doors", "base", [30., 34.5, 24.], "O10 W", "", "open,cubby,cookbook"),
        ("base-drawer-shelf", "Drawer over Open Shelves", "base", [30., 34.5, 24.], "D6 O", "", "open,shelf,display"),
        ("base-doors-long-drawer", "Doors over Long Drawer", "base", [36., 34.5, 24.], "W D8", "", "door,bottom drawer"),
        ("base-display", "Glass-Front Display Base", "base", [30., 34.5, 24.], "W:glass", "", "glass,display"),
        ("base-open", "Open Bookcase Base", "base", [30., 34.5, 24.], "O", "", "open,cookbook,shelves"),
        ("base-waste", "Waste Pull-Out Base", "drawer", [18., 34.5, 24.], "D", "", "trash,recycling,bin,pull-out"),
        ("base-waste-drawer", "Waste Pull-Out Base with Drawer", "drawer", [18., 34.5, 24.], "D6 D", "", "trash,recycling,bin,pull-out"),
        ("base-spice", "Spice Pull-Out Base", "drawer", [9., 34.5, 24.], "D", "\"noAutoFillers\":true", "spice,narrow,pull-out,oil"),
        ("base-cooktop", "Cooktop Base with Pot Drawers", "drawer", [36., 34.5, 24.], "F5 D D", "", "cooktop,range,pots"),
        ("base-microwave", "Microwave Drawer Base", "base", [30., 34.5, 24.], "A16 D", "", "microwave,appliance"),
        ("base-oven", "Under-Counter Oven Base", "base", [30., 34.5, 24.], "A26 D", "", "oven,appliance,built-in"),
        ("base-beverage", "Under-Counter Beverage Bay", "base", [24., 34.5, 24.], "A", "", "wine,cooler,ice maker,appliance"),
        ("base-shallow", "Shallow Base, 12\" Deep", "base", [30., 34.5, 12.], "D6 W", "", "shallow,narrow aisle,coffee bar"),
        ("base-shallow-drawers", "Shallow Drawer Base, 15\" Deep", "drawer", [30., 34.5, 15.], "D6 D D", "", "shallow,coffee bar,drawer"),
        ("base-peninsula", "Two-Sided Peninsula Base", "base", [36., 34.5, 24.], "D6 W", "\"sides\":{\"back\":\"match-front\"}", "peninsula,pass-through,doors both sides"),
        ("base-paneled-end", "Finished-End Base", "base", [24., 34.5, 24.], "D6 R", "\"flatSides\":true,\"sides\":{\"left\":\"paneled\",\"right\":\"paneled\"}", "end panel,finished"),
        ("base-baking", "Baking Center Base, 30\" High", "drawer", [36., 30., 24.], "D5x2 D D", "", "baking,low counter,pastry"),
        ("base-desk-drawers", "Kitchen Desk Drawer Base", "drawer", [15., 28.5, 24.], "D5 D D", "", "desk,office,planning"),
        ("base-access", "Accessible Base, 32.5\" High", "base", [30., 32.5, 24.], "D6 W", "\"toeHeight\":9,\"toeDepth\":6", "ada,accessible,universal design"),
        ("base-access-drawers", "Accessible Drawer Base, 32.5\" High", "drawer", [30., 32.5, 24.], "D6 D D", "\"toeHeight\":9,\"toeDepth\":6", "ada,accessible,universal design"),
        ("sink-single", "Single-Bowl Sink Base", "sink", [30., 34.5, 24.], "F6 W", "\"sink\":\"single\"", "sink,plumbing"),
        ("sink-drawer", "Sink Base with Lower Drawer", "sink", [36., 34.5, 24.], "F6 W D8", "\"sink\":\"undermount\"", "sink,undermount,drawer"),
        ("sink-farmhouse", "Farmhouse Sink Base", "sink", [36., 34.5, 24.], "W", "\"sink\":\"farmhouse\"", "sink,apron,farmhouse"),
        ("sink-farmhouse-drawer", "Farmhouse Sink Base with Drawer", "sink", [36., 34.5, 24.], "D", "\"sink\":\"farmhouse\"", "sink,apron,farmhouse,drawer"),
        ("sink-prep", "Prep Sink Base", "sink", [24., 34.5, 24.], "F6 R", "\"sink\":\"single\"", "sink,prep,bar"),
        ("sink-workstation", "Workstation Sink Base with Side Drawers", "sink", [48., 34.5, 24.], "F6 Dx2 Dx2", "\"sink\":\"undermount\"", "sink,workstation,drawer"),
        ("sink-access", "Accessible Sink Base, Open Below", "sink", [36., 32.5, 24.], "F6 O", "\"sink\":\"undermount\",\"toeHeight\":9,\"toeDepth\":6", "ada,accessible,knee space,sink"),
    ] {
        let widths: &[f64] = if size[0] < 12. {
            NARROW
        } else if size[0] > 42. || face.contains("x2 Dx2") {
            WIDE
        } else {
            BASE_WIDTHS
        };
        kit.preset(Preset {
            id,
            name,
            folder: "Kitchen Base",
            family: "base",
            kind,
            size,
            elevation: 0.,
            widths,
            heights: &[],
            face,
            props,
            finish: WHITE,
            words: &words(more),
        });
    }
    for (id, name, size, widths, props) in [
        ("corner-blind", "Blind Corner Base", [42., 34.5, 24.], &[36., 39., 42., 45., 48.][..], "\"cornerType\":\"blind\""),
        ("corner-susan-33", "Compact Lazy Susan Corner Base", [33., 34.5, 33.], &[33., 36.], "\"cornerType\":\"lazy-susan\""),
    ] {
        kit.preset(Preset {
            id,
            name,
            folder: "Kitchen Base",
            family: "base",
            kind: "corner",
            size,
            elevation: 0.,
            widths,
            heights: &[],
            face: "",
            props,
            finish: WHITE,
            words: &words("corner,blind,lazy susan"),
        });
    }
    // The engine hangs this type at the default height above the counter.
    for (id, name, size, face, props, more) in [
        ("wall-stacked", "Stacked Wall Cabinet, Glass Transom", [30., 42., 12.], "W12:glass W", "\"crown\":true", "stacked,glass,transom,upper"),
        ("wall-stacked-single", "Single-Door Stacked Wall Cabinet", [18., 42., 12.], "R12:glass R", "\"crown\":true", "stacked,glass,transom,upper"),
        ("wall-cubby", "Wall Cabinet with Open Cubby", [30., 39., 12.], "W O10", "", "open,cubby,upper"),
        ("wall-microwave-shelf", "Wall Cabinet with Microwave Shelf", [30., 36., 15.], "W O17", "", "microwave,shelf,upper"),
        ("wall-spice-drawers", "Wall Cabinet with Spice Drawers", [30., 36., 12.], "W D5x4", "\"hardware\":\"knob\"", "spice,small drawers,apothecary,upper"),
        ("wall-three-door", "Three-Door Wall Cabinet", [48., 36., 12.], "Rx3", "", "wide,upper"),
        ("wall-three-glass", "Three-Door Glass Display Wall Cabinet", [54., 36., 12.], "Rx3:glass", "", "glass,display,wide,upper"),
        ("wall-lift", "Two-Tier Lift-Up Wall Cabinet", [36., 36., 13.], "P P", "\"doorStyle\":\"slab\",\"construction\":\"frameless\"", "lift-up,horizontal,flap,modern,upper"),
        ("wall-open-tall", "Tall Open Wall Shelves", [24., 42., 12.], "O", "\"doorStyle\":\"open\"", "open,shelves,display,upper"),
        ("wall-shallow", "Shallow Glass Wall Cabinet, 8\" Deep", [24., 36., 8.], "R:glass", "", "shallow,glass,barware,upper"),
        ("wall-utility", "Laundry Wall Cabinet with Hanging Space", [36., 36., 14.], "W O12", "", "laundry,utility,open,upper"),
    ] {
        kit.preset(Preset {
            id,
            name,
            folder: "Kitchen Wall",
            family: "wall",
            kind: "wall",
            size,
            elevation: 54.,
            widths: &[9., 12., 15., 18., 21., 24., 27., 30., 33., 36., 39., 42., 48., 54., 60.],
            heights: WALL_HEIGHTS,
            face,
            props,
            finish: WHITE,
            words: &words(more),
        });
    }
    // These line up with the tops of the other wall cabinets.
    for (id, name, size, microwave, more) in [
        ("wall-over-refrigerator", "Over-Refrigerator Cabinet, 24\" Deep", [36., 15., 24.], false, "refrigerator,deep,bridge"),
        ("wall-over-refrigerator-tall", "Tall Over-Refrigerator Cabinet, 24\" Deep", [36., 18., 24.], false, "refrigerator,deep,bridge"),
        ("wall-over-hood", "Over-Hood Cabinet", [30., 18., 12.], false, "hood,range,bridge"),
        ("wall-over-hood-short", "Short Over-Hood Cabinet", [36., 12., 12.], false, "hood,range,bridge"),
        ("wall-otr-36", "Over-Range Cabinet with Microwave, 36\" Wide", [36., 18., 12.], true, "microwave,range,otr"),
    ] {
        kit.preset(Preset {
            id,
            name,
            folder: "Kitchen Wall",
            family: "wall",
            kind: "wall-microwave",
            size,
            elevation: 84. - size[1],
            widths: &[24., 27., 30., 33., 36., 39., 42., 48.],
            heights: &[12., 15., 18., 21., 24.],
            face: "",
            props: if microwave { "\"microwave\":true" } else { "\"microwave\":false" },
            finish: WHITE,
            words: &words(more),
        });
    }
    kit.preset(Preset {
        id: "wall-corner-glass",
        name: "Glass Diagonal Corner Wall Cabinet",
        folder: "Kitchen Wall",
        family: "wall",
        kind: "wall-corner",
        size: [24., 30., 24.],
        elevation: 54.,
        widths: &[24., 27.],
        heights: WALL_HEIGHTS,
        face: "",
        props: "\"doorStyle\":\"glass\"",
        finish: WHITE,
        words: &words("corner,diagonal,glass,upper"),
    });
    for (id, name, kind, size, elevation, face, props, more) in [
        ("tall-pullout", "Pull-Out Pantry Tower", "pantry", [12., 84., 24.], 0., "D50 D", "\"noAutoFillers\":true", "pantry,pull-out,narrow"),
        ("tall-pantry-drawers", "Pantry with Lower Drawers", "pantry", [30., 84., 24.], 0., "W D8 D10 D", "", "pantry,drawer"),
        ("tall-pantry-glass", "Glass-Top Pantry", "pantry", [36., 84., 24.], 0., "W34:glass D6x2 W", "", "pantry,glass,display"),
        ("tall-pantry-three", "Three-Tier Pantry", "pantry", [36., 96., 24.], 0., "W14 W W30", "\"crown\":true", "pantry,stacked,full height"),
        ("tall-pantry-wide", "Four-Door Pantry Wall", "pantry", [60., 84., 24.], 0., "Rx4 Rx4", "", "pantry,wide"),
        ("tall-breakfast", "Breakfast Station Cabinet", "pantry", [36., 84., 24.], 0., "W28 O20 D6x2 W", "", "coffee,toaster,breakfast,niche"),
        ("tall-coffee", "Coffee Bar Tower", "pantry", [30., 84., 24.], 0., "W22 O20 D5 D D", "", "coffee,niche,drawer"),
        ("tall-open-shelf", "Open Shelf Tower over Doors", "pantry", [24., 84., 18.], 0., "O46 R", "", "open,shelves,display"),
        ("tall-broom", "Broom Closet", "pantry", [18., 84., 24.], 0., "R", "", "broom,utility,cleaning"),
        ("tall-broom-upper", "Utility Cabinet with Upper Doors", "pantry", [30., 84., 24.], 0., "W18 W", "", "broom,utility,cleaning,vacuum"),
        ("tall-oven-single", "Single Oven Tower", "oven", [33., 84., 24.], 0., "W A28.5 D8 D", "", "oven,appliance,built-in"),
        ("tall-oven-microwave", "Oven and Microwave Tower", "oven", [33., 84., 24.], 0., "W A18 A28.5 D", "", "oven,microwave,appliance"),
        ("tall-oven-warming", "Oven Tower with Warming Drawer", "oven", [33., 84., 24.], 0., "W A28.5 A10 D", "", "oven,warming drawer,appliance"),
        ("tall-coffee-machine", "Built-In Coffee and Steam Oven Tower", "oven", [27., 84., 24.], 0., "R A18 A18 D8 D", "", "coffee,steam,appliance"),
        ("tall-surround-48", "Refrigerator Surround, 48\" Opening", "fridge", [51., 84., 27.], 0., "", "\"panel\":1.5", "refrigerator,surround,panel"),
        ("tall-surround-columns", "Paired Column Refrigerator Surround", "fridge", [63., 84., 27.], 0., "", "\"panel\":1.5", "refrigerator,freezer,column,surround"),
        ("hutch-doors", "Counter Hutch with Doors", "pantry", [36., 48., 15.], 36., "W D6x3", "\"toeKick\":false,\"crown\":true", "hutch,counter to ceiling"),
        ("hutch-glass", "Counter Hutch with Glass Doors", "pantry", [36., 48., 15.], 36., "W:glass D6x3", "\"toeKick\":false,\"crown\":true", "hutch,glass,display"),
        ("hutch-open", "Open Counter Hutch", "pantry", [36., 48., 12.], 36., "O D6x3", "\"toeKick\":false,\"crown\":true", "hutch,open,plates"),
        ("hutch-garage", "Appliance Garage Counter Cabinet", "pantry", [30., 48., 18.], 36., "W W18", "\"toeKick\":false", "appliance garage,mixer,toaster,counter"),
    ] {
        kit.preset(Preset {
            id,
            name,
            folder: "Kitchen Tall",
            family: "tall",
            kind,
            size,
            elevation,
            widths: if size[0] > 42. {
                &[39., 42., 45., 48., 51., 54., 57., 60., 63., 66., 72.]
            } else {
                &[9., 12., 15., 18., 21., 24., 27., 30., 33., 36., 42., 48.]
            },
            heights: if elevation > 0. { &[36., 42., 48., 54., 60.] } else { TALL_HEIGHTS },
            face,
            props,
            finish: WHITE,
            words: &words(more),
        });
    }
    for (id, name, size, face, props, more) in [
        ("island-drawers", "Drawer Island", [72., 34.5, 36.], "D6x3 Dx3 Dx3", "\"seating\":0,\"fixture\":\"none\"", "drawer,work island"),
        ("island-two-sided", "Two-Sided Storage Island", [72., 34.5, 48.], "D6x3 Rx3", "\"seating\":0,\"fixture\":\"none\",\"sides\":{\"back\":\"match-front\",\"left\":\"paneled\",\"right\":\"paneled\"}", "storage,doors both sides"),
        ("island-prep-sink", "Prep Sink Island", [84., 34.5, 40.], "", "\"seating\":12,\"fixture\":\"sink\",\"sink\":\"single\"", "sink,seating"),
        ("island-cleanup", "Farmhouse Sink Island", [96., 34.5, 42.], "", "\"seating\":15,\"fixture\":\"sink\",\"sink\":\"undermount\",\"sides\":{\"left\":\"paneled\",\"right\":\"paneled\"}", "sink,seating,cleanup"),
        ("island-cooktop", "Cooktop Island", [84., 34.5, 42.], "", "\"seating\":12,\"fixture\":\"cooktop\"", "cooktop,range,seating"),
        ("island-narrow", "Narrow Work Island", [48., 34.5, 24.], "D6x2 Rx2", "\"seating\":0,\"fixture\":\"none\"", "small kitchen,narrow,galley"),
        ("island-entertaining", "Entertaining Island, 120\" Long", [120., 34.5, 48.], "D6x4 Rx4", "\"seating\":15,\"fixture\":\"none\",\"sides\":{\"back\":\"paneled\",\"left\":\"paneled\",\"right\":\"paneled\"}", "large,seating,entertaining"),
        ("island-bookcase", "Open Shelf Island", [60., 34.5, 36.], "Ox3", "\"seating\":12,\"fixture\":\"none\"", "open,cookbook,shelves"),
        ("island-mixed", "Drawer and Door Island", [60., 34.5, 36.], "D6x3 Rx3", "\"seating\":12,\"fixture\":\"none\",\"sides\":{\"back\":\"paneled\"}", "seating,storage"),
    ] {
        kit.preset(Preset {
            id,
            name,
            folder: "Kitchen Islands",
            family: "island",
            kind: "island",
            size,
            elevation: 0.,
            widths: ISLANDS,
            heights: &[],
            face,
            props,
            finish: WHITE,
            words: &words(&format!("island,{more}")),
        });
    }
}

/// Five coordinated kitchens. Each has the same ten cabinets.
fn suite_presets(kit: &mut Kit) {
    const HARBOR: Theme = &[
        ("box", "cabinet-navy"), ("door", "cabinet-navy"),
        ("hardware", "metal-brass"), ("countertop", "counter-marble"),
    ];
    const LINEA: Theme = &[
        ("box", "cabinet-walnut"), ("door", "cabinet-walnut"),
        ("hardware", "metal-black"), ("countertop", "counter-solid-white"),
    ];
    const HERITAGE: Theme = &[
        ("box", "cabinet-cherry"), ("door", "cabinet-cherry"),
        ("hardware", "metal-bronze"), ("countertop", "counter-granite-brown"),
    ];
    const FARMSTEAD: Theme = &[
        ("box", "cabinet-sage"), ("door", "cabinet-sage"),
        ("hardware", "metal-iron"), ("countertop", "counter-butcher-block"),
    ];
    const METRO: Theme = &[
        ("box", "cabinet-gray"), ("door", "cabinet-gray"),
        ("hardware", "metal-stainless"), ("countertop", "counter-concrete"),
    ];
    for (key, title, props, finish) in [
        ("harbor", "Harbor Inset Shaker", "\"doorStyle\":\"shaker\",\"overlay\":\"inset\",\"hardware\":\"knob\"", HARBOR),
        ("linea", "Linea Walnut Slab", "\"doorStyle\":\"slab\",\"construction\":\"frameless\",\"hardware\":\"none\"", LINEA),
        ("heritage", "Heritage Raised Panel", "\"doorStyle\":\"raised\",\"overlay\":\"traditional\",\"hardware\":\"knob\"", HERITAGE),
        ("farmstead", "Farmstead Shaker", "\"doorStyle\":\"shaker\",\"overlay\":\"traditional\",\"hardware\":\"cup\",\"baseMolding\":true", FARMSTEAD),
        ("metro", "Metro Frameless Gray", "\"doorStyle\":\"slab\",\"construction\":\"frameless\",\"hardware\":\"bar\"", METRO),
    ] {
        for (piece, label, family, kind, size, elevation, widths, face, more) in [
            ("base", "Base", "base", "base", [30., 34.5, 24.], 0., BASE_WIDTHS, "D6 W", ""),
            ("drawers", "Drawer Base", "base", "drawer", [24., 34.5, 24.], 0., BASE_WIDTHS, "D6 D D", ""),
            ("sink", "Sink Base", "base", "sink", [36., 34.5, 24.], 0., BASE_WIDTHS, "F6 W", "\"sink\":\"undermount\""),
            ("wall", "Wall Cabinet", "wall", "wall", [30., 36., 12.], 54., BASE_WIDTHS, "W", ""),
            ("glass", "Glass Wall Cabinet", "wall", "wall", [30., 36., 12.], 54., BASE_WIDTHS, "W:glass", ""),
            ("bridge", "Bridge Cabinet", "wall", "wall-microwave", [36., 15., 24.], 69., BASE_WIDTHS, "", "\"microwave\":false"),
            ("pantry", "Pantry", "tall", "pantry", [30., 84., 24.], 0., BASE_WIDTHS, "W50 W", ""),
            ("oven", "Oven Tower", "tall", "oven", [33., 84., 24.], 0., &[27., 30., 33., 36.], "W A28.5 D8 D", ""),
            ("hutch", "Hutch", "tall", "pantry", [36., 48., 15.], 36., BASE_WIDTHS, "W:glass D6x3", "\"toeKick\":false"),
            ("island", "Island", "island", "island", [72., 34.5, 36.], 0., ISLANDS, "D6x3 Rx3", "\"seating\":12,\"fixture\":\"none\",\"sides\":{\"back\":\"paneled\",\"left\":\"paneled\",\"right\":\"paneled\"}"),
        ] {
            let molded = matches!(key, "heritage" | "farmstead") && matches!(family, "wall" | "tall");
            let mut all = props.to_owned();
            if molded {
                all.push_str(",\"crown\":true");
            }
            if !more.is_empty() {
                write!(all, ",{more}").unwrap();
            }
            kit.preset(Preset {
                id: &format!("suite-{key}-{piece}"),
                name: &format!("{title} {label}"),
                folder: match key {
                    "harbor" => "Harbor Kitchen",
                    "linea" => "Linea Kitchen",
                    "heritage" => "Heritage Kitchen",
                    "farmstead" => "Farmstead Kitchen",
                    _ => "Metro Kitchen",
                },
                family,
                kind,
                size,
                elevation,
                widths,
                heights: &[],
                face,
                props: &all,
                finish,
                words: &format!("configurable,kitchen,collection,{key},cabinet,{}", label.to_lowercase()),
            });
        }
    }
}

/// Closet and pantry pieces which the cabinet engine can draw in full. The
/// linen type keeps its own size instead of following the kitchen defaults.
fn storage_presets(kit: &mut Kit) {
    const MIRRORED: Theme = &[("door", "mirror")];
    for (id, name, folder, size, elevation, face, props, finish, more) in [
        ("closet-shelf-tower", "Closet Shelf Tower", "Closet", [24., 84., 16.], 0., "O", "", WHITE, "shelves,sweaters,open"),
        ("closet-drawer-tower", "Closet Tower with Four Drawers", "Closet", [24., 84., 16.], 0., "O D8 D8 D10 D10", "", WHITE, "drawer,dresser,open"),
        ("closet-jewelry-tower", "Closet Tower with Jewelry Drawers", "Closet", [24., 84., 16.], 0., "O W24:glass D3.5 D3.5 D5 D8", "\"hardware\":\"knob\"", WHITE, "jewelry,watches,drawer"),
        ("closet-door-tower", "Closet Tower with Doors", "Closet", [30., 84., 16.], 0., "W O12 W", "", WHITE, "doors,cubby"),
        ("closet-handbag", "Glass Handbag Cabinet", "Closet", [30., 84., 16.], 0., "W:glass D8 D10", "", WHITE, "handbag,purse,glass,display"),
        ("closet-hamper", "Closet Tower with Hamper", "Closet", [24., 84., 20.], 0., "O D24", "", WHITE, "hamper,laundry,tilt-out"),
        ("closet-wardrobe", "Two-Door Wardrobe Cabinet", "Closet", [36., 84., 24.], 0., "W", "", WHITE, "wardrobe,armoire,hanging"),
        ("closet-wardrobe-drawers", "Wardrobe Cabinet with Drawers", "Closet", [36., 84., 24.], 0., "W D8x2 D10", "", WHITE, "wardrobe,armoire,drawer"),
        ("closet-wardrobe-mirror", "Mirrored Wardrobe Cabinet", "Closet", [36., 84., 24.], 0., "W", "\"doorStyle\":\"slab\"", MIRRORED, "wardrobe,mirror,dressing"),
        ("closet-wardrobe-wide", "Four-Door Wardrobe with Top Boxes", "Closet", [72., 96., 24.], 0., "Rx4 Rx4", "", WHITE, "wardrobe,wide,fitted"),
        ("closet-dresser", "Closet Dresser, Eight Drawers", "Closet", [48., 42., 18.], 0., "D7x2 Dx2 Dx2 Dx2", "", WHITE, "dresser,drawer"),
        ("closet-overhead", "Closet Overhead Cabinet", "Closet", [36., 16., 20.], 80., "Rx2", "\"toeKick\":false", WHITE, "overhead,seasonal,top box"),
        ("closet-linen", "Linen Cabinet with Center Drawers", "Closet", [24., 84., 18.], 0., "R D7 D7 R", "", WHITE, "linen,towels,hall"),
        ("closet-locker", "Mudroom Locker with Door", "Closet", [18., 84., 18.], 0., "O14 R O12", "", WHITE, "locker,mudroom,entry"),
        ("pantry-crates", "Pantry Tower with Deep Drawers", "Pantry", [30., 84., 24.], 0., "O D9 D9 D12 D12", "", WHITE, "pantry,drawer,bulk"),
        ("pantry-can", "Shallow Canned Goods Pantry", "Pantry", [36., 84., 9.], 0., "W W", "", WHITE, "pantry,cans,shallow"),
        ("pantry-counter", "Pantry Counter Cabinet", "Pantry", [36., 36., 18.], 0., "D6x2 W", "", WHITE, "pantry,counter,serving"),
        ("pantry-upper", "Pantry Upper Shelves", "Pantry", [36., 46., 12.], 50., "O", "\"toeKick\":false", WHITE, "pantry,open,shelves"),
        ("pantry-screen", "Glass-Door Larder", "Pantry", [42., 84., 20.], 0., "W50:glass D8x2 W", "\"crown\":true", CREAM_CASE, "larder,cupboard,glass"),
    ] {
        kit.preset(Preset {
            id,
            name,
            folder,
            family: "tall",
            kind: "linen",
            size,
            elevation,
            widths: &[12., 15., 18., 21., 24., 27., 30., 33., 36., 42., 48., 54., 60., 72.],
            heights: &[],
            face,
            props,
            finish,
            words: &format!("configurable,storage,cabinet,{more}"),
        });
    }
    for (id, name, size, props, more) in [
        ("closet-island", "Closet Island with Drawers", [54., 34.5, 32.], "\"seating\":0,\"fixture\":\"none\",\"sides\":{\"back\":\"match-front\",\"left\":\"paneled\",\"right\":\"paneled\"}", "dressing room,drawer"),
        ("closet-island-seat", "Closet Island with Vanity Seating", [72., 34.5, 40.], "\"seating\":15,\"fixture\":\"none\",\"sides\":{\"left\":\"paneled\",\"right\":\"paneled\"}", "dressing room,drawer,vanity"),
    ] {
        kit.preset(Preset {
            id,
            name,
            folder: "Closet",
            family: "island",
            kind: "island",
            size,
            elevation: 0.,
            widths: ISLANDS,
            heights: &[],
            face: "D5x3 D7x3 Dx3 Dx3",
            props,
            finish: WHITE,
            words: &format!("configurable,closet,island,{more}"),
        });
    }
    const SLATE: Theme = &[("box", "cabinet-blue-gray")];
    const PLANK: Theme = &[("box", "wood-white-oak")];
    const DARK: Theme = &[("box", "wood-walnut")];
    for (id, name, family, size, elevation, widths, finish, more) in [
        ("shelf-floating-oak", "Floating Oak Shelf, 2\" Thick", "shelf", [48., 2., 10.], 54., WIDE, PLANK, "floating,shelf,thick"),
        ("shelf-floating-walnut", "Floating Walnut Shelf, 3\" Thick", "shelf", [36., 3., 10.], 54., WIDE, DARK, "floating,shelf,thick,chunky"),
        ("shelf-closet-deep", "Deep Closet Shelf", "shelf", [72., 0.75, 16.], 84., ISLANDS, WHITE, "closet,shelf,hat shelf"),
        ("shelf-mantel", "Mantel Shelf, 5\" Thick", "shelf", [60., 5., 8.], 54., WIDE, PLANK, "mantel,beam,fireplace"),
        ("panel-closet", "Closet Side Panel", "partition", [0.75, 84., 16.], 0., &[0.75, 1., 1.5], WHITE, "closet,panel,vertical"),
        ("panel-waterfall", "Waterfall End Panel", "partition", [1.5, 36., 25.], 0., &[1.5, 2., 3.], SLATE, "waterfall,end panel,island"),
        ("panel-tall", "Full-Height Refrigerator End Panel", "partition", [1.5, 84., 27.], 0., &[0.75, 1.5, 3.], WHITE, "refrigerator,end panel,tall"),
    ] {
        kit.preset(Preset {
            id,
            name,
            folder: "Shelves and Panels",
            family,
            kind: family,
            size,
            elevation,
            widths,
            heights: &[],
            face: "",
            props: if family == "partition" { "\"toeKick\":false" } else { "" },
            finish,
            words: &format!("configurable,{more}"),
        });
    }
}

const CREAM_CASE: Theme = &[("box", "cabinet-cream"), ("door", "cabinet-cream")];

// ---------------------------------------------------------------------------
// Kitchen models

/// Half the width, as a symmetric range.
fn across(w: f64) -> [f64; 2] {
    [-w / 2., w / 2.]
}

fn kitchen_models(kit: &mut Kit) {
    // Door styles beyond those of the cabinet engine, each as a small set.
    for (key, title, theme, style, pull) in [
        ("cottage", "Cottage Beadboard", CREAM, Style::Plank, Pull::Cup),
        ("plantation", "Louvered", WHITE, Style::Louver, Pull::Knob),
        ("reeded", "Reeded Oak", OAK, Style::Reeded, Pull::None),
        ("beaded", "Beaded Inset", BLUE, Style::Beaded, Pull::Knob),
        ("cathedral", "Cathedral Arch", CHERRY, Style::Arch, Pull::Knob),
        ("lattice", "Mullion Glass", GREEN, Style::Panes(2, 3), Pull::Bar),
        ("barn", "Crossbuck Barn", PINE, Style::Cross, Pull::Bar),
    ] {
        let words = format!("{key},{},kitchen,cabinet", title.to_lowercase());
        for (piece, label, size, place, face, more) in [
            ("base", "Base Cabinet", [30., 36., 25.], Place::Floor, "D6 W", "base,door,drawer"),
            ("drawers", "Drawer Base", [24., 36., 25.], Place::Floor, "D6 D D", "base,drawer"),
            ("wall", "Wall Cabinet", [30., 36., 13.], Place::Wall(54.), "W", "wall,upper"),
            ("tall", "Pantry Cabinet", [30., 87., 24.], Place::Floor, "W50 W", "pantry,tall"),
        ] {
            let [w, h, d] = size;
            kit.model(
                Model {
                    id: &format!("{key}-{piece}"),
                    name: &format!("{title} {label}"),
                    folder: "Kitchen/Door Styles",
                    size,
                    theme,
                    place,
                    surface: (piece == "base" || piece == "drawers").then_some(h),
                    words: &format!("{words},{more}"),
                },
                |m| {
                    m.style = style;
                    m.pull = pull;
                    let x = across(w);
                    if piece == "wall" {
                        m.upper = true;
                        m.carcass(x, [0., h], [0., d - BOARD], 2);
                        m.fronts(x, [0., h], d - BOARD, face);
                        m.rect(x[0], x[1], 0., d);
                        m.line(x[0], d - 1., x[1], d - 1.);
                    } else if piece == "tall" {
                        let x = across(w - 3.);
                        m.cabinet(x, h - 3., d - 1.5, face, 5);
                        m.cornice(across(w), d, h - 3.);
                        m.rect(-w / 2., w / 2., 0., d);
                        m.line(x[0], d - 1.5, x[1], d - 1.5);
                    } else {
                        m.cabinet(x, 34.5, 24., face, usize::from(piece == "base"));
                        m.counter(x, d, 34.5);
                        m.line(x[0], 24., x[1], 24.);
                    }
                },
            );
        }
    }

    // Organizers, shown pulled out so the depth includes the open position.
    for (id, name, size, theme, words) in [
        ("open-spice", "Spice Pull-Out, Shown Open", [9., 36., 44.], WHITE, "spice,pull-out,narrow,organizer"),
        ("open-waste", "Double Waste Pull-Out, Shown Open", [18., 36., 44.], WHITE, "trash,recycling,bins,organizer"),
        ("open-trays", "Roll-Out Tray Base, Shown Open", [30., 36., 40.], MAPLE, "roll-out,tray,organizer"),
        ("open-plates", "Plate Drawer with Pegs, Shown Open", [30., 36., 44.], WALNUT, "plates,dishes,pegs,drawer"),
        ("open-cutlery", "Cutlery Drawer, Shown Open", [24., 36., 44.], WHITE, "cutlery,utensil,divider,drawer"),
        ("open-mixer", "Mixer Lift Base, Shown Open", [18., 48., 36.], GRAY, "mixer,lift,appliance,organizer"),
        ("open-knives", "Knife Block Pull-Out, Shown Open", [12., 36., 44.], OAK, "knife,utensil,crock,pull-out"),
    ] {
        kit.model(
            Model { id, name, folder: "Kitchen/Organizers", size, theme, place: Place::Floor, surface: Some(36.), words: &format!("kitchen,{words}") },
            |m| {
                let [w, h, d] = size;
                let x = across(w);
                let inner = [x[0] + 1.2, x[1] - 1.2];
                m.block("body", x, [0., 4.], [0., 20.25]);
                m.carcass(x, [4., 34.5], [0., 23.25], 0);
                m.counter(x, 25., 34.5);
                let start = d - 22.;
                m.rect(inner[0], inner[1], 25., d);
                match id {
                    "open-spice" => {
                        m.block("door", x, [4.1, 34.4], [d - BOARD, d]);
                        m.handle(x, [4., 34.], d, Hand::Center);
                        for y in [6., 14.5, 23.] {
                            m.tray("interior", inner, [y, y + 3.], [start, d - BOARD]);
                            for i in 0..5 {
                                let z = start + 3. + 3.7 * i as f64;
                                m.cone("glass", [0., y + 0.4, z], [0., y + 4.6, z], [1.1, 1.1], 8);
                                m.cone("hardware", [0., y + 4.6, z], [0., y + 5.4, z], [1.15, 1.15], 8);
                            }
                        }
                        m.block("interior", [inner[0], inner[0] + 0.5], [6., 32.], [start, start + 1.]);
                        m.block("interior", [inner[0], inner[0] + 0.5], [6., 32.], [d - 2., d - BOARD]);
                    }
                    "open-waste" => {
                        m.door(x, [4., 34.5], d - BOARD, Style::Shaker, Hand::Center);
                        for z in [start, start + 10.6] {
                            let b = [inner[0] + 1., inner[1] - 1.];
                            m.taper("bin", [b[0] + 1., b[1] - 1.], [z + 1., z + 9.], [7., 28.], b, [z, z + 10.]);
                            m.block("caster", [b[0] - 0.3, b[1] + 0.3], [28., 29.], [z - 0.2, z + 10.2]);
                        }
                        m.block("interior", inner, [5., 5.6], [start, d - BOARD]);
                        m.line(inner[0], start + 10.3, inner[1], start + 10.3);
                    }
                    "open-trays" => {
                        // The doors are omitted to show both trays.
                        for (y, reach) in [(6., d - 6.), (20., d)] {
                            m.tray("interior", inner, [y, y + 4.5], [reach - 21., reach]);
                            for x in [[x[0] + 0.75, inner[0]], [inner[1], x[1] - 0.75]] {
                                m.block("hardware", x, [y + 0.5, y + 1.3], [1., reach - 1.]);
                            }
                        }
                        m.line(inner[0], d - 6., inner[1], d - 6.);
                    }
                    "open-plates" => {
                        m.fronts(x, [21., 34.5], 23.25, "D");
                        m.fronts(x, [4., 11.], 23.25, "D");
                        m.door(x, [11., 21.], d - BOARD, Style::Shaker, Hand::Center);
                        m.tray("interior", inner, [12., 18.], [start, d - BOARD]);
                        for px in [-9., -3., 3., 9.] {
                            for pz in [4., 9.5, 15.] {
                                m.cone("interior", [px, 12.4, start + pz], [px, 18.5, start + pz], [0.45, 0.35], 8);
                            }
                        }
                        for px in [-6., 6.] {
                            for i in 0..4 {
                                let y = 12.5 + 1.1 * i as f64;
                                m.cone("top", [px, y, start + 9.5], [px, y + 0.8, start + 9.5], [3., 4.8], 14);
                            }
                            m.disc(px, start + 9.5, 4.8, false);
                        }
                    }
                    "open-cutlery" => {
                        m.fronts(x, [4., 28.], 23.25, "D D");
                        m.door(x, [28., 34.5], d - BOARD, Style::Slab, Hand::Center);
                        m.tray("interior", inner, [29., 33.], [start, d - BOARD]);
                        for px in [-6., -2., 2., 6.] {
                            m.block("interior", [px - 0.2, px + 0.2], [29.4, 32.5], [start + 5., d - 1.4]);
                            m.line(px, start + 5., px, d - 1.);
                        }
                        m.block("interior", [inner[0] + 0.5, inner[1] - 0.5], [29.4, 32.5], [start + 4.6, start + 5.]);
                    }
                    "open-mixer" => {
                        let y = 34.;
                        m.block("interior", inner, [y, y + 0.75], [25.2, d]);
                        for x in [x[0] + 1., x[1] - 1.] {
                            m.rod("hardware", [x, 12., 20.], [x, y, 28.], 0.45);
                            m.rod("hardware", [x, 12., 14.], [x, y, 34.], 0.45);
                        }
                        // A simple stand mixer sets the working height.
                        m.block("top", [-3., 3.], [y + 0.75, y + 2.], [26., d - 0.5]);
                        m.block("top", [-1.5, 1.5], [y + 2., y + 9.], [26., 28.5]);
                        m.block("top", [-2., 2.], [y + 9., h], [26., d - 0.5]);
                        m.cone("sink", [0., y + 2., 32.], [0., y + 6.5, 32.], [1.8, 3.2], 14);
                        m.disc(0., 32., 3.2, false);
                    }
                    _ => {
                        m.block("door", x, [4.1, 34.4], [d - BOARD, d]);
                        m.handle(x, [4., 34.], d, Hand::Center);
                        m.tray("interior", inner, [6., 11.], [start, d - BOARD]);
                        m.block("interior", inner, [24., 30.], [start, start + 11.]);
                        for i in 0..5 {
                            let z = start + 1.6 + 2. * i as f64;
                            m.block("caster", [-0.5, 0.5], [30., 33.5], [z, z + 0.9]);
                            m.line(-2., z, 2., z);
                        }
                        m.block("interior", inner, [11., 24.], [start, start + 0.6]);
                        for z in [start + 14., start + 18.6] {
                            m.cone("sink", [0., 11.4, z], [0., 18.5, z], [2.1, 2.1], 12);
                            m.disc(0., z, 2.1, false);
                        }
                    }
                }
            },
        );
    }

    // Open and special purpose wall units.
    for (id, name, size, theme, elevation, words) in [
        ("plate-rack", "Plate Rack Wall Cabinet", [30., 30., 13.], CREAM, 54., "plates,dishes,rack"),
        ("plate-rack-wide", "Plate Rack over Cup Hooks", [42., 24., 13.], SAGE, 54., "plates,mugs,hooks,rack"),
        ("wine-cross", "Crossed Wine Wall Cabinet", [30., 30., 13.], WALNUT, 54., "wine,bottles,cross"),
        ("wine-lattice", "Diamond Lattice Wine Cabinet", [36., 18., 13.], CHERRY, 66., "wine,bottles,lattice"),
        ("wine-cubes", "Wine Cubby Wall Cabinet, 24 Bottles", [30., 20., 13.], OAK, 64., "wine,bottles,cubby"),
        ("stemware", "Stemware Rack with Shelf", [30., 18., 13.], WALNUT, 60., "wine glasses,stemware,bar"),
        ("wall-curved", "Curved Open End Shelves, Wall", [12., 30., 12.], WHITE, 54., "curved,end,open,radius"),
        ("wall-angled", "Angled Open End Shelves, Wall", [12., 36., 12.], GRAY, 54., "angled,end,open"),
        ("tambour", "Tambour Appliance Garage", [24., 18., 16.], MAPLE, 36., "appliance garage,roll-up,tambour"),
        ("tambour-corner", "Corner Tambour Appliance Garage", [24., 18., 24.], WHITE, 36., "appliance garage,corner,roll-up"),
        ("spice-wall", "Open Spice Rack, Four Tiers", [18., 24., 5.], PINE, 54., "spice,jars,rack"),
        ("cookbook-wall", "Open Wall Shelves with Side Cubbies", [48., 30., 12.], GREEN, 54., "cookbook,open,cubby,display"),
        ("apothecary", "Apothecary Wall Drawers", [30., 18., 12.], NAVY, 60., "apothecary,spice,small drawers"),
        ("glass-lit", "Arched Glass Display Wall Cabinet", [36., 42., 13.], CREAM, 54., "arched,glass,display,china"),
    ] {
        kit.model(
            Model { id, name, folder: "Kitchen/Wall Units", size, theme, place: Place::Wall(elevation), surface: None, words: &format!("kitchen,wall,{words}") },
            |m| {
                let [w, h, d] = size;
                let x = across(w);
                let a = [x[0] + BOARD, x[1] - BOARD];
                let b = [BOARD, h - BOARD];
                m.upper = true;
                m.pull = Pull::Knob;
                if !matches!(id, "wall-curved" | "wall-angled" | "tambour-corner") {
                    m.carcass(x, [0., h], [0., d], 0);
                    m.rect(x[0], x[1], 0., d);
                }
                match id {
                    "plate-rack" | "plate-rack-wide" => {
                        let low = if id == "plate-rack" { h * 0.42 } else { 8. };
                        m.block("shelf", a, [low, low + BOARD], [0.25, d]);
                        for z in [d * 0.3, d * 0.8] {
                            m.block("shelf", a, [h - 2., h - BOARD], [z - 0.4, z + 0.4]);
                        }
                        let n = (w / 1.9) as usize;
                        for i in 1..n {
                            let c = a[0] + (a[1] - a[0]) * i as f64 / n as f64;
                            for z in [d * 0.3, d * 0.8] {
                                m.cone("shelf", [c, low + BOARD, z], [c, h - 2., z], [0.22, 0.22], 6);
                            }
                        }
                        for i in 1..8 {
                            let c = a[0] + (a[1] - a[0]) * i as f64 / 8.;
                            m.line(c, 2., c, d - 1.);
                        }
                        if id == "plate-rack-wide" {
                            for i in 0..7 {
                                let c = a[0] + (a[1] - a[0]) * (i as f64 + 0.5) / 7.;
                                let hook = arc([low - 1.4, 0.], [0.9, 0.9], [180., 360.], 5);
                                let hook: Vec<_> = hook.iter().map(|&[t, s]| [c, t, d - 2. + s]).collect();
                                m.path("hardware", &hook, 0.12);
                                m.cone("hardware", [c, low - 1., d - 2.], [c, low, d - 2.], [0.12, 0.12], 6);
                            }
                        } else {
                            m.shelves(a, [BOARD, low], [0.25, d - 0.5], 0);
                        }
                    }
                    "wine-cross" => {
                        m.bottle_cross(a, b, [0.25, d - 0.2]);
                        m.line(a[0], d * 0.7, a[1], d * 0.7);
                    }
                    "wine-lattice" => {
                        m.wine_lattice(a, b, [0.25, d - 0.2], [4, 2]);
                        for i in 1..4 {
                            let c = a[0] + (a[1] - a[0]) * i as f64 / 4.;
                            m.line(c, 0.5, c, d);
                        }
                    }
                    "wine-cubes" => {
                        m.grid(a, b, [0.25, d - 0.2], [6, 4], 0.5);
                        for i in 1..6 {
                            let c = a[0] + (a[1] - a[0]) * i as f64 / 6.;
                            m.line(c, 0.5, c, d);
                        }
                    }
                    "stemware" => {
                        let low = 7.;
                        m.block("shelf", a, [low, low + BOARD], [0.25, d - 0.2]);
                        let n = 8;
                        for i in 0..=n {
                            let c = a[0] + 0.8 + (a[1] - a[0] - 1.6) * i as f64 / n as f64;
                            m.block("shelf", [c - 0.25, c + 0.25], [low - 1., low], [0.5, d - 0.3]);
                            m.block("shelf", [c - 0.75, c + 0.75], [low - 1.4, low - 1.], [0.5, d - 0.3]);
                            m.line(c, 0.5, c, d - 0.3);
                        }
                    }
                    "wall-curved" | "wall-angled" => {
                        let ring = if id == "wall-curved" {
                            quarter(w, d, 0.)
                        } else {
                            vec![[x[0], 0.], [x[1], 0.], [x[1], 3.], [x[0] + 3., d], [x[0], d]]
                        };
                        for i in 0..4 {
                            let y = (h - BOARD) * i as f64 / 3.;
                            m.plate("shelf", &ring, [y, y + BOARD]);
                        }
                        // The boards meet the wall and the next cabinet.
                        for i in 0..3 {
                            let y = [(h - BOARD) * i as f64 / 3. + BOARD, (h - BOARD) * (i + 1) as f64 / 3.];
                            m.block("body", [x[0], x[0] + BOARD], y, [0., d - 0.5]);
                            m.block("body", [x[0] + BOARD, x[1] - 0.5], y, [0., 0.5]);
                        }
                        m.polygon(&ring, true);
                    }
                    "tambour" => {
                        let n = 14;
                        for i in 0..n {
                            let y = BOARD + (h - 2. * BOARD) * i as f64 / n as f64;
                            let t = (h - 2. * BOARD) / n as f64;
                            m.block("door", a, [y + 0.06, y + t - 0.06], [d - 1.4, d - 0.8]);
                        }
                        m.block("hardware", [-3., 3.], [1.4, 2.], [d - 0.8, d - 0.1]);
                        m.line(a[0], d - 1.1, a[1], d - 1.1);
                    }
                    "tambour-corner" => {
                        let ring = diagonal_outline(w, d, 12.);
                        m.plate("body", &ring, [0., BOARD]);
                        m.plate("body", &ring, [h - BOARD, h]);
                        m.block("body", [x[0], x[0] + 0.5], b, [0., d]);
                        m.block("body", [x[0] + 0.5, x[1]], b, [0., 0.5]);
                        m.block("body", [x[1] - BOARD, x[1]], b, [0.5, 12.]);
                        m.block("body", [x[0] + 0.5, x[0] + 12.], b, [d - BOARD, d]);
                        // Slats fill the diagonal, centered on its midpoint.
                        let run = 12f64.hypot(12.);
                        m.within([6., 0., 18.], -45., |m| {
                            let n = 12;
                            let t = (h - 2. * BOARD) / n as f64;
                            for i in 0..n {
                                let y = BOARD + t * i as f64;
                                m.block("door", across(run - 0.4), [y + 0.06, y + t - 0.06], [-0.9, -0.3]);
                            }
                            m.block("hardware", [-2.5, 2.5], [1.4, 2.], [-0.3, 0.3]);
                        });
                        m.polygon(&ring, true);
                    }
                    "spice-wall" => {
                        m.shelves(a, b, [0.25, d - 0.2], 3);
                        for i in 0..4 {
                            let y = (h - BOARD) * i as f64 / 4. + 2.4;
                            m.rod("hardware", [a[0], y, d - 0.6], [a[1], y, d - 0.6], 0.15);
                        }
                        m.line(a[0], d - 0.6, a[1], d - 0.6);
                    }
                    "cookbook-wall" => {
                        for c in [-w / 4., w / 4.] {
                            m.block("body", [c - 0.375, c + 0.375], b, [0.25, d]);
                            m.line(c, 0., c, d);
                        }
                        m.shelves([-w / 4. + 0.375, w / 4. - 0.375], b, [0.25, d - 0.4], 1);
                        for x in [[a[0], -w / 4. - 0.375], [w / 4. + 0.375, a[1]]] {
                            m.shelves(x, b, [0.25, d - 0.4], 3);
                        }
                    }
                    "apothecary" => {
                        for i in 0..5 {
                            for j in 0..3 {
                                let c = [x[0] + 6. * i as f64, x[0] + 6. * (i + 1) as f64];
                                m.drawer(c, [6. * j as f64, 6. * (j + 1) as f64], d);
                            }
                        }
                    }
                    _ => {
                        m.shelves(a, b, [0.25, d - 1.4], 2);
                        let c = 0.;
                        for (l, r) in [(a[0], c), (c, a[1])] {
                            // An arched head over tall panes.
                            let (l, r) = (l + 0.1, r - 0.1);
                            let f = 1.8;
                            let front = [d - 0.9, d - 0.15];
                            m.block("door", [l, l + f], b, front);
                            m.block("door", [r - f, r], b, front);
                            m.block("door", [l + f, r - f], [b[0], b[0] + f], front);
                            let mut ring = vec![[l + f, b[1]], [r - f, b[1]]];
                            ring.extend(arc([(l + r) / 2., b[1] - f - 5.], [(r - l) / 2. - f, 5.], [0., 180.], 12));
                            m.facing("door", &ring, front);
                            m.block("glass", [l + f, r - f], [b[0] + f, b[1] - f - 0.1], [d - 0.6, d - 0.5]);
                        }
                        m.handle([a[0], c], b, d - 0.15, Hand::Right);
                        m.handle([c, a[1]], b, d - 0.15, Hand::Left);
                        m.line(a[0], d - 1., a[1], d - 1.);
                    }
                }
            },
        );
    }

    // Base units with shapes or fittings which need their own model.
    for (id, name, size, theme, words) in [
        ("base-legs", "Furniture-Leg Base Cabinet", [36., 36., 25.], NAVY, "furniture,legs,freestanding"),
        ("base-curved-end", "Curved Open End Base", [12., 36., 25.], WHITE, "curved,end,open,radius"),
        ("base-wine", "Wine Storage Base", [24., 36., 25.], WALNUT, "wine,bottles,cross"),
        ("base-wine-column", "Narrow Wine Column Base", [9., 36., 25.], ESPRESSO, "wine,bottles,narrow,filler"),
        ("base-towel", "Towel Rail End Base", [12., 36., 25.], GRAY, "towel,rail,narrow"),
        ("base-tray", "Tray Divider Base, Open", [15., 36., 25.], MAPLE, "tray,cookie sheet,divider"),
        ("base-pet", "Pet Feeding Station Base", [30., 36., 25.], BLUE, "dog,cat,bowls,pet"),
        ("base-corner-drawers", "Corner Drawer Base", [36., 36., 36.], WHITE, "corner,drawer"),
        ("base-corner-sink", "Diagonal Corner Sink Base", [42., 36., 42.], WHITE, "corner,sink,diagonal"),
        ("base-carousel", "Corner Carousel Base, Open", [36., 36., 36.], MAPLE, "corner,lazy susan,carousel,open"),
        ("base-range-side", "Oil and Utensil Pull-Out Pair", [36., 36., 25.], GREEN, "range,spice,oil,pilaster"),
        ("base-hamper", "Laundry Sorter Base", [36., 36., 25.], WHITE, "laundry,hamper,sorter,basket"),
        ("base-crates", "Produce Crate Base", [30., 36., 25.], BUTCHER, "produce,crate,basket,vegetable"),
        ("base-dish-drawers", "Open Pot Rack Base", [36., 36., 25.], BLACK, "pots,open,slatted,freestanding"),
    ] {
        kit.model(
            Model { id, name, folder: "Kitchen/Base Units", size, theme, place: Place::Floor, surface: Some(36.), words: &format!("kitchen,base,{words}") },
            |m| {
                let [w, h, d] = size;
                let x = across(w);
                let a = [x[0] + BOARD, x[1] - BOARD];
                let front = 24. - BOARD;
                let b = [4. + BOARD, 34.5 - BOARD];
                let corner = id.starts_with("base-corner") || id == "base-carousel";
                let own = matches!(id, "base-legs" | "base-curved-end" | "base-dish-drawers") || corner;
                if !own {
                    m.block("body", x, [0., 4.], [0., 20.25]);
                    m.carcass(x, [4., 34.5], [0., 24.], 0);
                }
                if !corner && id != "base-curved-end" {
                    m.counter(x, d, h - 1.5);
                    m.line(x[0], 24., x[1], 24.);
                }
                match id {
                    "base-legs" => {
                        for x in [x[0] + 1.5, x[1] - 1.5] {
                            for z in [1.5, 22.5] {
                                m.square_leg(x, z, 34.5, 3.);
                            }
                        }
                        let x = [x[0] + 3., x[1] - 3.];
                        m.carcass(x, [8., 34.5], [0.5, front], 1);
                        m.style = Style::Shaker;
                        m.pull = Pull::Knob;
                        m.fronts(x, [8., 34.5], front, "D6x2 W");
                    }
                    "base-curved-end" => {
                        let ring = quarter(w, d, 0.6);
                        for y in [4., 13.5, 23.5, 33.75] {
                            m.plate("shelf", &ring, [y, y + BOARD]);
                        }
                        m.plate("body", &quarter(w, d, 3.), [0., 4.]);
                        for y in [[4.75, 13.5], [14.25, 23.5], [24.25, 33.75]] {
                            m.block("body", [x[0], x[0] + BOARD], y, [0., d - 1.5]);
                            m.block("body", [x[0] + BOARD, x[1] - 1.2], y, [0., BOARD]);
                        }
                        let top = quarter(w, d, 0.);
                        m.plate("top", &top, [34.5, 36.]);
                        m.polygon(&top, true);
                    }
                    "base-wine" => {
                        let c = 19.;
                        m.block("shelf", a, [c - 0.375, c + 0.375], [0.25, 24.]);
                        m.wine_lattice(a, [b[0], c - 0.375], [8., 23.6], [2, 1]);
                        m.wine_lattice(a, [c + 0.375, b[1]], [8., 23.6], [2, 1]);
                        m.line(0., 2., 0., 24.);
                    }
                    "base-wine-column" => {
                        for i in 1..6 {
                            let y = b[0] + (b[1] - b[0]) * i as f64 / 6.;
                            for z in [6., 20.] {
                                let mut ring = vec![[a[0], y - 1.2], [a[1], y - 1.2], [a[1], y + 0.8]];
                                ring.extend(arc([0., y + 0.8], [2.4, 1.6], [0., -180.], 8));
                                ring.push([a[0], y + 0.8]);
                                m.facing("shelf", &ring, [z, z + 0.75]);
                            }
                        }
                        m.line(0., 2., 0., 23.);
                    }
                    "base-towel" => {
                        for (y, z) in [(30., 6.), (27., 12.), (30., 18.)] {
                            m.rod("hardware", [a[0], y, z], [a[1], y, z], 0.4);
                            m.line(a[0], z, a[1], z);
                        }
                        m.block("shelf", a, [10., 10.75], [0.25, 23.]);
                    }
                    "base-tray" => {
                        for i in 1..6 {
                            let c = a[0] + (a[1] - a[0]) * i as f64 / 6.;
                            m.block("interior", [c - 0.15, c + 0.15], b, [0.25, 23.]);
                            m.line(c, 1., c, 23.);
                        }
                    }
                    "base-pet" => {
                        m.fronts(x, [14., 34.5], front, "D6 D");
                        m.block("shelf", a, [13.25, 14.], [0.25, front]);
                        m.block("top", a, [4.75, 6.], [8., 24.]);
                        for c in [-7., 7.] {
                            m.cone("sink", [c, 6., 17.], [c, 7.6, 17.], [4.2, 5.], 18);
                            m.cone("caster", [c, 7.6, 17.], [c, 7.7, 17.], [4.2, 4.2], 18);
                            m.disc(c, 18., 5., false);
                        }
                    }
                    "base-corner-drawers" | "base-corner-sink" => {
                        let leg = 24.;
                        let body = diagonal_outline(w, w, leg);
                        m.plate("body", &body, [4., 33.75]);
                        let kick = [[x[0], 0.], [x[1], 0.], [x[1], 20.], [x[0] + 20., w], [x[0], w]];
                        m.plate("body", &kick, [0., 4.]);
                        let run = (w - leg) * std::f64::consts::SQRT_2;
                        let mid = [(x[1] + x[0] + leg) / 2., 0., (leg + w) / 2.];
                        m.within(mid, -45., |m| {
                            let y = [4., 34.5];
                            m.pull = Pull::Bar;
                            let face = if id == "base-corner-sink" { "F6 W" } else { "D6 D D" };
                            m.fronts(across(run - 1.1), y, 0., face);
                        });
                        let top = diagonal_outline(w, w, leg + 0.6);
                        m.plate("top", &top, [34.5, 36.]);
                        m.polygon(&top, true);
                        if id == "base-corner-sink" {
                            m.within([x[0] + 17., 0., 17.], -45., |m| {
                                let rim = round_rect(-12., 12., -8.5, 8.5, 2.);
                                m.plate("sink", &rim, [36., 36.1]);
                                m.plate("caster", &round_rect(-11., 11., -7.5, 7.5, 2.), [36.02, 36.12]);
                                m.polygon(&rim, false);
                                m.disc(0., 0., 1.4, false);
                            });
                        }
                    }
                    "base-carousel" => {
                        let ring = corner_outline(w, d, 24.);
                        m.plate("body", &ring, [4., 4.75]);
                        m.plate("body", &corner_outline(w, d, 23.5), [33.75, 34.5]);
                        m.plate("body", &corner_outline(w - 0.02, d - 0.02, 20.5), [0., 4.]);
                        m.block("body", [x[0], x[0] + 0.5], b, [0., d]);
                        m.block("body", [x[0] + 0.5, x[1]], b, [0., 0.5]);
                        m.block("body", [x[1] - BOARD, x[1]], b, [0.5, 24.]);
                        m.block("body", [x[0] + 0.5, x[0] + 24.], b, [d - BOARD, d]);
                        let c = [x[0] + 15., 15.];
                        m.rod("hardware", [c[0], 4.75, c[1]], [c[0], 33.75, c[1]], 0.6);
                        // Each tray has a notch facing the room.
                        for y in [8., 21.] {
                            let mut tray = vec![[c[0] + 2., c[1] + 2.]];
                            tray.extend(arc(c, [13.8, 13.8], [90., 360.], 20));
                            m.plate("interior", &tray, [y, y + 0.7]);
                            let edge = arc(c, [13.8, 13.8], [90., 360.], 20);
                            let edge: Vec<_> = edge.iter().map(|&[x, z]| [x, y + 2.4, z]).collect();
                            m.path("hardware", &edge, 0.14);
                        }
                        let top = corner_outline(w, d, 25.);
                        m.plate("top", &top, [34.5, 36.]);
                        m.polygon(&top, true);
                        m.disc(c[0], c[1], 13.8, false);
                    }
                    "base-range-side" => {
                        // Two fluted pull-outs around a drawer bank.
                        m.style = Style::Reeded;
                        m.pull = Pull::None;
                        for x in [[x[0], x[0] + 6.], [x[1] - 6., x[1]]] {
                            m.fronts(x, [4., 34.5], front, "D");
                            m.block("body", [x[0] + 1., x[1] - 1.], [0., 4.], [20.25, 24.4]);
                        }
                        m.style = Style::Shaker;
                        m.pull = Pull::Bar;
                        m.fronts([x[0] + 6., x[1] - 6.], [4., 34.5], front, "D6 D D");
                        for c in [x[0] + 6., x[1] - 6.] {
                            m.line(c, 0., c, 24.);
                        }
                    }
                    "base-hamper" => {
                        for i in 0..3 {
                            let c = [a[0] + 11.5 * i as f64 + 0.3, a[0] + 11.5 * (i + 1) as f64 - 0.3];
                            m.fabric_bin(c, [5.5, 31.], [3., 22.5]);
                            m.rod("rod", [c[0], 31.3, 3.], [c[0], 31.3, 23.], 0.3);
                            m.rod("rod", [c[1], 31.3, 3.], [c[1], 31.3, 23.], 0.3);
                            if i > 0 {
                                m.line(c[0], 1., c[0], 23.);
                            }
                        }
                    }
                    "base-crates" => {
                        for i in 0..3 {
                            let y = 5. + 9.6 * i as f64;
                            m.crate_box([a[0] + 0.5, a[1] - 0.5], [y + 0.3, y + 7.], [3., 23.6]);
                            for x in [[a[0], a[0] + 0.45], [a[1] - 0.45, a[1]]] {
                                m.block("shelf", x, [y - 0.2, y + 0.3], [1., 23.]);
                            }
                        }
                        for i in 1..4 {
                            m.line(a[0], 5.5 * i as f64, a[1], 5.5 * i as f64);
                        }
                    }
                    _ => {
                        for x in [x[0] + 1.5, x[1] - 1.5] {
                            for z in [1.5, 22.5] {
                                m.square_leg(x, z, 34.5, 3.);
                            }
                        }
                        m.block("body", [x[0] + 3., x[1] - 3.], [29.5, 34.5], [1., 23.]);
                        m.pull = Pull::Cup;
                        m.fronts([x[0] + 3., x[1] - 3.], [29., 34.5], 23., "Dx2");
                        for y in [7., 18.] {
                            for z in [0.6, 22.2] {
                                m.block("body", [x[0] + 2., x[1] - 2.], [y - 1.2, y], [z, z + 1.2]);
                            }
                            for i in 0..11 {
                                let c = x[0] + 2.4 + (w - 6.2) * i as f64 / 10.;
                                m.block("shelf", [c, c + 1.4], [y, y + 0.6], [0.6, 23.4]);
                            }
                        }
                    }
                }
            },
        );
    }
}

/// Decorative covers for a separate ventilation insert.
fn hood_models(kit: &mut Kit) {
    for (key, title, theme, widths) in [
        ("tapered", "Tapered Plaster Hood", WHITE, [36., 48.]),
        ("box", "Shaker Box Hood", NAVY, [30., 36.]),
        ("mantel", "Mantel Hood with Corbels", CREAM, [42., 54.]),
        ("barrel", "Curved Sweep Hood", GRAY, [36., 48.]),
        ("beam", "Shiplap Hood with Oak Beam", BEAM, [36., 48.]),
        ("strap", "Strapped Metal Hood", STRAP, [36., 48.]),
        ("slab", "Reeded Box Hood", OAK, [30., 42.]),
    ] {
        for w in widths {
            let size = [w, 42., 22.];
            kit.model(
                Model {
                    id: &format!("hood-{key}-{w}"),
                    name: &format!("{title}, {w}\" Wide"),
                    folder: "Kitchen/Range Hoods",
                    size,
                    theme,
                    place: Place::Wall(66.),
                    surface: None,
                    words: &format!("kitchen,range hood,hood cover,vent,{key}"),
                },
                |m| {
                    let [w, h, d] = size;
                    let x = across(w);
                    m.rect(x[0], x[1], 0., d);
                    let chimney = across(w * 0.42);
                    match key {
                        "tapered" => {
                            m.block("body", x, [0., 5.], [0., d]);
                            m.block("body", [x[0] + 0.75, x[1] - 0.75], [5., 6.], [0., d - 0.75]);
                            m.taper("body", [x[0] + 1.5, x[1] - 1.5], [0., d - 1.5], [6., h], chimney, [0., 12.]);
                            m.rect(chimney[0], chimney[1], 0., 12.);
                        }
                        "box" => {
                            m.carcass(x, [0., h], [0., d - 0.75], 0);
                            m.pull = Pull::None;
                            let n = if w > 32. { "Px2" } else { "P" };
                            m.fronts(x, [0., h], d - 0.75, n);
                            m.line(x[0], d - 1., x[1], d - 1.);
                        }
                        "mantel" => {
                            let i = [x[0] + 3., x[1] - 3.];
                            m.block("body", i, [0., 11.], [0., d - 9.]);
                            m.block("shelf", x, [11., 13.], [0., d]);
                            m.block("body", [x[0] + 1.2, x[1] - 1.2], [9.8, 11.], [0., d - 1.2]);
                            for c in [i[0] + 1.8, i[1] - 1.8] {
                                m.within([c, 0., d - 9.], 0., |m| m.corbel("body", 0., 3., 9.8, 9.6, 7.));
                            }
                            m.taper("body", i, [0., d - 4.], [13., h], chimney, [0., 12.]);
                            m.rect(chimney[0], chimney[1], 0., 12.);
                        }
                        "barrel" => {
                            m.block("body", x, [0., 4.], [0., d]);
                            // A concave sweep in stacked sections.
                            let n = 12;
                            let at = |i: usize| {
                                let t = i as f64 / n as f64;
                                let s = (1. - t).powi(2);
                                let half = w * 0.21 + (w * 0.5 - 1. - w * 0.21) * s;
                                (4. + (h - 4.) * t, across(half * 2.), [0., 12. + (d - 13.) * s])
                            };
                            for i in 0..n {
                                let ((y0, x0, z0), (y1, x1, z1)) = (at(i), at(i + 1));
                                m.taper("body", x0, z0, [y0, y1], x1, z1);
                            }
                            m.rect(chimney[0], chimney[1], 0., 12.);
                        }
                        "beam" => {
                            m.block("leg", x, [0., 6.], [0., d]);
                            let n = 9;
                            for i in 0..n {
                                let y = 6. + (h - 6.) * i as f64 / n as f64;
                                let t = (h - 6.) / n as f64;
                                let i = [x[0] + 2., x[1] - 2.];
                                m.block("body", i, [y + 0.12, y + t], [0., d - 3.]);
                                m.block("body", [i[0] + 0.3, i[1] - 0.3], [y, y + 0.12], [0., d - 3.3]);
                            }
                            m.line(x[0] + 2., d - 3., x[1] - 2., d - 3.);
                        }
                        "strap" => {
                            m.block("frame", x, [0., 4.], [0., d]);
                            let low = [x[0] + 0.8, x[1] - 0.8];
                            m.taper("body", low, [0., d - 0.8], [4., h], chimney, [0., 12.]);
                            for t in [-0.32, 0.32] {
                                let width = 1.;
                                let (a, b) = (w * t, w * 0.42 * t);
                                m.taper(
                                    "frame",
                                    [a - width, a + width],
                                    [d - 0.9, d - 0.3],
                                    [4., h],
                                    [b - width, b + width],
                                    [11.9, 12.4],
                                );
                            }
                            for i in 0..5 {
                                let c = x[0] + w * (i as f64 + 0.5) / 5.;
                                m.cone("hardware", [c, 2., d - 0.1], [c, 2., d + 0.35], [0.6, 0.35], 8);
                            }
                            m.rect(chimney[0], chimney[1], 0., 12.);
                        }
                        _ => {
                            m.carcass(x, [0., h], [0., d - 0.75], 0);
                            m.pull = Pull::None;
                            m.door(x, [3., h], d - 0.75, Style::Reeded, Hand::Center);
                            m.block("frame", x, [0., 3.], [d - 0.75, d]);
                            m.line(x[0], d - 1., x[1], d - 1.);
                        }
                    }
                    // The liner and its two filters are visible from below.
                    m.block("sink", across(w * 0.7), [0.02, 0.3], [4., if key == "mantel" { d - 11. } else { d - 4. }]);
                },
            );
        }
    }
}

const BEAM: Theme = &[("leg", "wood-oak")];
const STRAP: Theme = &[("body", "metal-copper"), ("frame", "metal-iron"), ("hardware", "metal-iron")];

fn island_models(kit: &mut Kit) {
    for (id, name, size, theme, surface, words) in [
        ("island-waterfall-72", "Waterfall Island, 72\" Wide", [72., 36., 38.], WALNUT, 36., "waterfall,modern,seating"),
        ("island-waterfall-96", "Waterfall Island, 96\" Wide", [96., 36., 42.], GRAY, 36., "waterfall,modern,seating"),
        ("island-legs", "Island with Turned Legs", [72., 36., 42.], SAGE, 36., "furniture,turned legs,seating"),
        ("island-farm", "Farmhouse Island with Crossbuck Ends", [66., 36., 38.], BUTCHER, 36., "farmhouse,x end,rustic"),
        ("island-bar", "Two-Level Island with Raised Bar", [84., 42., 40.], NAVY, 36., "two level,raised bar,seating"),
        ("island-round", "Island with Round Table End", [96., 36., 48.], WHITE, 36., "round,table,seating,breakfast"),
        ("island-bookends", "Island with Bookcase Ends", [84., 36., 36.], GREEN, 36., "bookcase,cookbook,display"),
        ("island-wine", "Island with Wine End", [72., 36., 36.], ESPRESSO, 36., "wine,bottles,storage"),
        ("island-cart", "Butcher Block Rolling Cart", [36., 36., 20.], BUTCHER, 36., "cart,rolling,casters,portable"),
        ("island-cart-shelf", "Slatted Work Cart with Baskets", [42., 36., 22.], CARTS, 36., "cart,rolling,baskets,portable"),
        ("island-table", "Open Work Table Island", [60., 36., 30.], WORK, 36., "table,open,freestanding,prep"),
        ("island-steel", "Steel Frame Island with Drawers", [60., 36., 28.], INDUSTRIAL, 36., "industrial,steel,open shelf"),
        ("island-curved", "Curved Front Island", [84., 36., 42.], CREAM, 36., "curved,bow front,seating"),
        ("island-reeded", "Reeded Oval Island", [84., 36., 40.], OAK, 36., "reeded,fluted,oval,modern"),
    ] {
        kit.model(
            Model { id, name, folder: "Kitchen/Islands", size, theme, place: Place::Free, surface: Some(surface), words: &format!("kitchen,island,{words}") },
            |m| {
                let [w, h, d] = size;
                let x = across(w);
                let top = h - 1.5;
                // Fronts face the room and the seats are behind.
                let box_island = |m: &mut Solid, x: [f64; 2], seat: f64, face: &str| {
                    m.within([0., 0., seat], 0., |m| {
                        m.cabinet(x, 34.5, d - seat - 1., face, 1);
                    });
                    m.block("door", [x[0] + 0.05, x[1] - 0.05], [4., 34.5], [seat - 0.6, seat]);
                };
                match id {
                    "island-waterfall-72" | "island-waterfall-96" => {
                        m.style = Style::Slab;
                        m.counter(x, d, top);
                        for x in [[x[0], x[0] + 1.5], [x[1] - 1.5, x[1]]] {
                            m.block("top", x, [0., top], [0., d]);
                        }
                        let n = if w > 80. { "D8x4 Dx4 Dx4" } else { "D8x3 Dx3 Dx3" };
                        box_island(m, [x[0] + 1.5, x[1] - 1.5], 13., n);
                        m.line(x[0] + 1.5, 13., x[1] - 1.5, 13.);
                    }
                    "island-legs" => {
                        m.counter(x, d, top);
                        box_island(m, [x[0] + 1., x[1] - 1.], 15., "D6x3 Rx3");
                        for c in [x[0] + 3., x[1] - 3.] {
                            m.turned_leg(c, 3., top, 4.);
                            m.disc(c, 3., 2., false);
                        }
                        m.block("body", [x[0] + 5., x[1] - 5.], [top - 4., top], [2.4, 3.6]);
                        for c in [x[0] + 3., x[1] - 3.] {
                            m.block("body", [c - 0.6, c + 0.6], [top - 4., top], [5., 14.4]);
                        }
                        m.line(x[0] + 1., 15., x[1] - 1., 15.);
                    }
                    "island-farm" => {
                        m.counter(x, d, top);
                        m.pull = Pull::Cup;
                        let i = [x[0] + 3., x[1] - 3.];
                        box_island(m, i, 12., "D6x3 Rx3");
                        for (c, turn) in [(i[0], 90.), (i[1], -90.)] {
                            m.pull = Pull::None;
                            m.within([c, 0., (12. + d - 1.) / 2.], turn, |m| {
                                m.door(across(d - 14.), [4., 34.4], 0., Style::Cross, Hand::Center);
                            });
                        }
                        for c in [x[0] + 3.5, x[1] - 3.5] {
                            m.square_leg(c, 3., top, 3.5);
                        }
                        m.line(i[0], 12., i[1], 12.);
                    }
                    "island-bar" => {
                        // The lower counter faces the kitchen.
                        m.block("top", x, [34.5, 36.], [13., d]);
                        m.block("body", [x[0] + 1., x[1] - 1.], [0., 40.5], [9., 13.]);
                        m.block("top", x, [40.5, 42.], [0., 15.]);
                        m.within([0., 0., 13.], 0., |m| {
                            m.cabinet([x[0] + 1., x[1] - 1.], 34.5, d - 14., "D6x4 Rx4", 1);
                        });
                        for i in 0..4 {
                            let c = x[0] + 8. + (w - 16.) * i as f64 / 3.;
                            m.within([c, 0., 9.], 180., |m| m.corbel("body", 0., 2.5, 40.5, 11., 7.));
                        }
                        m.rect(x[0], x[1], 0., d);
                        m.rect(x[0], x[1], 0., 15.);
                    }
                    "island-round" => {
                        let r = d / 2.;
                        let c = x[1] - r;
                        let mut ring = vec![[x[0], 6.], [c - 17., 6.]];
                        ring.extend(arc([c, r], [r, r], [-135., 135.], 24));
                        ring.extend([[c - 17., d - 6.], [x[0], d - 6.]]);
                        m.plate("top", &ring, [top, h]);
                        m.polygon(&ring, true);
                        m.within([0., 0., 7.], 0., |m| {
                            let x = [x[0] + 1., c - 14.];
                            m.cabinet(x, 34.5, d - 14., "D6x2 Rx2", 1);
                            m.within([(x[0] + x[1]) / 2., 0., 0.], 180., |m| {
                                m.pull = Pull::None;
                                m.fronts(across(x[1] - x[0]), [4., 34.5], 0., "Px2");
                            });
                        });
                        m.cone("leg", [c + 2., 0., r], [c + 2., 1.5, r], [12., 11.], 24);
                        m.cone("leg", [c + 2., 1.5, r], [c + 2., 6., r], [6., 3.], 20);
                        m.cone("leg", [c + 2., 6., r], [c + 2., 30., r], [3., 3.4], 20);
                        m.cone("leg", [c + 2., 30., r], [c + 2., top, r], [3.4, 9.], 20);
                        m.disc(c + 2., r, 11.5, false);
                    }
                    "island-bookends" | "island-wine" => {
                        m.counter(x, d, top);
                        let end = 12.;
                        let i = [x[0] + end, x[1] - if id == "island-wine" { 0.5 } else { end }];
                        m.within([0., 0., 1.], 0., |m| {
                            m.cabinet(i, 34.5, d - 2., "D6x3 Rx3", 1);
                        });
                        let ends: &[(f64, f64)] = if id == "island-wine" {
                            &[(i[0], 90.)]
                        } else {
                            &[(i[0], 90.), (i[1], -90.)]
                        };
                        for &(c, turn) in ends {
                            m.within([c, 0., d / 2.], turn, |m| {
                                let x = across(d - 2.);
                                m.block("body", x, [0., 4.], [0., end - 3.5]);
                                m.carcass(x, [4., 34.5], [0., end - 0.5], 0);
                                let (a, b) = ([x[0] + BOARD, x[1] - BOARD], [4.75, 33.75]);
                                if id == "island-wine" {
                                    m.wine_lattice(a, b, [0.25, end - 0.7], [3, 3]);
                                } else {
                                    m.shelves(a, b, [0.25, end - 1.], 2);
                                }
                                m.line(x[0], 0., x[1], 0.);
                            });
                        }
                    }
                    "island-cart" | "island-cart-shelf" => {
                        m.counter(x, d, top);
                        for x in [x[0] + 2.5, x[1] - 2.5] {
                            for z in [2.5, d - 2.5] {
                                m.caster(x, z, 4.);
                                m.block("body", [x - 1., x + 1.], [4., top], [z - 1., z + 1.]);
                                m.disc(x, z, 1., false);
                            }
                        }
                        let i = [x[0] + 1.6, x[1] - 1.6];
                        let z = [1.6, d - 1.6];
                        if id == "island-cart" {
                            m.block("body", i, [5., 5.75], z);
                            m.block("body", [i[0] + 0.3, i[1] - 0.3], [5.75, top], [1.8, d - 2.35]);
                            m.pull = Pull::Knob;
                            m.fronts([x[0] + 3.5, x[1] - 3.5], [5.75, top], d - 2.35, "D6x2 W");
                        } else {
                            m.block("body", [i[0] + 0.3, i[1] - 0.3], [27.5, top], [1.8, d - 2.35]);
                            m.fronts([x[0] + 3.5, x[1] - 3.5], [27.5, top], d - 2.35, "Dx2");
                            for y in [7., 17.] {
                                for k in 0..7 {
                                    let z = 2. + (d - 6.2) * k as f64 / 6.;
                                    m.block("shelf", i, [y, y + 0.7], [z, z + 2.2]);
                                }
                                for c in [-9.5, 9.5] {
                                    m.crate_box([c - 8.4, c + 8.4], [y + 0.7, y + 7.7], [3., d - 3.]);
                                }
                            }
                        }
                        // The towel bar is inside the top's overhang.
                        m.rod("hardware", [x[0] + 0.6, 31., 3.], [x[0] + 0.6, 31., d - 3.], 0.35);
                        for z in [3.5, d - 3.5] {
                            m.rod("hardware", [x[0] + 0.6, 31., z], [x[0] + 1.6, 31., z], 0.3);
                        }
                    }
                    "island-table" => {
                        m.counter(x, d, top);
                        for x in [x[0] + 3., x[1] - 3.] {
                            for z in [3., d - 3.] {
                                m.turned_leg(x, z, top, 4.);
                                m.disc(x, z, 2., false);
                            }
                        }
                        m.block("body", [x[0] + 2., x[1] - 2.], [top - 6.5, top], [2.2, d - 2.2]);
                        m.fronts([x[0] + 5., x[1] - 5.], [top - 6.3, top - 0.1], d - 2.2, "Dx3");
                        m.block("shelf", [x[0] + 2.2, x[1] - 2.2], [6., 7.], [2.2, d - 2.2]);
                    }
                    "island-steel" => {
                        m.counter(x, d, top);
                        let t = 1.5;
                        for x in [[x[0] + 0.5, x[0] + 2.], [x[1] - 2., x[1] - 0.5]] {
                            for z in [[0.5, 2.], [d - 2., d - 0.5]] {
                                m.block("frame", x, [0., top], z);
                            }
                            m.block("frame", x, [8., 8. + t], [2., d - 2.]);
                        }
                        for z in [[0.5, 2.], [d - 2., d - 0.5]] {
                            m.block("frame", [x[0] + 2., x[1] - 2.], [8., 8. + t], z);
                        }
                        m.block("shelf", [x[0] + 0.6, x[1] - 0.6], [9.5, 10.5], [0.6, d - 0.6]);
                        m.block("body", [x[0] + 2., x[1] - 2.], [24.5, top], [1., d - 1.8]);
                        m.style = Style::Slab;
                        m.fronts([x[0] + 2., x[1] - 2.], [24.5, top], d - 1.8, "Dx3");
                    }
                    "island-curved" => {
                        let bow = |inset: f64, back: f64| {
                            let (a, b) = (x[0] + inset, x[1] - inset);
                            let mut ring = vec![[b, back], [b, d - 11. - inset]];
                            ring.extend(arc([0., d - 11. - inset], [b, 11.], [0., 180.], 20).into_iter().skip(1));
                            ring.push([a, back]);
                            ring
                        };
                        m.plate("top", &bow(0., 0.), [top, h]);
                        m.polygon(&bow(0., 0.), true);
                        m.plate("body", &bow(5., 6.), [0., 4.]);
                        m.plate("body", &bow(2., 3.), [4., top]);
                        m.within([0., 0., 3.], 180., |m| {
                            m.fronts([x[0] + 2., x[1] - 2.], [4., top], 0., "D6x4 Rx4");
                        });
                        // Slim pilasters divide the curved seating side.
                        for t in [-0.8f64, -0.4, 0., 0.4, 0.8] {
                            let c = (w / 2. - 2.) * t;
                            let z = d - 13. + 11. * (1. - t * t).sqrt();
                            m.block("door", [c - 1.2, c + 1.2], [4., top], [z - 1.4, z + 0.45]);
                        }
                    }
                    _ => {
                        let oval = |inset: f64| arc([0., d / 2.], [w / 2. - inset, d / 2. - inset], [0., 360.], 48);
                        let ring = |inset| {
                            let mut ring = oval(inset);
                            ring.pop();
                            ring
                        };
                        m.plate("top", &ring(0.), [top, h]);
                        m.polygon(&ring(0.), true);
                        m.plate("body", &ring(9.), [2.5, top]);
                        m.plate("frame", &ring(10.), [0., 2.5]);
                        let posts = oval(8.8);
                        for pair in posts.windows(2) {
                            for t in [0.25, 0.75] {
                                let p = [0, 1].map(|k| pair[0][k] + (pair[1][k] - pair[0][k]) * t);
                                m.cone("door", [p[0], 2.5, p[1]], [p[0], top, p[1]], [1.15, 1.15], 8);
                            }
                        }
                        m.polygon(&ring(9.), false);
                    }
                }
            },
        );
    }
}

const CARTS: Theme = &[("top", "counter-stainless"), ("body", "wood-oak"), ("shelf", "wood-oak")];
const WORK: Theme = &[("body", "wood-white-oak"), ("door", "wood-white-oak"), ("shelf", "wood-white-oak"), ("top", "counter-soapstone")];
const INDUSTRIAL: Theme = &[("body", "wood-walnut"), ("door", "wood-walnut"), ("shelf", "wood-walnut"), ("top", "counter-concrete")];

/// Benches and banquettes which match the kitchen cabinets.
fn seating_models(kit: &mut Kit) {
    for (id, name, size, theme, place, words) in [
        ("banquette-48", "Banquette Bench, 48\" Wide", [48., 36., 22.], WHITE, Place::Floor, "straight,high back"),
        ("banquette-72", "Banquette Bench with Drawers, 72\" Wide", [72., 36., 22.], SAGE, Place::Floor, "straight,drawer,high back"),
        ("banquette-l", "Corner Banquette, 72\" x 60\"", [72., 36., 60.], WHITE, Place::Floor, "corner,l-shaped,high back"),
        ("banquette-u", "U-Shaped Banquette", [96., 36., 60.], NAVY, Place::Floor, "u-shaped,booth,high back"),
        ("window-seat-48", "Window Seat with Drawers, 48\" Wide", [48., 18., 20.], WHITE, Place::Floor, "window seat,drawer"),
        ("window-seat-72", "Window Seat with Drawers, 72\" Wide", [72., 18., 20.], WHITE, Place::Floor, "window seat,drawer"),
        ("window-seat-open", "Window Seat with Open Cubbies", [60., 18., 18.], OAK, Place::Floor, "window seat,cubby,shoes"),
    ] {
        kit.model(
            Model { id, name, folder: "Kitchen/Banquettes", size, theme, place, surface: Some(18.), words: &format!("kitchen,bench,banquette,seating,storage,{words}") },
            |m| {
                let [w, h, d] = size;
                m.style = Style::Shaker;
                m.pull = Pull::Cup;
                // One straight section, with its fronts at depth `d`.
                let bench = |m: &mut Solid, x: [f64; 2], d: f64, face: &str, back: bool| {
                    let z = [0., d - 0.75];
                    m.block("body", [x[0], x[1]], [0., 3.], [0., d - 3.]);
                    m.carcass(x, [3., 14.75], z, 0);
                    m.fronts(x, [3., 14.75], d - 0.75, face);
                    m.block("body", x, [14.75, 15.5], [0., d]);
                    let n = ((x[1] - x[0]) / 26.).round().max(1.) as usize;
                    let step = (x[1] - x[0]) / n as f64;
                    let start = if back { 4. } else { 0.3 };
                    for i in 0..n {
                        let c = [x[0] + step * i as f64 + 0.1, x[0] + step * (i + 1) as f64 - 0.1];
                        m.block("cushion", c, [15.5, 17.5], [start, d - 0.2]);
                        m.block("cushion", [c[0] + 0.4, c[1] - 0.4], [17.5, 18.], [start + 0.4, d - 0.6]);
                        if back {
                            let ring = [[1., 18.2], [3.9, 18.2], [2.6, 33.], [1., 33.]];
                            m.profile("cushion", &ring, c);
                        }
                    }
                    if back {
                        m.block("body", x, [15.5, 35.], [0., 1.]);
                        m.block("body", x, [35., 36.], [0., 2.6]);
                    }
                };
                match id {
                    "banquette-l" | "banquette-u" => {
                        let s = 21.;
                        let x = across(w);
                        bench(m, x, s, "P", true);
                        let run = d - s;
                        let both = id == "banquette-u";
                        m.within([x[0], 0., s + run / 2.], -90., |m| {
                            bench(m, across(run), s, "D", true);
                        });
                        let mut ring = vec![[x[0], 0.], [x[1], 0.]];
                        if both {
                            m.within([x[1], 0., s + run / 2.], 90., |m| {
                                bench(m, across(run), s, "D", true);
                            });
                            ring.extend([[x[1], d], [x[1] - s, d], [x[1] - s, s]]);
                        } else {
                            ring.push([x[1], s]);
                        }
                        ring.extend([[x[0] + s, s], [x[0] + s, d], [x[0], d]]);
                        m.polygon(&ring, true);
                        // The back also fills the corner beside the main section.
                        for x in [x[0], x[1] - 1.].into_iter().take(1 + usize::from(both)) {
                            m.block("body", [x, x + 1.], [15.5, 35.], [1., s]);
                            m.block("body", [x, x + 1.], [35., 36.], [2.6, s]);
                        }
                        m.line(x[0], 4., x[1], 4.);
                        m.line(x[0] + 4., 4., x[0] + 4., d);
                        if both {
                            m.line(x[1] - 4., 4., x[1] - 4., d);
                        }
                    }
                    "window-seat-open" => {
                        let x = across(w);
                        m.block("body", x, [0., 1.], [0., d]);
                        m.block("body", x, [14.75, 15.5], [0., d]);
                        m.block("body", [x[0], x[1]], [1., 14.75], [0., 0.25]);
                        for i in 0..=4 {
                            let c = x[0] + 0.375 + (w - 0.75) * i as f64 / 4.;
                            m.block("body", [c - 0.375, c + 0.375], [1., 14.75], [0.25, d]);
                            m.line(c, 0., c, d);
                        }
                        m.block("cushion", x, [15.5, 18.], [0., d]);
                        m.rect(x[0], x[1], 0., d);
                    }
                    _ => {
                        let x = across(w);
                        let back = h > 20.;
                        let face = match id {
                            "banquette-48" => "Px2",
                            "window-seat-48" => "Dx2",
                            _ => "Dx3",
                        };
                        bench(m, x, d, face, back);
                        m.rect(x[0], x[1], 0., d);
                        if back {
                            m.line(x[0], 4., x[1], 4.);
                        }
                    }
                }
            },
        );
    }
}

impl Kit {
    /// A model with one fixed design. A support height of zero means none.
    #[allow(clippy::too_many_arguments)]
    fn one(
        &mut self,
        folder: &str,
        (id, name): (&str, &str),
        size: [f64; 3],
        theme: Theme,
        place: Place,
        support: f64,
        words: &str,
        build: impl FnOnce(&mut Solid, [f64; 2], f64, f64),
    ) {
        let [w, h, d] = size;
        let surface = (support > 0.).then_some(support);
        self.model(Model { id, name, folder, size, theme, place, surface, words }, move |m| {
            build(m, across(w), h, d)
        });
    }
}

// ---------------------------------------------------------------------------
// Closets

/// Below this height a run hangs on the wall and has no kick.
const HUNG: f64 = 1e-3;

fn closet_models(kit: &mut Kit) {
    use Bay::*;
    let shaker = Doors(Style::Shaker);
    // Names state the bays from left to right.
    let runs: [(&str, &str, Theme, f64, &[(f64, Bay)], &str); 24] = [
        ("reach-48-hang", "Reach-In: Double Hang and Shelves", WHITE, 16., &[(30., Double), (18., Shelves(6))], "double hang"),
        ("reach-48-long", "Reach-In: Long Hang and Shoes", OAK, 16., &[(28., Long), (20., Shoes(8))], "dresses,shoes"),
        ("reach-48-kids", "Children's Reach-In: Baskets and Double Hang", MAPLE, 16., &[(18., Baskets(4)), (30., Double)], "kids,nursery,toys"),
        ("reach-60-center", "Reach-In: Center Drawers, Hang Both Sides", WHITE, 16., &[(20., Double), (20., Chest(4, 3)), (20., Long)], "drawer tower"),
        ("reach-60-shoes", "Reach-In: Shoes, Double Hang, Shelves", GRAY, 16., &[(18., Shoes(9)), (28., Double), (14., Shelves(7))], "shoes"),
        ("reach-60-doors", "Reach-In: Cabinet Tower and Double Hang", NAVY, 16., &[(24., shaker), (36., Double)], "doors"),
        ("reach-72-classic", "Reach-In: Hang, Drawer Tower, Double Hang", WHITE, 16., &[(24., Long), (20., Chest(4, 3)), (28., Double)], "classic,drawer tower"),
        ("reach-72-pair", "His and Hers Reach-In, Shared Drawers", WALNUT, 16., &[(26., Double), (20., Drawers(4)), (26., Double)], "couple,shared"),
        ("reach-72-shelves", "Reach-In: Shelves Beside Long Hang", OAK, 16., &[(18., Shelves(7)), (36., Long), (18., Cubbies(2, 8))], "sweaters,cubbies"),
        ("reach-72-hamper", "Reach-In: Hamper Tower and Hang", SAGE, 16., &[(18., Hamper), (30., Double), (24., Long)], "laundry,hamper"),
        ("reach-84-drawers", "Reach-In: Twin Drawer Towers", ESPRESSO, 16., &[(20., Chest(5, 2)), (44., Double), (20., Chest(5, 2))], "symmetrical,drawers"),
        ("reach-84-shoes", "Reach-In: Shoe Tower Between Hanging Bays", WHITE, 16., &[(30., Double), (24., Shoes(9)), (30., Long)], "shoes"),
        ("reach-96-full", "Reach-In: Four-Bay Full Wall", WHITE, 16., &[(24., Long), (24., Chest(4, 3)), (24., Double), (24., Shoes(9))], "complete,wall"),
        ("reach-96-doors", "Reach-In: Glass Towers and Double Hang", CREAM, 16., &[(22., Doors(Style::Panes(2, 5))), (52., Double), (22., Doors(Style::Panes(2, 5)))], "glass,boutique"),
        ("reach-96-family", "Family Reach-In: Baskets, Hang, Cubbies", MAPLE, 16., &[(24., Baskets(4)), (24., Double), (24., Cubbies(3, 8)), (24., Double)], "family,kids"),
        ("reach-120-boutique", "Boutique Closet Wall, Five Bays", WALNUT, 18., &[(24., Shoes(9)), (24., Double), (24., Chest(5, 2)), (24., Long), (24., Shelves(6))], "boutique,luxury,wall"),
        ("tower-drawers", "Closet Drawer Tower", WHITE, 16., &[(24., Chest(6, 2))], "tower,drawers"),
        ("tower-shoes", "Slanted Shoe Tower", WHITE, 14., &[(30., Shoes(10))], "tower,shoes"),
        ("tower-cubbies", "Shoe Cubby Tower, 24 Pairs", OAK, 14., &[(30., Cubbies(3, 8))], "tower,shoes,cubby"),
        ("tower-hamper", "Tilt-Out Hamper Tower", SAGE, 16., &[(20., Hamper)], "tower,laundry,hamper"),
        ("tower-baskets", "Wire Basket Tower", GRAY, 16., &[(20., Baskets(5))], "tower,basket"),
        ("tower-linen", "Open Linen Tower", CREAM, 18., &[(24., Shelves(6))], "tower,linen,towels"),
        ("tower-louver", "Louvered Linen Closet", WHITE, 18., &[(30., Doors(Style::Louver))], "tower,linen,towels,door"),
        ("tower-mirror", "Mirrored Closet Tower", GRAY, 18., &[(22., Doors(Style::Mirror))], "tower,mirror,door"),
    ];
    for (id, name, theme, d, bays, words) in runs {
        let w: f64 = bays.iter().map(|b| b.0).sum();
        let folder = if id.starts_with("tower") { "Closet/Towers" } else { "Closet/Reach-In" };
        let words = format!("closet,organizer,wardrobe,{words}");
        let name = format!("{name}, {w}\" Wide");
        kit.one(folder, (&format!("closet-{id}"), &name), [w, 84., d], theme, Place::Floor, 0., &words, |m, x, h, d| {
            m.style = Style::Slab;
            m.run(x[0], [0., h], d, bays);
        });
    }
    // Suspended systems leave the floor clear for cleaning.
    let hung: [(&str, &str, Theme, &[(f64, Bay)], &str); 5] = [
        ("hung-60", "Suspended Closet: Double Hang and Shelves", WHITE, &[(36., Double), (24., Shelves(4))], "double hang"),
        ("hung-72", "Suspended Closet: Center Drawers", OAK, &[(24., Long), (24., Chest(3, 3)), (24., Double)], "drawers"),
        ("hung-84", "Suspended Closet: Shoes and Hang", GRAY, &[(24., Shoes(7)), (36., Double), (24., Cubbies(2, 6))], "shoes,cubbies"),
        ("hung-96", "Suspended Closet: Twin Shelf Towers", WHITE, &[(18., Shelves(5)), (60., Double), (18., Shelves(5))], "symmetrical"),
        ("hung-36", "Suspended Closet: Single Double-Hang Bay", MAPLE, &[(36., Double)], "narrow"),
    ];
    for (id, name, theme, bays, words) in hung {
        let w: f64 = bays.iter().map(|b| b.0).sum();
        let words = format!("closet,organizer,wall hung,floating,{words}");
        let name = format!("{name}, {w}\" Wide");
        kit.one("Closet/Suspended", (&format!("closet-{id}"), &name), [w, 72., 14.], theme, Place::Wall(12.), 0., &words, |m, x, h, d| {
            m.style = Style::Slab;
            m.run(x[0], [HUNG, h], d, bays);
        });
    }
    // Side runs list their bays from the entry on the left, and from the back
    // wall on the right. The back run stands between them.
    type Bays = &'static [(f64, Bay)];
    let rooms: [(&str, &str, Theme, f64, Bays, Bays, Bays, &str); 7] = [
        ("walk-l-72", "Corner Closet", WHITE, 72., &[(24., Chest(4, 3)), (36., Double)], &[(30., Long), (26., Shelves(6))], &[], "corner,l-shaped"),
        ("walk-l-96", "Walk-In Corner Closet", OAK, 96., &[(24., Shoes(9)), (48., Double)], &[(30., Long), (24., Chest(5, 2)), (26., Double)], &[], "corner,l-shaped"),
        ("walk-l-120", "Large Walk-In Corner Closet", WALNUT, 120., &[(24., Shelves(6)), (24., Chest(5, 2)), (36., Double)], &[(40., Double), (24., Cubbies(3, 8)), (40., Long)], &[], "corner,l-shaped"),
        ("walk-u-84", "Compact U-Shaped Walk-In", WHITE, 84., &[(24., Shelves(6)), (36., Double)], &[(26., Chest(4, 3)), (26., Shoes(9))], &[(36., Double), (24., Long)], "u-shaped"),
        ("walk-u-96", "U-Shaped Walk-In Closet", GRAY, 96., &[(24., Shoes(9)), (48., Double)], &[(20., Shelves(6)), (24., Chest(5, 2)), (20., Shelves(6))], &[(36., Long), (36., Double)], "u-shaped"),
        ("walk-u-120", "Dressing Room, U-Shaped", CREAM, 120., &[(24., Doors(Style::Mirror)), (24., Shoes(9)), (36., Double)], &[(28., Long), (32., Chest(5, 2)), (28., Double)], &[(36., Double), (24., Cubbies(3, 8)), (24., Shelves(6))], "u-shaped,dressing room"),
        ("walk-galley", "Two-Sided Walk-In Closet", ESPRESSO, 88., &[(24., Chest(5, 2)), (30., Long), (30., Double)], &[], &[(36., Double), (24., Shoes(9)), (24., Shelves(6))], "galley,two sided"),
    ];
    for (id, name, theme, w, left, back, right, words) in rooms {
        let d: f64 = left.iter().map(|b| b.0).sum();
        let words = format!("closet,walk-in,organizer,wardrobe,{words}");
        let name = format!("{name}, {w}\" x {d}\"");
        let place = if back.is_empty() { Place::Free } else { Place::Floor };
        kit.one("Closet/Walk-In", (&format!("closet-{id}"), &name), [w, 84., d], theme, place, 0., &words, |m, x, h, d| {
            m.style = Style::Slab;
            let y = [0., h];
            m.within([x[0], 0., d / 2.], -90., |m| {
                m.run(-d / 2., y, 16., left);
            });
            if !back.is_empty() {
                m.run(x[0] + 16., y, 16., back);
            }
            if !right.is_empty() {
                m.within([x[1], 0., d / 2.], 90., |m| {
                    m.run(-d / 2., y, 16., right);
                });
            }
        });
    }
    // Ventilated shelving with rods below the front lip.
    for (id, name, w, h, words) in [
        ("single", "Wire Shelf with Hanging Rod", 48., 14., "single hang"),
        ("double", "Wire Closet, Double Hang", 60., 84., "double hang"),
        ("tower", "Wire Closet with Shelf Tower", 72., 84., "tower,shelves"),
        ("shoes", "Wire Closet with Shoe Shelves", 60., 84., "shoes"),
        ("linen", "Wire Linen Shelves, Five Tiers", 36., 84., "linen,pantry"),
        ("corner", "Wire Corner Closet", 60., 84., "corner,l-shaped"),
    ] {
        let d = if id == "corner" { 60. } else { 12.5 };
        let place = if id == "single" { Place::Wall(62.) } else { Place::Floor };
        kit.one("Closet/Wire", (&format!("closet-wire-{id}"), name), [w, h, d], CHROME_WIRE, place, 0., &format!("closet,wire,ventilated,organizer,{words}"), |m, x, h, d| {
            let depth = 12.5;
            let deck = depth - 0.2;
            let hang = |m: &mut Solid, x: [f64; 2], y: f64| {
                m.wire_shelf(x, y, [0., depth], 1.4);
                m.rod("rod", [x[0], y - 2.6, deck - 0.6], [x[1], y - 2.6, deck - 0.6], 0.5);
                let n = ((x[1] - x[0]) / 24.).ceil() as usize;
                for i in 0..=n {
                    let c = x[0] + 0.5 + (x[1] - x[0] - 1.) * i as f64 / n as f64;
                    m.rod("hardware", [c, y - 11., 0.25], [c, y - 1.4, deck - 0.4], 0.22);
                }
                m.line(x[0], deck - 0.6, x[1], deck - 0.6);
            };
            let post = |m: &mut Solid, c: f64| {
                for z in [0.4, deck] {
                    m.cone("frame", [c, 0., z], [c, h, z], [0.4, 0.4], 8);
                }
            };
            let top = h - 0.3;
            if id != "corner" {
                m.rect(x[0], x[1], 0., d);
            }
            match id {
                "single" => {
                    hang(m, x, h - 0.22);
                    for c in [x[0] + 0.5, x[1] - 0.5] {
                        m.block("hardware", [c - 0.5, c + 0.5], [0., h - 2.], [0., 0.25]);
                    }
                }
                "double" => {
                    hang(m, x, top);
                    hang(m, x, h * 0.5);
                    post(m, x[0] + 0.4);
                    post(m, x[1] - 0.4);
                }
                "tower" => {
                    let (a, b) = (-9., 9.);
                    hang(m, x, top);
                    hang(m, [b, x[1]], h * 0.5);
                    for c in [x[0] + 0.4, a, b, x[1] - 0.4] {
                        post(m, c);
                    }
                    for i in 1..5 {
                        m.wire_shelf([a, b], 14. * i as f64, [0., depth], 1.);
                    }
                    m.line(a, 0., a, d);
                    m.line(b, 0., b, d);
                }
                "shoes" => {
                    hang(m, x, top);
                    hang(m, x, h * 0.55);
                    post(m, x[0] + 0.4);
                    post(m, x[1] - 0.4);
                    for y in [6., 14., 22.] {
                        m.wire_shelf(x, y, [0., depth], -1.4);
                    }
                }
                "linen" => {
                    for i in 0..5 {
                        m.wire_shelf(x, top - 17. * i as f64, [0., depth], 1.2);
                    }
                    post(m, x[0] + 0.4);
                    post(m, x[1] - 0.4);
                    for i in 1..6 {
                        m.line(x[0] + 6. * i as f64, 0., x[0] + 6. * i as f64, d);
                    }
                }
                _ => {
                    for y in [top, h * 0.5] {
                        hang(m, x, y);
                        m.within([x[0], 0., (d + depth) / 2.], -90., |m| hang(m, across(d - depth), y));
                    }
                    post(m, x[1] - 0.4);
                    post(m, x[0] + 0.4);
                    m.within([x[0], 0., (d + depth) / 2.], -90., |m| post(m, -(d - depth) / 2. + 0.4));
                    m.polygon(&corner_outline(w, d, depth), true);
                }
            }
        });
    }
}

fn wardrobe_models(kit: &mut Kit) {
    let folder = "Closet/Wardrobes";
    // Hinged wardrobes: fronts are listed from the top.
    for (id, name, w, theme, style, face, crown, words) in [
        ("two-door", "Two-Door Wardrobe", 40., OAK, Style::Shaker, "W", false, "hinged"),
        ("drawer-base", "Wardrobe over Two Drawers", 42., WHITE, Style::Shaker, "W D9 D10", true, "drawers"),
        ("three-door", "Three-Door Wardrobe with Drawers", 60., WALNUT, Style::Slab, "Rx3 D10x3", false, "drawers,wide"),
        ("four-door", "Four-Door Wardrobe with Cornice", 78., CREAM, Style::Beaded, "Rx4", true, "wide,traditional"),
        ("louver", "Louvered Wardrobe", 48., SAGE, Style::Louver, "W", true, "louver,coastal"),
        ("arched", "Arched-Panel Armoire", 48., CHERRY, Style::Arch, "W D12", true, "armoire,traditional"),
        ("reeded", "Reeded Modern Wardrobe", 48., OAK, Style::Reeded, "W", false, "fluted,modern"),
        ("glass", "Glass-Door Boutique Wardrobe", 48., BLACK, Style::Panes(1, 3), "W", false, "glass,boutique,display"),
        ("barn", "Crossbuck Farmhouse Wardrobe", 48., PINE, Style::Cross, "W D10x2", true, "farmhouse,rustic"),
        ("mirror", "Mirror-Front Wardrobe", 48., GRAY, Style::Mirror, "W", false, "mirror"),
        ("gentleman", "Gentleman's Chest", 48., ESPRESSO, Style::Shaker, "W30 D9x2 D D", true, "armoire,chest,drawers"),
        ("kids", "Children's Low Wardrobe", 36., BLUE, Style::Plank, "W D9x2", false, "kids,nursery"),
    ] {
        let h = if id == "kids" { 56. } else if id == "gentleman" { 66. } else { 84. };
        kit.one(folder, (&format!("wardrobe-{id}"), name), [w, h, 24.], theme, Place::Floor, 0., &format!("closet,wardrobe,armoire,{words}"), |m, x, h, d| {
            m.style = style;
            m.rect(x[0], x[1], 0., d);
            let (body, top, front) = if crown {
                ([x[0] + 1.5, x[1] - 1.5], h - 3., d - 1.5)
            } else {
                (x, h, d)
            };
            if crown {
                m.cornice(x, d, h - 3.);
            }
            // Bracket feet hold the case above the floor.
            for c in [body[0], body[1] - 4.] {
                for z in [[0., 3.], [front - 3.75, front - 0.75]] {
                    m.block("leg", [c, c + 4.], [0., 4.], z);
                }
            }
            m.carcass(body, [4., top], [0., front - BOARD], 0);
            let inner = [body[0] + BOARD, body[1] - BOARD];
            m.block("shelf", inner, [top - 13., top - 12.25], [0.25, front - 2.]);
            m.fronts(body, [4., top], front - BOARD, face);
            m.pole(inner, top - 15., d / 2.);
            m.line(body[0], front - 1., body[1], front - 1.);
        });
    }
    for (id, name, w, theme, panels, words) in [
        ("slide-mirror", "Sliding Mirror Wardrobe", 72., WHITE, &[Style::Mirror, Style::Mirror][..], "sliding,mirror"),
        ("slide-mixed", "Sliding Wardrobe, Mirror and Wood", 96., WALNUT, &[Style::Slab, Style::Mirror, Style::Slab], "sliding,mirror,wide"),
        ("slide-slat", "Sliding Slatted Wardrobe", 72., OAK, &[Style::Louver, Style::Louver], "sliding,slatted"),
        ("slide-glass", "Sliding Paneled Glass Wardrobe", 84., BLACK, &[Style::Panes(1, 4), Style::Panes(1, 4)], "sliding,glass,shoji"),
    ] {
        kit.one(folder, (&format!("wardrobe-{id}"), name), [w, 86., 26.], theme, Place::Floor, 0., &format!("closet,wardrobe,{words}"), |m, x, h, d| {
            m.pull = Pull::None;
            m.rect(x[0], x[1], 0., d);
            m.carcass(x, [0., h], [0., d], 0);
            let n = panels.len();
            let inner = [x[0] + BOARD, x[1] - BOARD];
            let back = d - 3.;
            for i in 1..n {
                let c = inner[0] + (inner[1] - inner[0]) * i as f64 / n as f64;
                m.block("body", [c - 0.375, c + 0.375], [BOARD, h - BOARD], [0.25, back]);
            }
            for y in [[BOARD, 1.25], [h - 1.25, h - BOARD]] {
                m.block("hardware", inner, y, [back, d - 0.1]);
            }
            let step = (inner[1] - inner[0]) / n as f64;
            for (i, &style) in panels.iter().enumerate() {
                let c = [inner[0] + step * i as f64, inner[0] + step * (i + 1) as f64];
                // Neighbors overlap by an inch on separate tracks.
                let c = [(c[0] - 0.5).max(inner[0]), (c[1] + 0.5).min(inner[1])];
                let z = if i % 2 == 0 { d - 1.1 } else { d - 2.4 };
                m.door(c, [1.25, h - 1.25], z, style, Hand::Center);
                m.rect(c[0], c[1], z, z + BOARD);
                m.pole([(inner[0] + step * i as f64) + 0.4, inner[0] + step * (i + 1) as f64 - 0.4], h - 16., d * 0.44);
            }
            m.block("shelf", inner, [h - 13., h - 12.25], [0.3, back - 0.1]);
        });
    }
    kit.one(folder, ("wardrobe-corner", "Diagonal Corner Wardrobe"), [40., 84., 40.], WHITE, Place::Floor, 0., "closet,wardrobe,corner,diagonal", |m, x, h, d| {
        let leg = 20.;
        let ring = diagonal_outline(d, d, leg);
        for y in [[3., 3.75], [70., 70.75], [h - BOARD, h]] {
            m.plate("body", &ring, y);
        }
        m.plate("body", &diagonal_outline(d, d, leg - 2.), [0., 3.]);
        let y = [3.75, h - BOARD];
        for y in [[y[0], 70.], [70.75, y[1]]] {
            m.block("body", [x[0], x[0] + 0.5], y, [0., d]);
            m.block("body", [x[0] + 0.5, x[1]], y, [0., 0.5]);
            m.block("body", [x[1] - BOARD, x[1]], y, [0.5, leg - 0.8]);
            m.block("body", [x[0] + 0.5, x[0] + leg - 0.8], y, [d - BOARD, d]);
        }
        let run = (d - leg) * std::f64::consts::SQRT_2;
        m.within([x[0] + (leg + d) / 2., 0., (leg + d) / 2.], -45., |m| {
            m.style = Style::Shaker;
            m.fronts(across(run - 1.1), [3., h], -BOARD, "W");
            m.pole(across(run * 0.9), 66., -14.);
        });
        m.polygon(&ring, true);
    });
    kit.one(folder, ("wardrobe-open", "Open Wardrobe with Drawers"), [60., 78., 20.], OAK, Place::Floor, 0., "closet,wardrobe,open,modern,drawers", |m, x, h, d| {
        let post = 1.5;
        for x in [[x[0], x[0] + post], [x[1] - post, x[1]]] {
            for z in [[0., post], [d - post, d]] {
                m.block("frame", x, [0., h], z);
            }
            for y in [6., h - post] {
                m.block("frame", x, [y, y + post], [post, d - post]);
            }
        }
        let i = [x[0] + post, x[1] - post];
        for z in [[0., post], [d - post, d]] {
            m.block("frame", i, [h - post, h], z);
        }
        m.block("shelf", i, [64., 65.], [0.3, d - 0.3]);
        m.carcass([i[0], 6.], [7.5, 27.], [0., d - BOARD], 0);
        m.style = Style::Slab;
        m.fronts([i[0], 6.], [7.5, 27.], d - BOARD, "Dx2 Dx2");
        m.block("shelf", [6., i[1]], [7.5, 8.25], [0.3, d - 0.3]);
        m.pole(i, 61., d / 2.);
        m.rect(x[0], x[1], 0., d);
        m.line(6., 0., 6., d);
    });
}

const PIPE: Theme = &[("frame", "metal-iron"), ("rod", "metal-iron"), ("hardware", "metal-iron"), ("shelf", "wood-oak")];

fn closet_accessories(kit: &mut Kit) {
    let shoes = "Closet/Shoe Storage";
    kit.one(shoes, ("shoe-slatted", "Slatted Shoe Rack, Three Tiers"), [36., 26., 12.], PINE, Place::Floor, 26., "shoes,rack,entry", |m, x, h, d| {
        for x in [[x[0], x[0] + 1.], [x[1] - 1., x[1]]] {
            for z in [[0., 1.5], [d - 1.5, d]] {
                m.block("body", x, [0., h], z);
            }
            m.block("body", x, [h - 1.5, h], [1.5, d - 1.5]);
        }
        for y in [4., 14., h - 0.7] {
            for i in 0..5 {
                let z = 0.4 + 2.35 * i as f64;
                m.block("shelf", [x[0] + 1., x[1] - 1.], [y, y + 0.7], [z, z + 1.8]);
                if y == 4. {
                    m.line(x[0], z + 1.8, x[1], z + 1.8);
                }
            }
        }
        m.rect(x[0], x[1], 0., d);
    });
    kit.one(shoes, ("shoe-bench", "Shoe Bench with Cushion"), [42., 19., 15.], WHITE, Place::Floor, 19., "shoes,bench,entry,seat", |m, x, h, d| {
        m.carcass(x, [0., h - 2.5], [0., d], 0);
        m.grid([x[0] + BOARD, x[1] - BOARD], [BOARD, h - 3.25], [0.25, d - 0.3], [4, 2], 0.6);
        m.block("cushion", x, [h - 2.5, h - 0.5], [0., d]);
        m.block("cushion", [x[0] + 0.5, x[1] - 0.5], [h - 0.5, h], [0.5, d - 0.5]);
        m.rect(x[0], x[1], 0., d);
        m.rect(x[0] + 1., x[1] - 1., 1., d - 1.);
    });
    for (id, name, w, h, n, theme) in [
        ("shoe-tilt-two", "Slim Tilt-Out Shoe Cabinet, Two Tiers", 32., 32., 2, WHITE),
        ("shoe-tilt-three", "Slim Tilt-Out Shoe Cabinet, Three Tiers", 24., 48., 3, OAK),
        ("shoe-tilt-wide", "Wide Tilt-Out Shoe Cabinet, Four Doors", 48., 34., 2, WALNUT),
    ] {
        kit.one(shoes, (id, name), [w, h, 9.], theme, Place::Floor, h, "shoes,tilt-out,slim,entry,cabinet", |m, x, h, d| {
            m.style = Style::Slab;
            m.carcass(x, [3., h - 1.], [0., d - 1.75], 0);
            m.block("top", x, [h - 1., h], [0., d]);
            for c in [x[0] + 1.5, x[1] - 1.5] {
                for z in [1.5, d - 3.] {
                    m.cone("leg", [c, 0., z], [c, 3., z], [0.45, 0.8], 10);
                }
            }
            let cell = (h - 4.) / n as f64;
            let across = if w > 40. { 2 } else { 1 };
            for i in 0..n {
                let y = 3. + cell * i as f64;
                for j in 0..across {
                    let step = w / across as f64;
                    let x = [x[0] + step * j as f64, x[0] + step * (j + 1) as f64];
                    m.drawer(x, [y, y + cell], d - 1.75);
                }
            }
            m.rect(x[0], x[1], 0., d);
            m.line(x[0], d - 1.7, x[1], d - 1.7);
        });
    }
    kit.one(shoes, ("shoe-carousel", "Revolving Shoe Tower"), [24., 66., 24.], WHITE, Place::Free, 0., "shoes,revolving,rotating,carousel", |m, x, h, d| {
        let c = d / 2.;
        let ring = {
            let mut ring = arc([0., c], [12., 12.], [0., 360.], 32);
            ring.pop();
            ring
        };
        for i in 0..7 {
            let y = (h - 1.) * i as f64 / 6.;
            m.plate("shelf", &ring, [y, y + 1.]);
        }
        for i in 0..6 {
            let y = [(h - 1.) * i as f64 / 6. + 1., (h - 1.) * (i + 1) as f64 / 6.];
            m.block("body", [x[0] + 0.6, x[1] - 0.6], y, [c - 0.3, c + 0.3]);
            for z in [[0.6, c - 0.3], [c + 0.3, d - 0.6]] {
                m.block("body", [-0.3, 0.3], y, z);
            }
        }
        m.polygon(&ring, true);
        m.line(x[0], c, x[1], c);
        m.line(0., 0., 0., d);
    });
    kit.one(shoes, ("shoe-boots", "Boot Rack with Drip Tray"), [30., 24., 13.], OAK, Place::Floor, 0., "boots,shoes,entry,tray", |m, x, h, d| {
        m.tray("sink", x, [0., 1.4], [0., d]);
        for x in [x[0] + 1., x[1] - 1.] {
            m.block("body", [x - 0.5, x + 0.5], [0.4, h], [d / 2. - 1.5, d / 2. + 1.5]);
        }
        for y in [12., h - 1.5] {
            m.block("body", [x[0] + 1.5, x[1] - 1.5], [y, y + 1.2], [d / 2. - 0.6, d / 2. + 0.6]);
        }
        for i in 0..5 {
            let c = x[0] + 5. + 5. * i as f64;
            for s in [-1., 1.] {
                m.cone("rod", [c, 12.6, d / 2.], [c, 15.6, d / 2. + 5. * s], [0.4, 0.4], 8);
            }
            m.line(c, 1.5, c, d - 1.5);
        }
        m.rect(x[0], x[1], 0., d);
    });

    let racks = "Closet/Garment Racks";
    for (id, name, size, words) in [
        ("rack-rolling", "Rolling Garment Rack", [48., 66., 20.], "single rail"),
        ("rack-double", "Double-Rail Rolling Garment Rack", [54., 68., 24.], "double rail"),
        ("rack-shelf", "Garment Rack with Wood Shelves", [42., 72., 16.], "shelf,industrial"),
        ("rack-aframe", "A-Frame Garment Rack", [44., 60., 20.], "wood,a-frame"),
    ] {
        let theme = if id == "rack-aframe" { OAK } else { PIPE };
        kit.one(racks, (id, name), size, theme, Place::Free, 0., &format!("clothes,garment,rack,hanging,{words}"), |m, x, h, d| {
            let ends = [x[0] + 0.6, x[1] - 0.6];
            m.rect(x[0], x[1], 0., d);
            match id {
                "rack-aframe" => {
                    let c = d / 2.;
                    for s in [x[0] + 0.7, x[1] - 1.7] {
                        for z in [0., d - 1.5] {
                            let top = c - 0.75 + (z - c + 0.75) * 0.08;
                            m.taper("leg", [s, s + 1.], [z, z + 1.5], [0., h - 1.], [s, s + 1.], [top, top + 1.5]);
                        }
                        m.block("leg", [s, s + 1.], [8., 9.], [2., d - 2.]);
                    }
                    m.cone("rod", [x[0], h - 0.8, c], [x[1], h - 0.8, c], [0.8, 0.8], 12);
                    for i in 0..5 {
                        let z = 2.4 + 3.2 * i as f64;
                        m.block("shelf", [x[0] + 0.7, x[1] - 0.7], [9., 9.7], [z, z + 2.4]);
                    }
                    m.line(x[0], c, x[1], c);
                }
                "rack-shelf" => {
                    for c in ends {
                        for z in [0.6, d - 0.6] {
                            m.cone("frame", [c, 0., z], [c, h, z], [0.55, 0.55], 10);
                        }
                    }
                    for y in [8., 58., h - 1.6] {
                        m.block("shelf", x, [y, y + 1.], [0., d]);
                    }
                    m.cone("rod", [ends[0], 54., d / 2.], [ends[1], 54., d / 2.], [0.5, 0.5], 10);
                    for c in ends {
                        m.rod("frame", [c, 54., 0.6], [c, 54., d - 0.6], 0.45);
                    }
                    m.line(x[0], d / 2., x[1], d / 2.);
                }
                _ => {
                    let rails: &[f64] = if id == "rack-double" { &[5., 19.] } else { &[10.] };
                    for x in [x[0] + 0.9, x[1] - 0.9] {
                        for z in [1.5, d - 1.5] {
                            m.caster(x, z, 3.);
                        }
                        m.block("frame", [x - 0.6, x + 0.6], [3., 4.2], [0., d]);
                        for &z in rails {
                            m.cone("frame", [x, 4.2, z], [x, h - 0.6, z], [0.55, 0.55], 10);
                        }
                    }
                    for &z in rails {
                        m.cone("rod", [x[0] + 0.3, h - 0.6, z], [x[1] - 0.3, h - 0.6, z], [0.6, 0.6], 12);
                        m.line(x[0], z, x[1], z);
                    }
                    let n = if rails.len() > 1 { 6 } else { 5 };
                    for i in 0..n {
                        let z = 2. + (d - 4.) * i as f64 / (n - 1) as f64;
                        m.rod("frame", [x[0] + 1.2, 3.6, z], [x[1] - 1.2, 3.6, z], 0.25);
                    }
                }
            }
        });
    }
    kit.one(racks, ("rack-valet", "Clothes Valet Stand"), [18., 44., 13.], WALNUT, Place::Free, 0., "valet,suit,stand", |m, x, h, d| {
        for s in [-5., 5.] {
            m.block("leg", [s - 0.6, s + 0.6], [0., 1.4], [0., d]);
            m.block("leg", [s - 0.6, s + 0.6], [1.4, h - 6.], [d / 2. - 0.6, d / 2. + 0.6]);
        }
        let mut ring = vec![[x[0], h - 6.], [x[1], h - 6.], [x[1], h - 4.6]];
        ring.extend(arc([0., h - 4.6], [9., 4.6], [0., 180.], 14).into_iter().skip(1));
        ring.pop();
        ring.push([x[0], h - 4.6]);
        m.facing("body", &ring, [d / 2. - 0.7, d / 2. + 0.7]);
        m.cone("rod", [-6., 30., d / 2. + 1.4], [6., 30., d / 2. + 1.4], [0.4, 0.4], 10);
        for s in [-5., 5.] {
            m.rod("rod", [s, 30., d / 2.], [s, 30., d / 2. + 1.4], 0.35);
        }
        m.tray("body", [-7., 7.], [33., 34.5], [d / 2. + 0.6, d / 2. + 5.]);
        m.rect(x[0], x[1], d / 2. - 0.7, d / 2. + 0.7);
        m.rect(-7., 7., d / 2. + 0.6, d / 2. + 5.);
    });

    let fittings = "Closet/Fittings";
    kit.one(fittings, ("rod-pulldown", "Pull-Down Wardrobe Lift"), [36., 34., 14.], WHITE, Place::Wall(48.), 0., "rod,lift,accessible,ada", |m, x, h, d| {
        for (a, b) in [(x[0], x[0] + 1.2), (x[1] - 1.2, x[1])] {
            m.block("hardware", [a, b], [0., 8.], [4., 10.]);
            let c = (a + b) / 2.;
            m.rod("rod", [c, 5., 7.], [c, h - 0.7, d - 0.8], 0.4);
        }
        m.cone("rod", [x[0], h - 0.7, d - 0.8], [x[1], h - 0.7, d - 0.8], [0.7, 0.7], 12);
        m.rod("hardware", [0., h - 0.7, d - 0.8], [0., 8., d - 0.6], 0.3);
        m.block("hardware", [x[0], x[0] + 1.2], [2., 6.], [0., 4.]);
        m.block("hardware", [x[1] - 1.2, x[1]], [2., 6.], [0., 4.]);
        m.rect(x[0], x[1], 0., d);
        m.line(x[0], d - 0.8, x[1], d - 0.8);
    });
    kit.one(fittings, ("rod-corner", "Curved Corner Closet Rod with Shelf"), [30., 10., 30.], WHITE, Place::Wall(68.), 0., "rod,corner,curved,shelf", |m, x, h, d| {
        let ring = quarter(d, d, 0.);
        m.plate("shelf", &ring, [h - BOARD, h]);
        let bend = arc([x[0], 0.], [22., 22.], [0., 90.], 14);
        let bend: Vec<_> = bend.iter().map(|&[x, z]| [x, h - 4., z]).collect();
        m.path("rod", &bend, 0.6);
        m.block("body", [x[0], x[0] + BOARD], [0., h - BOARD], [BOARD, d - 1.]);
        m.block("body", [x[0], x[1] - 1.], [0., h - BOARD], [0., BOARD]);
        m.polygon(&ring, true);
        m.line(x[0], 22., x[0] + 15.6, 15.6);
        m.line(x[0] + 15.6, 15.6, x[0] + 22., 0.);
    });
    for (id, name, words) in [
        ("pullout-ties", "Pull-Out Tie and Scarf Rack, Shown Open", "ties,scarves"),
        ("pullout-belts", "Pull-Out Belt Rack, Shown Open", "belts,hooks"),
    ] {
        kit.one(fittings, (id, name), [5., 6., 26.], CHROME_WIRE, Place::Wall(54.), 0., &format!("closet,pull-out,{words}"), |m, x, h, d| {
            m.block("hardware", [x[0], x[0] + 0.8], [h - 2., h], [0., 14.]);
            m.block("frame", [x[0] + 0.8, x[0] + 1.6], [h - 1.8, h - 0.2], [2., d]);
            let n = if id == "pullout-ties" { 10 } else { 6 };
            for i in 0..n {
                let z = 4. + (d - 6.) * i as f64 / (n - 1) as f64;
                m.cone("rod", [x[0] + 1.4, h - 1.2, z], [x[1], h - 0.6, z], [0.2, 0.2], 6);
                if n == 6 {
                    m.rod("rod", [x[0] + 1.2, h - 1.8, z], [x[0] + 1.2, 0., z], 0.15);
                }
                m.line(x[0] + 1.4, z, x[1], z);
            }
            if n == 10 {
                m.block("frame", [x[0] + 0.8, x[0] + 1.6], [0., h - 1.8], [d - 1., d]);
            }
            m.rect(x[0], x[0] + 1.6, 0., d);
        });
    }
    kit.one(fittings, ("pullout-pants", "Pull-Out Trouser Rack, Shown Open"), [24., 6., 34.], WHITE, Place::Wall(36.), 0., "closet,pull-out,pants,trousers", |m, x, h, d| {
        for x in [[x[0], x[0] + 0.7], [x[1] - 0.7, x[1]]] {
            m.block("hardware", x, [h - 2., h], [0., 16.]);
        }
        let i = [x[0] + 0.7, x[1] - 0.7];
        for x in [[i[0], i[0] + 0.6], [i[1] - 0.6, i[1]]] {
            m.block("frame", x, [h - 1.6, h - 0.4], [14., d - BOARD]);
        }
        m.door(x, [0., h], d - BOARD, Style::Slab, Hand::Center);
        for k in 0..8 {
            let z = 15. + 2.4 * k as f64;
            m.cone("rod", [i[0] + 0.3, h - 1., z], [i[1] - 0.3, h - 1., z], [0.3, 0.3], 8);
            m.line(i[0], z, i[1], z);
        }
        m.rect(x[0], x[1], 0., d);
    });
    kit.one(fittings, ("fold-iron", "Fold-Out Ironing Station, Shown Open"), [15., 60., 50.], WHITE, Place::Wall(12.), 0., "ironing board,laundry,built-in", |m, x, h, d| {
        m.carcass(x, [0., h], [0., 6.], 0);
        m.block("shelf", [x[0] + BOARD, x[1] - BOARD], [44., 44.75], [0.25, 5.5]);
        let y = 24.;
        let mut ring = vec![[-6., 5.8], [6., 5.8], [6., 34.]];
        ring.extend(arc([0., 34.], [6., d - 34.], [0., 180.], 12).into_iter().skip(1));
        m.plate("cushion", &ring, [y, y + 1.]);
        m.plate("frame", &ring.iter().map(|&[x, z]| [x * 0.9, 5.9 + (z - 5.9) * 0.95]).collect::<Vec<_>>(), [y - 0.5, y]);
        for s in [-3., 3.] {
            m.rod("frame", [s, 4., 5.], [s, y - 0.5, 26.], 0.4);
        }
        m.rect(x[0], x[1], 0., 6.);
        m.polygon(&ring, true);
    });
    kit.one(fittings, ("hook-rail", "Peg Rail with Shelf"), [36., 9., 8.], WHITE, Place::Wall(60.), 0., "hooks,pegs,shaker,coat", |m, x, h, d| {
        m.block("body", x, [0., h - BOARD], [0., BOARD]);
        m.block("shelf", x, [h - BOARD, h], [0., d]);
        for i in 0..6 {
            let c = x[0] + 3. + 6. * i as f64;
            m.cone("leg", [c, 2.4, BOARD], [c, 3.2, 3.6], [0.35, 0.3], 8);
            m.cone("leg", [c, 3.2, 3.6], [c, 3.35, 4.2], [0.6, 0.6], 8);
            m.disc(c, 3.6, 0.6, false);
        }
        for c in [x[0] + 0.5, x[1] - 0.5] {
            m.corbel("body", c, 1., h - BOARD, 6.5, 6.5);
        }
        m.rect(x[0], x[1], 0., d);
    });

    let furniture = "Closet/Islands and Dressers";
    for (id, name, size, theme, words) in [
        ("closet-island-glass", "Glass-Top Jewelry Island", [48., 38., 28.], WHITE, "jewelry,glass top"),
        ("closet-island-bench", "Closet Island with Bench End", [66., 36., 26.], GRAY, "bench,seat"),
        ("closet-island-hamper", "Closet Island with Hampers", [54., 36., 28.], SAGE, "hamper,laundry"),
        ("closet-island-shoes", "Closet Island with Shoe Cubbies", [60., 36., 30.], WALNUT, "shoes,cubbies"),
        ("jewelry-tower", "Jewelry Tower with Mirror", [18., 60., 15.], ESPRESSO, "jewelry,mirror,small drawers"),
        ("dresser-six", "Six-Drawer Closet Dresser", [60., 34., 20.], OAK, "dresser,drawers"),
        ("dresser-tall", "Tall Lingerie Chest", [22., 54., 18.], CREAM, "chest,drawers,narrow"),
        ("dresser-vanity", "Closet Vanity with Knee Space", [54., 30., 20.], NAVY, "vanity,makeup,desk"),
    ] {
        let place = if id.starts_with("closet-island") { Place::Free } else { Place::Floor };
        kit.one(furniture, (id, name), size, theme, place, size[1], &format!("closet,dressing room,{words}"), |m, x, h, d| {
            m.style = Style::Shaker;
            let top = h - 1.5;
            match id {
                "closet-island-glass" => {
                    m.cabinet([x[0] + 1., x[1] - 1.], h - 5., d - 1., "Dx2 Dx2 Dx2", 0);
                    let f = 1.5;
                    let y = [h - 5., h - 0.5];
                    m.block("body", x, y, [0., f]);
                    m.block("body", x, y, [d - f, d]);
                    for x in [[x[0], x[0] + f], [x[1] - f, x[1]]] {
                        m.block("body", x, y, [f, d - f]);
                    }
                    let i = [x[0] + f, x[1] - f];
                    m.block("cushion", i, [h - 5., h - 4.], [f, d - f]);
                    for k in 1..6 {
                        let c = i[0] + (i[1] - i[0]) * k as f64 / 6.;
                        m.block("shelf", [c - 0.2, c + 0.2], [h - 4., h - 1.5], [f, d - f]);
                        m.line(c, f, c, d - f);
                    }
                    m.block("glass", x, [h - 0.5, h], [0., d]);
                    m.rect(x[0], x[1], 0., d);
                }
                "closet-island-bench" => {
                    let end = x[1] - 20.;
                    m.counter([x[0], end], d, top);
                    m.cabinet([x[0] + 0.7, end - 0.7], top, d - 1., "D7x2 Dx2 Dx2", 0);
                    m.block("body", [end - 0.7, x[1]], [0., 15.], [1.5, d - 1.5]);
                    m.block("cushion", [end - 0.7, x[1]], [15., 18.5], [1., d - 1.]);
                    m.rect(end, x[1], 1., d - 1.);
                }
                "closet-island-hamper" => {
                    m.counter(x, d, top);
                    m.pull = Pull::Cup;
                    m.cabinet([x[0] + 0.7, x[1] - 0.7], top, d - 1., "D8x3 Dx3", 0);
                    m.line(x[0], d - 1.7, x[1], d - 1.7);
                }
                "closet-island-shoes" => {
                    m.counter(x, d, top);
                    let i = [x[0] + 0.7, x[1] - 0.7];
                    m.within([0., 0., 13.], 0., |m| {
                        m.cabinet(i, top, d - 14., "D7x3 Dx3 Dx3", 0);
                    });
                    m.within([0., 0., 13.], 180., |m| {
                        m.block("body", i, [0., 4.], [0., 10.]);
                        m.carcass(i, [4., top], [0., 12.], 0);
                        m.grid([i[0] + BOARD, i[1] - BOARD], [4.75, top - BOARD], [0.25, 11.7], [6, 4], 0.6);
                    });
                    m.line(x[0], 13., x[1], 13.);
                }
                "jewelry-tower" => {
                    m.cabinet(x, 44., d - 0.5, "D5 D5 D5 D5 D D", 0);
                    m.block("top", x, [44., 45.], [0., d]);
                    m.carcass([x[0] + 1., x[1] - 1.], [45., h], [0., 8.], 0);
                    m.pull = Pull::Knob;
                    m.upper = true;
                    m.door([x[0] + 1., x[1] - 1.], [45., h], 8., Style::Mirror, Hand::Right);
                    for i in 0..5 {
                        let c = x[0] + 3. + 3. * i as f64;
                        m.cone("hardware", [c, 57., 0.25], [c, 57., 1.6], [0.25, 0.25], 6);
                    }
                    m.rect(x[0], x[1], 0., d);
                    m.rect(x[0] + 1., x[1] - 1., 0., 8.75);
                }
                "dresser-six" | "dresser-tall" => {
                    m.counter(x, d, top);
                    let i = [x[0] + 0.7, x[1] - 0.7];
                    m.carcass(i, [6., top], [0., d - 1.75], 0);
                    let face = if id == "dresser-six" { "Dx2 Dx2 Dx2" } else { "D6 D6 D D D D" };
                    m.pull = if id == "dresser-six" { Pull::Bar } else { Pull::Knob };
                    m.fronts(i, [6., top], d - 1.75, face);
                    for x in [x[0] + 2., x[1] - 2.] {
                        for z in [1.6, d - 3.4] {
                            m.cone("leg", [x, 0., z], [x, 6., z], [0.6, 1.2], 12);
                        }
                    }
                    m.line(x[0], d - 1., x[1], d - 1.);
                }
                _ => {
                    m.counter(x, d, top);
                    for i in [[x[0] + 0.7, x[0] + 15.], [x[1] - 15., x[1] - 0.7]] {
                        m.cabinet(i, top, d - 1., "D6 D D", 0);
                        m.line(i[0], d - 1., i[1], d - 1.);
                    }
                    let i = [x[0] + 15., x[1] - 15.];
                    m.block("body", i, [top - 4.5, top], [1., d - 1.75]);
                    m.fronts(i, [top - 4.5, top], d - 1.75, "D");
                    m.block("body", i, [10., top - 4.5], [0., BOARD]);
                }
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Entry storage

fn mudroom_models(kit: &mut Kit) {
    for (id, name, bays, bay_width, theme, upper, lower, words) in [
        ("one", "Mudroom Locker, One Bay", 1, 24., WHITE, "open", "drawer", "narrow"),
        ("two", "Mudroom Lockers, Two Bays", 2, 21., WHITE, "open", "drawer", ""),
        ("three", "Mudroom Lockers, Three Bays", 3, 20., NAVY, "door", "drawer", "doors above"),
        ("four", "Mudroom Lockers, Four Bays", 4, 20., SAGE, "door", "open", "doors above,shoe cubbies"),
        ("five", "Family Mudroom Wall, Five Bays", 5, 20., GRAY, "door", "drawer", "large family"),
        ("oak", "Oak Mudroom Lockers with Baskets", 3, 22., OAK, "basket", "basket", "baskets"),
        ("closed", "Closed-Door Lockers, Three Bays", 3, 18., GREEN, "full", "drawer", "doors"),
        ("bench", "Hall Tree Bench with Hooks", 2, 24., BLACK, "none", "open", "hall tree"),
        ("farm", "Farmhouse Hall Tree with Cubbies", 3, 18., CREAM, "cubby", "open", "hall tree,farmhouse"),
    ] {
        let h = if upper == "none" { 72. } else { 84. };
        let w = bays as f64 * bay_width;
        let words = format!("mudroom,locker,entry,coat,bench,hooks,shoes,{words}");
        kit.one("Entry/Lockers", (&format!("locker-{id}"), name), [w, h, 18.], theme, Place::Floor, 18., &words, |m, x, h, d| {
            m.style = Style::Shaker;
            m.pull = Pull::Cup;
            m.rect(x[0], x[1], 0., d);
            let deep = d;
            let shallow = if upper == "full" { d } else { 14. };
            let (seat, shelf) = (18., 68.);
            let crown = h - 3.;
            // Seat and base
            m.block("body", x, [0., 3.], [0., d - 2.]);
            m.block("top", x, [seat - 1.25, seat], [0., deep]);
            m.block("body", x, [3., seat - 1.25], [0., 0.25]);
            m.block("body", x, [3., 3.75], [0.25, d - 1.]);
            // Beadboard back
            let n = (w / 3.) as usize;
            for i in 0..n {
                let a = x[0] + w * i as f64 / n as f64;
                m.block("body", [a + 0.06, a + w / n as f64 - 0.06], [seat, crown], [0.2, 0.5]);
            }
            m.block("body", x, [seat, crown], [0., 0.2]);
            m.cornice(x, shallow + 1.5, crown);
            for i in 0..=bays {
                let c = (x[0] + bay_width * i as f64).clamp(x[0] + 0.5, x[1] - 0.5);
                m.block("body", [c - 0.5, c + 0.5], [3.75, seat - 1.25], [0.25, d - 1.]);
                m.block("body", [c - 0.5, c + 0.5], [seat, crown], [0.5, shallow]);
                if i > 0 && i < bays {
                    m.line(c, 0., c, shallow);
                }
            }
            for i in 0..bays {
                let a = [
                    x[0] + bay_width * i as f64 + if i == 0 { 1. } else { 0.5 },
                    x[0] + bay_width * (i + 1) as f64 - if i + 1 == bays { 1. } else { 0.5 },
                ];
                match lower {
                    "drawer" => m.drawer([a[0] - 0.4, a[1] + 0.4], [3.75, seat - 1.25], d - 1.),
                    "basket" => m.crate_box([a[0] + 0.6, a[1] - 0.6], [3.75, seat - 3.], [2., d - 1.]),
                    _ => {
                        let c = (a[0] + a[1]) / 2.;
                        m.block("body", [c - 0.3, c + 0.3], [3.75, seat - 1.25], [0.25, d - 1.5]);
                    }
                }
                m.block("cushion", [a[0] + 0.2, a[1] - 0.2], [seat, seat + 1.6], [1., d - 0.5]);
                // Hooks
                let rail = if upper == "none" { 60. } else { 58. };
                m.block("body", a, [rail, rail + 3.5], [0.5, 1.2]);
                for t in [0.25, 0.75] {
                    let c = a[0] + (a[1] - a[0]) * t;
                    m.path("hardware", &[[c, rail + 2.6, 1.2], [c, rail + 2.2, 3.4], [c, rail + 3.3, 4.]], 0.25);
                    m.path("hardware", &[[c, rail + 1.2, 1.2], [c, rail + 0.4, 2.2], [c, rail + 1.1, 2.8]], 0.22);
                    m.disc(c, 3.4, 0.5, false);
                }
                let wide = [a[0] - 0.4, a[1] + 0.4];
                match upper {
                    "none" => {}
                    "full" => {
                        m.block("shelf", a, [shelf, shelf + BOARD], [0.5, shallow - 1.]);
                        m.door(wide, [seat + 2., crown], shallow - BOARD, Style::Louver, Hand::Right);
                    }
                    _ => {
                        m.block("shelf", a, [shelf, shelf + BOARD], [0.5, shallow]);
                        match upper {
                            "door" => {
                                m.upper = true;
                                m.pull = Pull::Knob;
                                let hand = if i % 2 == 0 { Hand::Right } else { Hand::Left };
                                m.door(wide, [shelf + 0.1, crown], shallow, Style::Shaker, hand);
                                m.pull = Pull::Cup;
                                m.upper = false;
                            }
                            "basket" => m.crate_box([a[0] + 0.6, a[1] - 0.6], [shelf + BOARD, crown - 2.], [1.5, shallow - 0.5]),
                            "cubby" => {
                                let c = (a[0] + a[1]) / 2.;
                                m.block("body", [c - 0.3, c + 0.3], [shelf + BOARD, crown], [0.5, shallow - 0.5]);
                            }
                            _ => {}
                        }
                    }
                }
            }
        });
    }
    let folder = "Entry/Hall Storage";
    kit.one(folder, ("hall-mirror", "Mirrored Hall Tree with Umbrella Stand"), [42., 80., 16.], ESPRESSO, Place::Floor, 18., "hall tree,mirror,umbrella,coat,entry", |m, x, h, d| {
        let post = 2.;
        for c in [x[0], -9., 7., x[1] - post] {
            m.block("body", [c, c + post], [0., h - 3.], [0., post]);
        }
        m.cornice(x, 6., h - 3.);
        for y in [16., 38., 70.] {
            m.block("body", x, [y, y + 2.], [0.3, 1.7]);
        }
        m.block("mirror", [-7., 7.], [40., 70.], [0.4, 0.8]);
        m.block("body", [-7., 7.], [18., 38.], [0.4, 0.8]);
        m.block("top", [-10., 10.], [16.75, 18.], [2., d]);
        for c in [-8.8, 8.8] {
            m.square_leg(c, d - 1.4, 16.75, 2.);
        }
        for s in [-1., 1.] {
            let c = 15. * s;
            m.tray("sink", [c - 5., c + 5.], [0., 2.], [2., d - 2.]);
            m.rod("hardware", [c - 5.5, 24., 9.], [c + 5.5, 24., 9.], 0.35);
            for e in [c - 5.3, c + 5.3] {
                m.rod("hardware", [e, 24., 1.8], [e, 24., 9.], 0.35);
            }
            for y in [44., 62.] {
                m.path("hardware", &[[c, y + 1., 0.5], [c, y, 4.], [c, y + 2., 5.]], 0.3);
            }
            m.rect(c - 5.5, c + 5.5, 1.5, d - 2.);
        }
        for y in [44., 62.] {
            for (a, b) in [(x[0] + 2., -9.), (9., x[1] - 2.)] {
                m.block("body", [a, b], [y, y + 2.], [0.2, 1.2]);
            }
        }
        m.rect(x[0], x[1], 0., 6.);
        m.rect(-10., 10., 2., d);
    });
    kit.one(folder, ("hall-corner", "Corner Mudroom Bench with Hooks"), [54., 72., 54.], WHITE, Place::Floor, 18., "mudroom,corner,bench,hooks,l-shaped", |m, x, _, d| {
        let s = 17.;
        m.style = Style::Shaker;
        let leg = |m: &mut Solid, x: [f64; 2]| {
            m.carcass(x, [0., 16.75], [0., s - 1.], 0);
            let n = ((x[1] - x[0]) / 15.).round() as usize;
            for i in 1..n {
                let c = x[0] + (x[1] - x[0]) * i as f64 / n as f64;
                m.block("body", [c - 0.375, c + 0.375], [0.75, 16.], [0.25, s - 1.3]);
            }
            m.block("body", x, [18., 71.], [0., 0.5]);
            m.block("body", x, [71., 72.], [0., 3.]);
            for y in [40., 60.] {
                m.block("body", x, [y, y + 3.], [0.5, 1.2]);
            }
            for i in 0..2 * n {
                let c = x[0] + (x[1] - x[0]) * (i as f64 + 0.5) / (2 * n) as f64;
                m.path("hardware", &[[c, 62.4, 1.2], [c, 61.6, 3.6], [c, 62.8, 4.4]], 0.28);
            }
        };
        leg(m, x);
        m.within([x[0], 0., (s + d) / 2.], -90., |m| leg(m, across(d - s)));
        m.block("body", [x[0], x[0] + 0.5], [18., 71.], [0.5, s]);
        m.block("body", [x[0], x[0] + 3.], [71., 72.], [3., s]);
        let ring = corner_outline(d, d, s);
        m.plate("top", &ring, [16.75, 18.]);
        m.polygon(&ring, true);
        m.line(x[0], 1.2, x[1], 1.2);
        m.line(x[0] + 1.2, 0., x[0] + 1.2, d);
    });
    kit.one(folder, ("hall-console", "Slim Entry Console with Baskets"), [48., 32., 12.], OAK, Place::Floor, 32., "entry,console,table,basket", |m, x, h, d| {
        m.counter(x, d, h - 1.5);
        let post = 1.8;
        for a in [x[0] + 0.5, x[1] - 0.5 - post] {
            for z in [0.5, d - 0.5 - post] {
                m.block("leg", [a, a + post], [0., h - 1.5], [z, z + post]);
            }
        }
        let i = [x[0] + 1., x[1] - 1.];
        m.block("body", i, [h - 7., h - 1.5], [0.8, d - 1.55]);
        m.style = Style::Slab;
        m.fronts([x[0] + 2.3, x[1] - 2.3], [h - 7., h - 1.5], d - 1.55, "Dx3");
        m.block("shelf", i, [5., 6.], [0.8, d - 0.8]);
        for c in [-14., 0., 14.] {
            m.crate_box([c - 6., c + 6.], [6., 15.], [1.4, d - 1.4]);
        }
    });
    kit.one(folder, ("hall-drop", "Wall Drop Zone with Mail Slots"), [30., 30., 9.], NAVY, Place::Wall(42.), 0., "drop zone,mail,keys,charging,entry", |m, x, h, d| {
        m.block("body", x, [0., h], [0., BOARD]);
        m.block("shelf", x, [h - BOARD, h], [BOARD, d]);
        m.block("shelf", x, [8., 8.75], [BOARD, d - 1.]);
        for i in 0..=5 {
            let c = x[0] + 0.3 + (30. - 0.6) * i as f64 / 5.;
            m.block("shelf", [c - 0.3, c + 0.3], [8.75, 18.], [BOARD, d - 1.5]);
            m.line(c, 0., c, d - 1.5);
        }
        m.block("shelf", x, [18., 18.75], [BOARD, d - 1.]);
        for i in 0..6 {
            let c = x[0] + 2.5 + 5. * i as f64;
            m.path("hardware", &[[c, 4.4, BOARD], [c, 3.4, 2.4], [c, 4.6, 3.]], 0.22);
        }
        m.rect(x[0], x[1], 0., d);
    });
}

// ---------------------------------------------------------------------------
// Pantries

#[derive(Clone, Copy)]
enum Food {
    Shelves(usize),
    /// A counter with drawers below and shelves above.
    Counter,
    /// The same with doors below the counter.
    Closed,
    Crates(usize),
    Cans(usize),
    Wine,
    Trays,
    Baskets(usize),
}

impl Solid {
    /// Pantry sections of one height. Counter sections are deeper.
    fn pantry(&mut self, x0: f64, h: f64, d: f64, bays: &[(f64, Food)]) {
        let shallow = 12.;
        let mut x = x0;
        for &(w, food) in bays {
            let out = [x, x + w];
            let a = [x + BOARD, x + w - BOARD];
            let b = [BOARD, h - BOARD];
            let deep = matches!(food, Food::Counter | Food::Closed);
            let depth = if deep { shallow } else { d };
            let low = if deep { 34.5 } else { 0. };
            self.carcass(out, [if deep { 36. } else { 0. }, h], [0., depth], 0);
            let z = [0.25, depth - 0.2];
            match food {
                Food::Counter | Food::Closed => {
                    let face = if matches!(food, Food::Counter) { "D7 D D" } else { "D7 W" };
                    self.cabinet(out, low, d - 0.75, face, 0);
                    self.counter(out, d, low);
                    self.shelves(a, [52., h - BOARD], z, 2);
                    self.block("shelf", a, [52., 52.75], z);
                }
                Food::Shelves(n) => self.shelves(a, b, z, n),
                Food::Crates(n) => {
                    let step = 11.;
                    for i in 0..n {
                        let y = 2. + step * i as f64;
                        self.crate_box([a[0] + 0.5, a[1] - 0.5], [y, y + 7.], [1.5, depth - 0.4]);
                        for x in [[a[0], a[0] + 0.45], [a[1] - 0.45, a[1]]] {
                            self.block("shelf", x, [y - 0.6, y - 0.05], [1., depth - 0.5]);
                        }
                    }
                    let y = 2. + step * n as f64;
                    self.block("shelf", a, [y, y + BOARD], z);
                    self.shelves(a, [y, b[1]], z, 2);
                }
                Food::Cans(n) => {
                    // Cans roll toward a lip on each sloping shelf.
                    for i in 0..n {
                        let y = 2. + (h - 8.) * i as f64 / n as f64;
                        let ring = [[0.3, y + 3.], [0.3, y + 3.5], [depth - 0.8, y + 0.5], [depth - 0.8, y]];
                        self.profile("shelf", &ring, a);
                        self.block("shelf", a, [y, y + 2.], [depth - 0.8, depth - 0.3]);
                    }
                }
                Food::Wine => {
                    let cells = ((a[1] - a[0]) / 11.).round().max(1.) as usize;
                    self.wine_lattice(a, [b[0], 46.], z, [cells, 4]);
                    self.block("shelf", a, [46., 46.75], z);
                    self.shelves(a, [46.75, b[1]], z, 2);
                }
                Food::Trays => {
                    let n = 5;
                    for i in 1..n {
                        let c = a[0] + (a[1] - a[0]) * i as f64 / n as f64;
                        self.block("shelf", [c - 0.2, c + 0.2], [b[0], 24.], z);
                        self.block("shelf", [c - 0.2, c + 0.2], [h - 18., b[1]], z);
                    }
                    self.block("shelf", a, [24., 24.75], z);
                    self.block("shelf", a, [h - 18.75, h - 18.], z);
                    self.shelves(a, [24.75, h - 18.75], z, 2);
                }
                Food::Baskets(n) => {
                    for i in 0..n {
                        let y = 2. + 11. * i as f64;
                        self.wire_basket([a[0] + 0.5, a[1] - 0.5], [y, y + 7.], [1., depth - 0.6]);
                        self.block("shelf", a, [y - 0.75, y], z);
                    }
                    self.shelves(a, [11. * n as f64, b[1]], z, 3);
                }
            }
            self.rect(out[0], out[1], 0., depth);
            x += w;
        }
    }
}

const BAKER: Theme = &[("top", "counter-butcher-block"), ("shelf", "wood-oak"), ("frame", "metal-iron")];
const PANTRY_WOOD: Theme = &[("top", "counter-butcher-block"), ("shelf", "wood-oak")];

fn pantry_models(kit: &mut Kit) {
    use Food::*;
    type Bays = &'static [(f64, Food)];
    let rooms: [(&str, &str, Theme, [f64; 2], Bays, Bays, Bays, &str); 15] = [
        ("wall-48", "Pantry Wall: Counter and Shelves", WHITE, [48., 20.], &[], &[(30., Counter), (18., Shelves(5))], &[], "counter"),
        ("wall-72", "Pantry Wall: Crates, Counter, Trays", PANTRY_WOOD, [72., 20.], &[], &[(20., Crates(4)), (34., Counter), (18., Trays)], &[], "counter,produce,trays"),
        ("wall-96", "Pantry Wall: Four Stations", SAGE, [96., 22.], &[], &[(24., Shelves(5)), (24., Closed), (24., Counter), (24., Baskets(4))], &[], "counter,baskets"),
        ("wall-120", "Butler's Pantry Wall", NAVY, [120., 24.], &[], &[(24., Wine), (36., Closed), (36., Counter), (24., Trays)], &[], "butler,wine,counter"),
        ("shelf-60", "Shallow Pantry Shelves", WHITE, [60., 12.], &[], &[(30., Shelves(6)), (30., Shelves(6))], &[], "shallow,open"),
        ("cans-48", "Canned Goods Pantry Wall", MAPLE, [48., 14.], &[], &[(24., Cans(8)), (24., Shelves(6))], &[], "cans,rotation"),
        ("l-60", "Corner Walk-In Pantry", WHITE, [60., 60.], &[(24., Crates(4)), (36., Shelves(5))], &[(44., Shelves(5))], &[], "corner,l-shaped,walk-in"),
        ("l-84", "Corner Pantry with Counter", PANTRY_WOOD, [84., 72.], &[(36., Counter), (36., Shelves(5))], &[(24., Shelves(5)), (24., Trays), (20., Cans(8))], &[], "corner,l-shaped,walk-in,counter"),
        ("l-96", "Large Corner Pantry", GRAY, [96., 72.], &[(24., Wine), (48., Shelves(5))], &[(40., Closed), (40., Counter)], &[], "corner,l-shaped,walk-in,wine"),
        ("u-72", "U-Shaped Walk-In Pantry", WHITE, [72., 60.], &[(24., Crates(4)), (36., Shelves(5))], &[(40., Shelves(5))], &[(36., Shelves(5)), (24., Trays)], "u-shaped,walk-in"),
        ("u-96", "U-Shaped Pantry with Back Counter", GREEN, [96., 72.], &[(36., Shelves(5)), (36., Shelves(5))], &[(32., Counter), (32., Closed)], &[(36., Shelves(5)), (36., Baskets(4))], "u-shaped,walk-in,counter"),
        ("u-120", "Grand Walk-In Pantry", CREAM, [120., 84.], &[(24., Wine), (24., Crates(4)), (36., Shelves(5))], &[(28., Closed), (32., Counter), (28., Closed)], &[(36., Shelves(5)), (24., Cans(8)), (24., Trays)], "u-shaped,walk-in,counter,wine"),
        ("tower-crates", "Produce Crate Tower", PINE, [20., 18.], &[], &[(20., Crates(5))], &[], "tower,produce,vegetable,crate"),
        ("tower-cans", "Rolling Can Dispenser Tower", WHITE, [16., 16.], &[], &[(16., Cans(9))], &[], "tower,cans,dispenser"),
        ("tower-wine", "Wine Tower with Shelves", ESPRESSO, [24., 13.], &[], &[(24., Wine)], &[], "tower,wine,bottles"),
    ];
    for (id, name, theme, [w, d], left, back, right, words) in rooms {
        let folder = if id.starts_with("tower") {
            "Pantry/Towers"
        } else if left.is_empty() {
            "Pantry/Walls"
        } else {
            "Pantry/Walk-In"
        };
        let name = if left.is_empty() { format!("{name}, {w}\" Wide") } else { format!("{name}, {w}\" x {d}\"") };
        kit.one(folder, (&format!("pantry-{id}"), &name), [w, 84., d], theme, Place::Floor, 0., &format!("pantry,food,kitchen,storage,{words}"), |m, x, h, d| {
            m.style = Style::Shaker;
            if left.is_empty() {
                m.pantry(x[0], h, d, back);
                return;
            }
            let s = 16.;
            m.within([x[0], 0., d / 2.], -90., |m| m.pantry(-d / 2., h, s, left));
            m.pantry(x[0] + s, h, s, back);
            if !right.is_empty() {
                m.within([x[1], 0., d / 2.], 90., |m| m.pantry(-d / 2., h, s, right));
            }
        });
    }

    let hutches = "Pantry/Freestanding";
    for (id, name, size, theme, words) in [
        ("hutch-farm", "Farmhouse Pantry Hutch", [48., 80., 18.], CREAM, "hutch,china,plate rail"),
        ("hutch-glass", "Glass-Front China Hutch", [54., 84., 18.], NAVY, "hutch,china,glass"),
        ("hutch-baker", "Baker's Rack with Butcher Block", [36., 72., 18.], BAKER, "baker,rack,open"),
        ("hutch-coffee", "Coffee Bar Hutch with Mug Hooks", [42., 78., 18.], GREEN, "coffee,mugs,bar"),
        ("jelly", "Beadboard Jelly Cupboard", [36., 56., 16.], PINE, "jelly cupboard,vintage,beadboard"),
        ("larder", "Double-Door Larder, Shown Open", [96., 80., 24.], SAGE, "larder,open,door racks"),
        ("wire-commercial", "Chrome Wire Pantry Rack", [36., 72., 18.], CHROME_WIRE, "commercial,wire,metro"),
        ("wire-wide", "Wide Chrome Wire Pantry Rack", [60., 74., 18.], CHROME_WIRE, "commercial,wire,metro"),
        ("wire-cart", "Rolling Wire Pantry Cart", [24., 40., 14.], CHROME_WIRE, "wire,cart,rolling"),
        ("produce-stand", "Slanted Produce Stand", [36., 48., 20.], BUTCHER, "produce,market,crate"),
        ("bulk-bins", "Bulk Bin Tower with Scoops Shelf", [30., 60., 18.], WALNUT, "bulk,grain,bins"),
        ("potato", "Potato and Onion Bin", [18., 34., 15.], MAPLE, "potato,onion,bin,tilt-out"),
    ] {
        let support = match id {
            "potato" | "wire-cart" => size[1],
            _ => 0.,
        };
        kit.one(hutches, (&format!("pantry-{id}"), name), size, theme, Place::Floor, support, &format!("pantry,kitchen,freestanding,storage,{words}"), |m, x, h, d| {
            m.style = Style::Shaker;
            m.pull = Pull::Knob;
            let w = x[1] - x[0];
            if id != "larder" {
                m.rect(x[0], x[1], 0., d);
            }
            match id {
                "hutch-farm" | "hutch-glass" | "hutch-coffee" => {
                    let i = [x[0] + 0.7, x[1] - 0.7];
                    let face = match id {
                        "hutch-farm" => "D6x3 Rx3",
                        "hutch-glass" => "D6x2 Rx4",
                        _ => "D6x2 W",
                    };
                    m.cabinet(i, 32.5, d - 0.75, face, 1);
                    m.counter(x, d, 32.5);
                    let u = [x[0] + 1.5, x[1] - 1.5];
                    let top = h - 3.;
                    m.cornice(x, 13., top);
                    let y = [34., top];
                    for x in [[u[0], u[0] + 1.], [u[1] - 1., u[1]]] {
                        m.block("body", x, y, [0., 11.]);
                    }
                    let a = [u[0] + 1., u[1] - 1.];
                    let n = (w / 4.) as usize;
                    for k in 0..n {
                        let s = (a[1] - a[0]) / n as f64;
                        let c = a[0] + s * k as f64;
                        m.block("body", [c + 0.05, c + s - 0.05], y, [0.1, 0.5]);
                    }
                    m.block("body", a, y, [0., 0.1]);
                    let shelves: &[f64] = if id == "hutch-coffee" { &[56., 66.] } else { &[50., 60., 70.] };
                    for &s in shelves {
                        m.block("shelf", a, [s, s + BOARD], [0.5, 10.2]);
                        if id == "hutch-farm" {
                            m.rod("shelf", [a[0], s + 2.6, 9.4], [a[1], s + 2.6, 9.4], 0.25);
                        }
                    }
                    if id == "hutch-glass" {
                        m.upper = true;
                        m.style = Style::Panes(2, 3);
                        m.fronts(u, [46., top], 11., "Rx4");
                        m.block("shelf", a, [46., 46.75], [0.5, 10.9]);
                    }
                    if id == "hutch-coffee" {
                        for k in 0..7 {
                            let c = a[0] + (a[1] - a[0]) * (k as f64 + 0.5) / 7.;
                            m.path("hardware", &[[c, 56., 5.], [c, 54.4, 5.], [c, 53.8, 6.], [c, 54.6, 6.8]], 0.16);
                        }
                    }
                    m.rect(x[0], x[1], 0., 13.);
                }
                "hutch-baker" => {
                    for c in [x[0] + 0.6, x[1] - 0.6] {
                        for (z, top) in [(0.6, h), (d - 0.6, 34.)] {
                            m.cone("frame", [c, 0., z], [c, top, z], [0.6, 0.6], 10);
                        }
                        m.cone("frame", [c, 34., 11.], [c, h - 2., 11.], [0.5, 0.5], 10);
                        for y in [50., 64., h - 2.] {
                            m.rod("frame", [c, y, 0.6], [c, y, 11.], 0.35);
                        }
                    }
                    m.block("top", x, [34., 36.], [0., d]);
                    for y in [10., 22.] {
                        m.block("shelf", [x[0] + 0.3, x[1] - 0.3], [y, y + 1.], [0.3, d - 0.3]);
                    }
                    for y in [50., 64.] {
                        m.block("shelf", [x[0] + 0.3, x[1] - 0.3], [y, y + 1.], [0.3, 11.3]);
                    }
                    for (a, b) in [([x[0] + 0.6, 36.], [x[1] - 0.6, 50.]), ([x[1] - 0.6, 36.], [x[0] + 0.6, 50.])] {
                        m.rod("frame", [a[0], a[1], 0.5], [b[0], b[1], 0.5], 0.25);
                    }
                    m.rod("frame", [x[0] + 0.6, h - 0.5, 0.6], [x[1] - 0.6, h - 0.5, 0.6], 0.45);
                    m.line(x[0], 11., x[1], 11.);
                }
                "jelly" => {
                    let i = [x[0] + 0.7, x[1] - 0.7];
                    m.block("body", x, [h - 1.2, h], [0., d]);
                    m.carcass(i, [6., h - 1.2], [0., d - 1.5], 3);
                    m.fronts(i, [h - 7.4, h - 1.2], d - 1.5, "Dx2");
                    m.pair(i, [6., h - 7.4], d - 1.5, Style::Plank);
                    for c in [i[0], i[1] - 2.] {
                        for z in [0., d - 3.5] {
                            m.block("leg", [c, c + 2.], [0., 6.], [z, z + 2.]);
                        }
                    }
                    m.line(x[0], d - 1.5, x[1], d - 1.5);
                }
                "larder" => {
                    let b = [x[0] + 24., x[1] - 24.];
                    m.block("body", b, [0., 4.], [0., d - 6.]);
                    let front = d - 3.;
                    m.carcass(b, [4., h], [0., front], 0);
                    let a = [b[0] + BOARD, b[1] - BOARD];
                    m.block("shelf", a, [30., 31.], [0.25, front]);
                    m.fronts([a[0] - 0.4, a[1] + 0.4], [4.75, 30.], front - BOARD, "D7x2 Dx2 Dx2");
                    m.shelves(a, [42., h - BOARD], [0.25, 12.], 2);
                    m.block("shelf", a, [42., 42.75], [0.25, 12.]);
                    // The open doors lie flat with racks facing the room.
                    for door in [[x[0], b[0] - 0.1], [b[1] + 0.1, x[1]]] {
                        m.block("door", door, [4., h], [front - 1., front]);
                        let r = [door[0] + 2., door[1] - 2.];
                        for y in [10., 26., 42., 58.] {
                            m.block("shelf", r, [y, y + 0.6], [front, d]);
                            m.block("shelf", r, [y + 0.6, y + 3.], [d - 0.4, d]);
                            for x in [[r[0], r[0] + 0.5], [r[1] - 0.5, r[1]]] {
                                m.block("shelf", x, [y + 0.6, y + 3.], [front, d - 0.4]);
                            }
                        }
                        m.rect(door[0], door[1], front - 1., d);
                    }
                    m.rect(b[0], b[1], 0., front);
                }
                "wire-commercial" | "wire-wide" | "wire-cart" => {
                    let cart = id == "wire-cart";
                    let n = if cart { 3 } else { 5 };
                    let base = if cart { 4. } else { 0. };
                    for c in [x[0] + 0.5, x[1] - 0.5] {
                        for z in [0.5, d - 0.5] {
                            m.cone("frame", [c, base, z], [c, h, z], [0.5, 0.5], 10);
                            if cart {
                                m.caster(c.clamp(x[0] + 0.9, x[1] - 0.9), z.clamp(1.6, d - 1.6), base);
                            }
                            m.disc(c, z, 0.5, true);
                        }
                    }
                    for i in 0..n {
                        let y = 6. + (h - 7.) * i as f64 / (n - 1) as f64;
                        m.wire_shelf([x[0] + 0.5, x[1] - 0.5], y, [0.4, d - 0.4], 1.2);
                    }
                    for i in 1..6 {
                        m.line(x[0] + w * i as f64 / 6., 0.5, x[0] + w * i as f64 / 6., d - 0.5);
                    }
                }
                "produce-stand" => {
                    for a in [x[0], x[1] - 1.5] {
                        m.block("body", [a, a + 1.5], [0., h], [0., 1.5]);
                        m.block("body", [a, a + 1.5], [0., 14.], [d - 1.5, d]);
                        m.profile("body", &[[1.5, h - 4.], [d, 12.5], [d, 14.], [1.5, h - 2.5]], [a, a + 1.5]);
                        m.block("body", [a, a + 1.5], [3., 4.5], [1.5, d - 1.5]);
                    }
                    let i = [x[0] + 1.5, x[1] - 1.5];
                    for (y, z) in [(5., [3., d - 0.5]), (18., [1.5, d - 5.]), (31., [0.5, d - 9.])] {
                        m.crate_box([i[0], -0.3], [y, y + 6.], z);
                        m.crate_box([0.3, i[1]], [y, y + 6.], z);
                        m.block("shelf", i, [y - 0.6, y], [z[0], z[1]]);
                        m.line(i[0], z[1], i[1], z[1]);
                    }
                    m.block("body", i, [h - 5., h], [0., 0.8]);
                }
                "bulk-bins" => {
                    m.carcass(x, [0., h], [0., d], 0);
                    let a = [x[0] + BOARD, x[1] - BOARD];
                    for i in 0..3 {
                        let y = BOARD + 14. * i as f64;
                        m.block("shelf", a, [y + 13.25, y + 14.], [0.25, d - 0.2]);
                        for j in 0..2 {
                            let s = (a[1] - a[0]) / 2.;
                            let b = [a[0] + s * j as f64 + 0.3, a[0] + s * (j + 1) as f64 - 0.3];
                            let ring = [[2., y], [d - 4., y], [d - 0.4, y + 9.], [d - 2., y + 12.], [2., y + 12.]];
                            m.profile("glass", &ring, b);
                            m.block("hardware", [(b[0] + b[1]) / 2. - 1.5, (b[0] + b[1]) / 2. + 1.5], [y + 10.6, y + 11.2], [d - 1.6, d - 0.2]);
                        }
                    }
                    m.shelves(a, [42.75, h - BOARD], [0.25, d - 0.4], 0);
                    m.line(0., 0., 0., d);
                }
                _ => {
                    m.counter(x, d, h - 1.5);
                    let i = [x[0] + 0.5, x[1] - 0.5];
                    m.block("body", [i[0], i[1]], [0., 3.], [1., d - 3.]);
                    m.carcass(i, [3., h - 1.5], [0., d - 1.5], 0);
                    let mid = (h + 1.5) / 2.;
                    m.door(i, [3., mid], d - 1.5, Style::Louver, Hand::Center);
                    m.door(i, [mid, h - 1.5], d - 1.5, Style::Louver, Hand::Center);
                }
            }
        });
    }

    let small = "Pantry/Fittings";
    kit.one(small, ("pantry-steps", "Tiered Spice Riser, Three Steps"), [18., 6., 10.], MAPLE, Place::Free, 0., "spice,riser,steps,shelf", |m, x, h, d| {
        for i in 0..3 {
            let z = d * (2 - i) as f64 / 3.;
            let y = h * (i + 1) as f64 / 3.;
            m.block("shelf", x, [y - 0.5, y], [z, z + d / 3.]);
            m.block("shelf", x, [y - h / 3., y - 0.5], [z + d / 3. - 0.5, z + d / 3.]);
            m.line(x[0], z, x[1], z);
        }
        m.rect(x[0], x[1], 0., d);
    });
    kit.one(small, ("pantry-door-rack", "Over-Door Pantry Rack"), [18., 72., 5.], CHROME_WIRE, Place::Wall(6.), 0., "door,rack,spice,wire", |m, x, h, d| {
        for c in [x[0] + 0.3, x[1] - 0.3] {
            m.cone("frame", [c, 0., 0.3], [c, h, 0.3], [0.3, 0.3], 8);
        }
        for i in 0..6 {
            let y = 1. + 11.6 * i as f64;
            m.wire_basket([x[0] + 0.1, x[1] - 0.1], [y, y + 3.4], [0.2, d - 0.1]);
            for k in 1..6 {
                let z = d * k as f64 / 6.;
                m.cone("wire", [x[0] + 0.1, y + 0.1, z], [x[1] - 0.1, y + 0.1, z], [0.08, 0.08], 4);
            }
        }
        m.rect(x[0], x[1], 0., d);
        m.line(x[0], d - 0.4, x[1], d - 0.4);
    });
    kit.one(small, ("pantry-turntable", "Two-Tier Pantry Turntable"), [16., 10., 16.], OAK, Place::Free, 0., "lazy susan,turntable,spice", |m, _, h, d| {
        let c = d / 2.;
        m.cone("frame", [0., 0., c], [0., 0.8, c], [4., 4.], 24);
        for (y, r) in [(0.8, 8.), (h - 1.4, 6.)] {
            m.cone("shelf", [0., y, c], [0., y + 0.6, c], [r, r], 32);
            let ring: Vec<_> = arc([0., c], [r - 0.15, r - 0.15], [0., 360.], 32).iter().map(|&[x, z]| [x, y + 1.25, z]).collect();
            m.path("frame", &ring, 0.15);
            m.disc(0., c, r, true);
        }
        m.cone("frame", [0., 1.4, c], [0., h - 1.4, c], [0.5, 0.5], 12);
    });
}

// ---------------------------------------------------------------------------
// Wall shelves

const LEDGE_BLACK: Theme = &[("body", "cabinet-black"), ("shelf", "cabinet-black")];

fn wall_shelf_models(kit: &mut Kit) {
    // Single and stacked shelves on visible or hidden supports.
    for (id, name, w, h, d, theme, support, tiers, words) in [
        ("float-24", "Floating Shelf, 24\" Wide", 24., 2.25, 10., OAK, "none", 1, "floating,hidden bracket"),
        ("float-36", "Floating Shelf, 36\" Wide", 36., 2.25, 10., OAK, "none", 1, "floating,hidden bracket"),
        ("float-48", "Chunky Floating Shelf, 48\" Wide", 48., 4., 11., WALNUT, "none", 1, "floating,thick,mantel"),
        ("float-60", "Chunky Floating Shelf, 60\" Wide", 60., 4., 12., PINE, "none", 1, "floating,thick,mantel"),
        ("iron-36", "Shelf on Iron Angle Brackets, 36\" Wide", 36., 10., 10., IRON_OAK, "angle", 1, "iron,industrial,bracket"),
        ("iron-60", "Shelf on Iron Angle Brackets, 60\" Wide", 60., 10., 12., IRON_OAK, "angle", 1, "iron,industrial,bracket"),
        ("iron-triple", "Three Shelves on Iron Brackets", 48., 40., 10., IRON_OAK, "angle", 3, "iron,industrial,bracket,set"),
        ("corbel-36", "Shelf on Carved Corbels, 36\" Wide", 36., 11., 10., WHITE, "corbel", 1, "corbel,traditional"),
        ("corbel-54", "Shelf on Carved Corbels, 54\" Wide", 54., 11., 11., WHITE, "corbel", 1, "corbel,traditional"),
        ("corbel-double", "Two Shelves on Carved Corbels", 42., 28., 10., CREAM, "corbel", 2, "corbel,traditional,set"),
        ("pipe-36", "Pipe Shelf, Two Tiers", 36., 24., 10., PIPE, "pipe", 2, "pipe,industrial"),
        ("pipe-60", "Wide Pipe Shelf, Three Tiers", 60., 42., 11., PIPE, "pipe", 3, "pipe,industrial"),
        ("pipe-tall", "Tall Pipe Shelves, Five Tiers", 36., 72., 11., PIPE, "pipe", 5, "pipe,industrial,library"),
        ("brass-glass", "Glass Shelf on Brass Rails", 30., 5., 6., BRASS_GLASS, "gallery", 1, "glass,brass,gallery"),
        ("brass-triple", "Three Glass Shelves on Brass Rails", 30., 30., 6., BRASS_GLASS, "gallery", 3, "glass,brass,gallery,set"),
        ("cable", "Cable-Hung Shelves, Three Tiers", 30., 48., 9., WALNUT, "cable", 3, "cable,rope,hanging"),
        ("rope", "Rope-Hung Shelf", 28., 20., 8., PINE, "cable", 1, "rope,hanging,swing"),
        ("track-48", "Track Shelving, Four Tiers", 48., 60., 12., STEEL, "track", 4, "track,standard,adjustable"),
        ("track-72", "Wide Track Shelving, Five Tiers", 72., 72., 12., STEEL, "track", 5, "track,standard,adjustable"),
        ("track-oak", "Oak Track Shelving, Three Tiers", 60., 42., 10., OAK, "track", 3, "track,standard,adjustable,mid-century"),
    ] {
        let elevation = if h > 55. { 14. } else if h > 20. { 40. } else { 54. };
        kit.one("Wall Shelves/Bracketed", (&format!("shelf-{id}"), name), [w, h, d], theme, Place::Wall(elevation), if tiers == 1 { h } else { 0. }, &format!("shelf,wall,display,storage,{words}"), |m, x, h, d| {
            m.rect(x[0], x[1], 0., d);
            let n = if w > 50. { 3 } else { 2 };
            let inset = if w > 40. { 7. } else { 4. };
            let supports: Vec<f64> = (0..n)
                .map(|i| x[0] + inset + (w - 2. * inset) * i as f64 / (n - 1) as f64)
                .collect();
            for &c in &supports {
                if support != "none" {
                    m.line(c, 0., c, d - 1.);
                }
            }
            let board = 1.25;
            // Highest first. The lowest leaves space for its brackets.
            let reach = match support {
                "angle" | "corbel" => h.min(12.) - board,
                "track" => 4.,
                "pipe" => 5.,
                _ => 0.,
            };
            let level = |i: usize| {
                if tiers == 1 {
                    return h;
                }
                h - (h - reach - board) * i as f64 / (tiers - 1) as f64
            };
            match support {
                "none" => {
                    let e = 0.15;
                    m.block("shelf", [x[0] + e, x[1] - e], [0., 0.15], [0., d - e]);
                    m.block("shelf", x, [0.15, h - 0.15], [0., d]);
                    m.block("shelf", [x[0] + e, x[1] - e], [h - 0.15, h], [0., d - e]);
                    m.line(x[0], d - 1., x[1], d - 1.);
                }
                "angle" | "corbel" => {
                    for i in 0..tiers {
                        let y = level(i);
                        m.block("shelf", x, [y - board, y], [0., d]);
                        for &c in &supports {
                            if support == "angle" {
                                m.angle_bracket("frame", c, y - board, reach, d - 1.);
                            } else {
                                m.corbel("body", c, 2.5, y - board, reach, d - 1.5);
                            }
                        }
                    }
                }
                "pipe" => {
                    let z = d - 1.5;
                    for &c in &supports {
                        m.cone("frame", [c, 0., z], [c, h, z], [0.55, 0.55], 10);
                        for i in 0..tiers {
                            let y = level(i) - board - 1.;
                            m.cone("frame", [c, y, 0.4], [c, y, z], [0.5, 0.5], 10);
                            m.cone("frame", [c, y, 0.], [c, y, 0.4], [1.6, 1.6], 14);
                            m.cone("frame", [c, y - 0.9, z], [c, y + 0.9, z], [0.8, 0.8], 10);
                        }
                        m.disc(c, z, 0.55, false);
                    }
                    for i in 0..tiers {
                        let y = level(i) - if i == 0 { 0.4 } else { 0. };
                        m.block("shelf", x, [y - board, y], [0., d]);
                    }
                }
                "gallery" => {
                    for i in 0..tiers {
                        let y = if tiers == 1 { 0.6 } else { 0.6 + (h - 5.) * i as f64 / (tiers - 1) as f64 };
                        m.block("shelf", x, [y, y + 0.4], [0., d]);
                        for y in [y - 0.3, y + 3.] {
                            m.cone("frame", [x[0], y, d - 0.3], [x[1], y, d - 0.3], [0.3, 0.3], 8);
                        }
                        for c in [x[0] + 0.6, x[1] - 0.6] {
                            m.cone("frame", [c, y - 0.3, 0.], [c, y - 0.3, d - 0.3], [0.3, 0.3], 8);
                            m.cone("frame", [c, y - 0.3, d - 0.3], [c, y + 3., d - 0.3], [0.25, 0.25], 8);
                            m.block("frame", [c - 0.5, c + 0.5], [y - 0.6, y + 4.4], [0., 0.3]);
                        }
                    }
                }
                "cable" => {
                    let gap = if tiers == 1 { 0. } else { 14. };
                    for i in 0..tiers {
                        let y = gap * i as f64;
                        m.block("shelf", x, [y, y + 1.], [0., d]);
                    }
                    let top = gap * (tiers - 1) as f64 + 1.;
                    for c in [x[0] + 2., x[1] - 2.] {
                        for z in [1., d - 1.] {
                            if top > 1. {
                                m.cone("wire", [c, 1., z], [c, top, z], [0.15, 0.15], 6);
                            }
                            m.cone("wire", [c, top, z], [c, h - 1., 0.7], [0.15, 0.15], 6);
                        }
                        m.block("hardware", [c - 0.8, c + 0.8], [h - 1.8, h], [0., 1.]);
                    }
                }
                _ => {
                    for &c in &supports {
                        m.block("frame", [c - 0.5, c + 0.5], [0., h], [0., 0.5]);
                        for i in 0..tiers {
                            let y = level(i) - 1.2 - 0.8;
                            m.profile("frame", &[[0.5, y - 2.5], [d - 1., y - 0.7], [d - 1., y], [0.5, y]], [c - 0.2, c + 0.2]);
                        }
                    }
                    for i in 0..tiers {
                        let y = level(i) - 1.2;
                        m.block("shelf", x, [y - 0.8, y], [0.6, d]);
                    }
                }
            }
        });
    }

    let folder = "Wall Shelves/Display";
    for (id, name, size, theme, words) in [
        ("ledge", "Picture Ledge, 48\" Wide", [48., 4., 4.5], WHITE, "picture,ledge,art"),
        ("ledge-set", "Three Picture Ledges", [42., 36., 4.5], LEDGE_BLACK, "picture,ledge,art,books,nursery"),
        ("cube", "Floating Cube Shelf", [14., 14., 8.], WHITE, "cube,box"),
        ("cubes-stagger", "Staggered Cube Shelves", [44., 30., 8.], WALNUT, "cube,box,stagger"),
        ("cubes-nested", "Interlocking Cube Shelves", [34., 34., 8.], OAK, "cube,box,nested"),
        ("hex", "Honeycomb Shelf Cluster", [49., 34., 6.], PINE, "hexagon,honeycomb,geometric"),
        ("hex-single", "Hexagon Shelf", [18., 15.6, 6.], WALNUT, "hexagon,geometric"),
        ("arch", "Arched Wall Niche Shelf", [20., 40., 7.], CREAM, "arch,niche"),
        ("round", "Round Shelf with Glass", [28., 28., 6.], BRASS_GLASS, "circle,round,glass"),
        ("ladder", "Zigzag Wall Shelf", [40., 40., 8.], GRAY, "zigzag,modern"),
        ("house", "House-Shaped Shadow Box", [18., 26., 5.], BLUE, "house,nursery,kids,shadow box"),
        ("corner-round", "Rounded Corner Shelves, Set of Three", [12., 30., 12.], WHITE, "corner,rounded,set"),
        ("corner-zig", "Zigzag Corner Shelf, Five Tiers", [14., 48., 14.], OAK, "corner,zigzag"),
        ("plate-rail", "Plate Rail with Cup Hooks", [48., 9., 6.], CREAM, "plate,rail,hooks,kitchen"),
        ("waterfall", "Stepped Waterfall Shelf", [36., 30., 9.], ESPRESSO, "waterfall,stepped,asymmetric"),
        ("desk", "Floating Desk Shelf with Drawer", [42., 7., 18.], OAK, "desk,floating,office,console"),
        ("spice-ledge", "Spice Ledge with Rail, Two Tiers", [24., 14., 4.], BRASS_OAK, "spice,kitchen,rail"),
        ("paper", "Bathroom Shelf with Towel Bar", [24., 12., 9.], WHITE, "bathroom,towel,bar"),
    ] {
        let place = Place::Wall(if id == "desk" { 23. } else if size[1] > 35. { 36. } else { 50. });
        let support = if matches!(id, "desk" | "paper" | "cube") { size[1] } else { 0. };
        kit.one(folder, (&format!("shelf-{id}"), name), size, theme, place, support, &format!("shelf,wall,display,{words}"), |m, x, h, d| {
            let t = 0.75;
            let w = x[1] - x[0];
            let boxed = |m: &mut Solid, x: [f64; 2], y: [f64; 2], d: f64| {
                m.block("shelf", x, [y[0], y[0] + t], [0., d]);
                m.block("shelf", x, [y[1] - t, y[1]], [0., d]);
                m.block("shelf", [x[0], x[0] + t], [y[0] + t, y[1] - t], [0., d]);
                m.block("shelf", [x[1] - t, x[1]], [y[0] + t, y[1] - t], [0., d]);
            };
            // Regular outlines become boards between consecutive points.
            let boards = |m: &mut Solid, outer: &[[f64; 2]], inner: &[[f64; 2]]| {
                let n = outer.len();
                for i in 0..n {
                    let j = (i + 1) % n;
                    m.facing("shelf", &[outer[i], outer[j], inner[j], inner[i]], [0., d]);
                }
            };
            let hexagon = |c: [f64; 2], r: f64| -> Vec<[f64; 2]> {
                let mut ring = arc(c, [r, r], [0., 360.], 6);
                ring.pop();
                ring
            };
            if !id.starts_with("corner") {
                m.rect(x[0], x[1], 0., d);
            }
            match id {
                "ledge" | "ledge-set" => {
                    let rows = if id == "ledge" { 1 } else { 3 };
                    for i in 0..rows {
                        let y = (h - 4.) * i as f64 / 2f64.max(rows as f64 - 1.);
                        m.block("shelf", x, [y, y + t], [0., d]);
                        m.block("shelf", x, [y + t, y + 4.], [0., 0.5]);
                        m.block("shelf", x, [y + t, y + 1.75], [d - 0.6, d]);
                    }
                    m.line(x[0], d - 0.6, x[1], d - 0.6);
                    m.line(x[0], 0.5, x[1], 0.5);
                }
                "cube" => {
                    boxed(m, x, [0., h], d);
                    m.rect(x[0] + t, x[1] - t, 0., d);
                }
                "cubes-stagger" => {
                    for (a, y) in [(x[0], 16.), (x[0] + 15., 8.), (x[0] + 30., 0.)] {
                        boxed(m, [a, a + 14.], [y, y + 14.], d);
                        m.rect(a, a + 14., 0., d);
                    }
                }
                "cubes-nested" => {
                    boxed(m, [x[0], x[0] + 20.], [14., h], d);
                    boxed(m, [x[1] - 20., x[1]], [0., 20.], d - 0.1);
                    m.line(x[0] + 14., 0., x[0] + 14., d);
                    m.line(x[0] + 20., 0., x[0] + 20., d);
                }
                "hex" => {
                    let r = w / 5.;
                    let high = r * 3f64.sqrt() / 2.;
                    for (i, j) in [(0, 1), (0, 3), (1, 2), (2, 1), (2, 3)] {
                        let c = [x[0] + r + 1.5 * r * i as f64, high * j as f64];
                        boards(m, &hexagon(c, r), &hexagon(c, r - t));
                    }
                }
                "hex-single" => {
                    let r = w / 2.;
                    let c = [0., h / 2.];
                    boards(m, &hexagon(c, r), &hexagon(c, r - t));
                    m.block("shelf", [x[0] + 1., x[1] - 1.], [h / 2. - 0.3, h / 2. + 0.3], [0., d - 0.3]);
                }
                "arch" => {
                    let r = w / 2.;
                    let line = |r: f64, y: f64| {
                        let mut ring = vec![[r, y]];
                        ring.extend(arc([0., h - w / 2.], [r, r], [0., 180.], 18));
                        ring.push([-r, y]);
                        ring
                    };
                    boards(m, &line(r, 0.), &line(r - t, t));
                    m.facing("body", &line(r - t, t), [0., 0.25]);
                    for y in [13., 26.] {
                        m.block("shelf", [x[0] + t, x[1] - t], [y, y + t], [0.25, d - 0.3]);
                    }
                }
                "round" => {
                    let c = [0., h / 2.];
                    let ring = |r: f64| {
                        let mut ring = arc(c, [r, r], [0., 360.], 36);
                        ring.pop();
                        ring
                    };
                    let (outer, inner) = (ring(w / 2.), ring(w / 2. - 0.6));
                    for i in 0..36 {
                        let j = (i + 1) % 36;
                        m.facing("frame", &[outer[i], outer[j], inner[j], inner[i]], [0., d]);
                    }
                    for y in [7., 14., 21.] {
                        let half = ((w / 2. - 0.6).powi(2) - (y - h / 2.).powi(2)).sqrt() - 0.1;
                        m.block("shelf", across(half * 2.), [y - 0.2, y + 0.2], [0., d - 0.3]);
                    }
                }
                "ladder" => {
                    let n = 5;
                    for i in 0..n {
                        let y = (h - t) * i as f64 / (n - 1) as f64;
                        m.block("shelf", x, [y, y + t], [0., d]);
                        if i + 1 < n {
                            let next = (h - t) * (i + 1) as f64 / (n - 1) as f64;
                            let c = if i % 2 == 0 { [x[0] + 8., x[0] + 8.75] } else { [x[1] - 8.75, x[1] - 8.] };
                            m.block("shelf", c, [y + t, next], [0., d]);
                        }
                    }
                    m.line(x[0] + 8., 0., x[0] + 8., d);
                    m.line(x[1] - 8., 0., x[1] - 8., d);
                }
                "house" => {
                    let eave = 17.;
                    let outer = [[x[0], 0.], [x[1], 0.], [x[1], eave], [0., h], [x[0], eave]];
                    let i = [x[0] + t, x[1] - t];
                    let inner = [[i[0], t], [i[1], t], [i[1], eave - 0.3], [0., h - 1.05], [i[0], eave - 0.3]];
                    boards(m, &outer, &inner);
                    m.facing("body", &inner, [0., 0.25]);
                    m.block("shelf", i, [8.5, 9.1], [0.25, d - 0.2]);
                    m.block("shelf", i, [eave - 0.6, eave - 0.1], [0.25, d - 0.2]);
                    m.block("shelf", [-0.3, 0.3], [9.1, eave - 0.6], [0.25, d - 0.2]);
                    m.line(0., 0., 0., d);
                }
                "corner-round" => {
                    let ring = quarter(w, d, 0.);
                    for y in [0., 14.5, h - 1.] {
                        m.plate("shelf", &ring, [y, y + 1.]);
                    }
                    m.polygon(&ring, true);
                }
                "corner-zig" => {
                    let n = 5;
                    let ring = quarter(w, d, 0.);
                    for i in 0..n {
                        let y = (h - t) * i as f64 / (n - 1) as f64;
                        m.plate("shelf", &ring, [y, y + t]);
                        if i + 1 < n {
                            let y = [y + t, (h - t) * (i + 1) as f64 / (n - 1) as f64];
                            if i % 2 == 0 {
                                m.block("shelf", [x[0], x[0] + t], y, [0., d * 0.7]);
                            } else {
                                m.block("shelf", [x[0], x[0] + w * 0.7], y, [0., t]);
                            }
                        }
                    }
                    m.polygon(&ring, true);
                    m.line(x[0], 0.75, x[1], 0.75);
                }
                "plate-rail" => {
                    m.block("body", x, [0., h - 1.], [0., t]);
                    m.block("shelf", x, [h - 1., h - 0.04], [0., d]);
                    m.block("body", x, [h - 2., h - 1.], [t, 2.]);
                    m.block("shelf", [x[0] + 1., x[1] - 1.], [h - 0.04, h], [d - 2., d - 1.6]);
                    for i in 0..8 {
                        let c = x[0] + 3. + 6. * i as f64;
                        m.path("hardware", &[[c, 3.4, t], [c, 2.4, 2.2], [c, 3.4, 3.]], 0.2);
                        m.disc(c, 2.6, 0.4, false);
                    }
                    for c in [x[0] + 1.5, 0., x[1] - 1.5] {
                        m.corbel("body", c, 1.4, h - 2., 5., 4.);
                    }
                }
                "waterfall" => {
                    let s = w / 3.;
                    for i in 0..3 {
                        let a = x[0] + s * i as f64;
                        let y = 10. * (2 - i) as f64;
                        m.block("shelf", [a, a + s], [y + 10. - 1., y + 10.], [0., d]);
                        let lo = if i == 2 { 0. } else { y - 1. };
                        m.block("shelf", [a + s - 1., a + s], [lo, y + 9.], [0., d]);
                        m.line(a + s, 0., a + s, d);
                    }
                    m.block("shelf", [x[0], x[0] + 1.], [10., 29.], [0., d]);
                    m.block("shelf", [x[0] + 1., x[0] + s - 1.], [19., 20.], [0., d]);
                }
                "desk" => {
                    m.block("top", x, [h - 1.25, h], [0., d]);
                    m.carcass([x[0] + 0.5, x[1] - 0.5], [0., h - 1.25], [0., d - 1.5], 0);
                    m.block("body", [-0.4, 0.4], [t, h - 2.], [0.25, d - 1.5]);
                    m.style = Style::Slab;
                    m.drawer([x[0] + 0.5, 0.], [0., h - 1.25], d - 1.5);
                    m.line(0., 0., 0., d - 1.5);
                    m.line(x[0], d - 1.5, x[1], d - 1.5);
                }
                "spice-ledge" => {
                    m.block("body", x, [0., h], [0., 0.6]);
                    for y in [0., 7.] {
                        m.block("shelf", x, [y, y + 0.6], [0.6, d]);
                        m.cone("frame", [x[0] + 0.3, y + 2.4, d - 0.3], [x[1] - 0.3, y + 2.4, d - 0.3], [0.2, 0.2], 8);
                        for c in [x[0] + 0.5, x[1] - 0.5] {
                            m.cone("frame", [c, y + 0.6, d - 0.3], [c, y + 2.6, d - 0.3], [0.2, 0.2], 8);
                        }
                    }
                    m.line(x[0], d - 0.4, x[1], d - 0.4);
                }
                _ => {
                    m.block("shelf", x, [h - t, h], [0., d]);
                    m.block("body", x, [h - 3., h - t], [0., t]);
                    for x in [[x[0], x[0] + t], [x[1] - t, x[1]]] {
                        let mut ring = vec![[t, h - t], [d - 0.5, h - t]];
                        ring.extend(arc([t, h - t], [d - 0.5 - t, h - t], [0., -90.], 10).into_iter().skip(1));
                        m.profile("body", &ring, x);
                    }
                    m.cone("rod", [x[0] + t, 4., 4.], [x[1] - t, 4., 4.], [0.4, 0.4], 12);
                    m.line(x[0], 4., x[1], 4.);
                }
            }
        });
    }
}

const BRASS_OAK: Theme = &[("frame", "metal-brass"), ("body", "wood-oak"), ("shelf", "wood-oak")];

// ---------------------------------------------------------------------------
// Bookcases and built-ins

fn bookcase_models(kit: &mut Kit) {
    let folder = "Shelving/Bookcases";
    for (id, name, size, theme, shape, words) in [
        ("plain-low", "Low Open Bookcase", [36., 36., 12.], WHITE, "plain:2", "low"),
        ("plain-tall", "Tall Open Bookcase", [36., 84., 12.], OAK, "plain:5", "tall"),
        ("plain-narrow", "Narrow Bookcase", [18., 72., 12.], WALNUT, "plain:5", "narrow"),
        ("crown", "Crowned Bookcase with Beadboard", [40., 84., 14.], CREAM, "crown:4", "traditional,crown"),
        ("arched", "Arched-Top Bookcase", [36., 84., 13.], CHERRY, "arch:4", "arched,traditional"),
        ("doors", "Bookcase with Lower Doors", [36., 84., 15.], NAVY, "base:4", "doors"),
        ("drawers", "Bookcase with Lower Drawers", [36., 80., 15.], SAGE, "drawer:4", "drawers"),
        ("glass", "Glass-Door Library Bookcase", [40., 84., 15.], ESPRESSO, "glass:4", "glass,library"),
        ("barrister", "Barrister Bookcase, Four Sections", [34., 62., 14.], CHERRY, "barrister:4", "lawyer,glass,stacking"),
        ("ladder", "Leaning Ladder Shelf", [26., 72., 18.], WALNUT, "ladder:5", "leaning"),
        ("etagere", "Metal and Glass Etagere", [30., 72., 14.], BRASS_GLASS, "etagere:5", "glass,brass"),
        ("industrial", "Industrial Shelf with X Braces", [42., 72., 14.], IRON_OAK, "etagere:4", "industrial,iron"),
        ("cube-four", "Cube Organizer, Four Cubes", [30., 30., 15.], WHITE, "cube:2x2", "cube,square"),
        ("cube-eight", "Cube Organizer, Eight Cubes", [30., 58., 15.], OAK, "cube:2x4", "cube,square"),
        ("cube-sixteen", "Cube Organizer, Sixteen Cubes", [58., 58., 15.], WHITE, "cube:4x4", "cube,square,divider"),
        ("cube-bins", "Cube Organizer with Fabric Bins", [44., 44., 15.], GRAY, "bins:3x3", "cube,bins,toys"),
        ("stagger", "Staggered Shelf Room Divider", [48., 72., 13.], WALNUT, "stagger:5", "asymmetric,modern,divider"),
        ("step", "Stair-Step Bookcase", [54., 54., 13.], WHITE, "step:4", "step,stair,cubes,under stairs"),
        ("corner", "L-Shaped Corner Bookcase", [32., 72., 32.], WHITE, "corner:4", "corner,l-shaped"),
        ("corner-round", "Quarter-Round Corner Shelf", [20., 72., 20.], OAK, "quarter:5", "corner,rounded"),
        ("kids", "Children's Front-Facing Book Rack", [30., 32., 14.], MAPLE, "kids:4", "kids,nursery,display"),
        ("revolving", "Revolving Bookcase", [20., 40., 20.], ESPRESSO, "revolve:3", "revolving,rotating,library"),
        ("magazine", "Slanted Magazine Rack", [32., 64., 15.], WALNUT, "magazine:4", "magazine,display,library"),
        ("tree", "Branching Tree Bookcase", [34., 66., 10.], PINE, "tree:5", "tree,modern"),
    ] {
        let free = matches!(id, "revolving" | "cube-sixteen" | "stagger");
        let (shape, count) = shape.split_once(':').unwrap();
        let place = if free { Place::Free } else { Place::Floor };
        let support = if size[1] <= 40. && id != "kids" { size[1] } else { 0. };
        kit.one(folder, (&format!("bookcase-{id}"), name), size, theme, place, support, &format!("bookcase,bookshelf,books,shelving,{words}"), |m, x, h, d| {
            m.style = Style::Shaker;
            m.pull = Pull::Knob;
            let n: usize = count.split('x').next().unwrap().parse().unwrap();
            let w = x[1] - x[0];
            let a = [x[0] + BOARD, x[1] - BOARD];
            if !matches!(shape, "corner" | "quarter" | "revolve") {
                m.rect(x[0], x[1], 0., d);
            }
            match shape {
                "plain" => {
                    m.carcass(x, [3., h], [0., d], n);
                    m.block("body", [x[0], x[1]], [0., 3.], [0., d - 0.5]);
                    m.line(x[0], 0.5, x[1], 0.5);
                }
                "crown" | "arch" | "glass" => {
                    let i = [x[0] + 1.5, x[1] - 1.5];
                    m.cornice(x, d, h - 3.);
                    m.block("body", [x[0] + 0.5, x[1] - 0.5], [0., 4.], [0., d - 0.5]);
                    let front = d - 2.25;
                    m.carcass(i, [4., h - 3.], [0., front], n);
                    // Face frame
                    let y = [4., h - 3.];
                    if shape == "glass" {
                        m.pair(i, y, front, Style::Panes(2, 5));
                    } else {
                        for x in [[i[0], i[0] + 2.], [i[1] - 2., i[1]]] {
                            m.block("body", x, y, [front, front + BOARD]);
                        }
                        let k = [i[0] + 2., i[1] - 2.];
                        if shape == "arch" {
                            let rise = 7.;
                            let mut ring = vec![[k[0], y[1]], [k[1], y[1]]];
                            ring.extend(arc([0., y[1] - 2. - rise], [(k[1] - k[0]) / 2., rise], [0., 180.], 16));
                            m.facing("body", &ring, [front, front + BOARD]);
                        } else {
                            m.block("body", k, [y[1] - 3., y[1]], [front, front + BOARD]);
                            let c = (i[1] - i[0] - 1.5) / 12.;
                            for j in 0..12 {
                                let b = i[0] + BOARD + c * j as f64;
                                m.block("interior", [b + 0.08, b + c - 0.08], [4.75, h - 3.75], [0.25, 0.5]);
                            }
                        }
                    }
                    m.line(i[0], front, i[1], front);
                }
                "base" | "drawer" => {
                    m.cabinet(x, 30., d, if shape == "base" { "W" } else { "D D" }, 0);
                    m.block("top", x, [30., 31.], [0., d]);
                    m.carcass(x, [31., h], [0., 11.5], n);
                    m.line(x[0], 11.5, x[1], 11.5);
                }
                "barrister" => {
                    m.block("body", x, [0., 4.], [0., d]);
                    m.block("top", x, [h - 1.5, h], [0., d]);
                    let i = [x[0] + 0.5, x[1] - 0.5];
                    let step = (h - 5.5) / n as f64;
                    for j in 0..n {
                        let y = [4. + step * j as f64, 4. + step * (j + 1) as f64];
                        m.carcass(i, y, [0., d - 1.25], 0);
                        m.pull = Pull::None;
                        m.door(i, y, d - 1.25, Style::Panes(1, 1), Hand::Center);
                        for c in [-8., 8.] {
                            m.cone("hardware", [c, y[0] + 1.3, d - 0.5], [c, y[0] + 1.3, d + 0.1], [0.4, 0.5], 10);
                        }
                    }
                    m.line(x[0], d - 1.25, x[1], d - 1.25);
                }
                "ladder" => {
                    for a in [x[0], x[1] - 1.] {
                        m.profile("body", &[[0., h - 1.5], [0., h], [1.2, h], [d, 0.], [d - 2., 0.]], [a, a + 1.]);
                    }
                    for i in 0..n {
                        let y = 5. + 14. * i as f64;
                        let front = d - (d - 1.2) * y / h;
                        m.block("shelf", [x[0] + 1., x[1] - 1.], [y, y + 0.8], [0., front]);
                        m.block("shelf", [x[0] + 1., x[1] - 1.], [y + 0.8, y + 2.6], [0., 0.5]);
                        m.line(x[0] + 1., front, x[1] - 1., front);
                    }
                }
                "etagere" => {
                    for c in [x[0], x[1] - 1.] {
                        for z in [0., d - 1.] {
                            m.block("frame", [c, c + 1.], [0., h], [z, z + 1.]);
                        }
                        m.block("frame", [c, c + 1.], [h - 1., h], [1., d - 1.]);
                    }
                    for i in 0..n {
                        let y = 5. + (h - 7.) * i as f64 / (n - 1) as f64;
                        for z in [0., d - 1.] {
                            m.block("frame", [x[0] + 1., x[1] - 1.], [y, y + 1.], [z, z + 1.]);
                        }
                        if i + 1 < n {
                            for c in [x[0], x[1] - 1.] {
                                m.block("frame", [c, c + 1.], [y, y + 1.], [1., d - 1.]);
                            }
                        }
                        m.block("shelf", [x[0] + 0.2, x[1] - 0.2], [y + 1., y + 1.6], [0.2, d - 0.2]);
                    }
                    if id == "industrial" {
                        let e = [x[0] + 0.5, x[1] - 0.5];
                        for (p, q) in [(e[0], e[1]), (e[1], e[0])] {
                            m.rod("frame", [p, 6., 0.4], [q, h - 1., 0.4], 0.3);
                        }
                    }
                }
                "cube" | "bins" => {
                    let rows: usize = count.split('x').nth(1).unwrap().parse().unwrap();
                    m.carcass(x, [0., h], [0., d], 0);
                    m.grid(a, [BOARD, h - BOARD], [0.25, d - 0.02], [n, rows], BOARD);
                    let (cw, ch) = ((a[1] - a[0]) / n as f64, (h - 1.5) / rows as f64);
                    for i in 0..n {
                        for j in 0..rows {
                            if shape == "bins" && (i + j) % 2 == 0 {
                                let b = [a[0] + cw * i as f64 + 0.9, a[0] + cw * (i + 1) as f64 - 0.9];
                                let y = BOARD + ch * j as f64 + 0.4;
                                m.fabric_bin(b, [y, y + ch - 2.2], [1.5, d - 1.]);
                            }
                        }
                        if i > 0 {
                            m.line(a[0] + cw * i as f64, 0., a[0] + cw * i as f64, d);
                        }
                    }
                }
                "stagger" => {
                    m.block("body", x, [0., 1.5], [0., d]);
                    m.block("body", x, [h - 1.25, h], [0., d]);
                    for (i, c) in [[0., 0.62], [0.36, 1.], [0.12, 0.78], [0.3, 1.]].iter().enumerate() {
                        let y = 1.5 + (h - 2.75) * (i + 1) as f64 / n as f64;
                        m.block("shelf", [x[0] + w * c[0], x[0] + w * c[1]], [y - 0.5, y + 0.5], [0., d]);
                    }
                    let level = |i: usize| 1.5 + (h - 2.75) * i as f64 / n as f64;
                    for (c, lo, hi) in [(0., 0, 5), (0.36, 0, 2), (0.62, 1, 3), (0.3, 3, 4), (0.78, 3, 5), (1., 0, 5), (0.12, 2, 3)] {
                        let c = (x[0] + w * c).clamp(x[0] + 0.5, x[1] - 0.5);
                        let bottom = level(lo) + if lo == 0 { 0. } else { 0.5 };
                        let top = level(hi) - if hi == 5 { 0. } else { 0.5 };
                        m.block("body", [c - 0.5, c + 0.5], [bottom, top], [0.05, d - 0.05]);
                        m.line(c, 0., c, d);
                    }
                }
                "step" => {
                    let s = w / n as f64;
                    let v = h / n as f64;
                    for i in 0..n {
                        let a = x[0] + s * i as f64;
                        let up = n - i;
                        for j in 0..up {
                            let y = v * j as f64;
                            m.block("shelf", [a, a + s], [y + v - BOARD, y + v], [0., d]);
                            m.block("body", [a, a + BOARD], [y, y + v - BOARD], [0., d]);
                            m.block("body", [a + BOARD, a + s - 0.4], [y, y + v - BOARD], [0., 0.25]);
                            if j + 1 == up || i + 1 == n {
                                m.block("body", [a + s - 0.4, a + s], [y, y + v - BOARD], [0., d]);
                            }
                        }
                        m.line(a + s, 0., a + s, d);
                    }
                }
                "corner" => {
                    let leg = 12.;
                    let ring = corner_outline(w, d, leg);
                    m.plate("body", &corner_outline(w, d, leg - 0.5), [0., 3.]);
                    for i in 0..=n + 1 {
                        let y = 3. + (h - 3.75) * i as f64 / (n + 1) as f64;
                        m.plate("shelf", &ring, [y, y + BOARD]);
                        if i <= n {
                            let y = [y + BOARD, 3. + (h - 3.75) * (i + 1) as f64 / (n + 1) as f64];
                            m.block("body", [x[0], x[1] - BOARD], y, [0., 0.25]);
                            m.block("body", [x[0], x[0] + 0.25], y, [0.25, d - BOARD]);
                            m.block("body", [x[1] - BOARD, x[1]], y, [0., leg]);
                            m.block("body", [x[0], x[0] + leg], y, [d - BOARD, d]);
                        }
                    }
                    m.polygon(&ring, true);
                }
                "quarter" => {
                    let ring = quarter(w, d, 0.);
                    for i in 0..=n {
                        let y = (h - 1.) * i as f64 / n as f64;
                        m.plate("shelf", &ring, [y, y + 1.]);
                        if i < n {
                            let y = [y + 1., (h - 1.) * (i + 1) as f64 / n as f64];
                            m.block("body", [x[0], x[0] + BOARD], y, [0., d - 0.5]);
                            m.block("body", [x[0] + BOARD, x[1] - 0.5], y, [0., BOARD]);
                        }
                    }
                    m.polygon(&ring, true);
                }
                "kids" | "magazine" => {
                    for b in [x[0], x[1] - BOARD] {
                        let ring = [[0., 0.], [d, 0.], [d, 8.], [d * 0.35, h], [0., h]];
                        m.profile("body", &ring, [b, b + BOARD]);
                    }
                    let step = (h - 6.) / n as f64;
                    for i in 0..n {
                        let y = 2. + step * i as f64;
                        // The sides narrow above their straight foot.
                        let edge = |y: f64| if y < 8. { d } else { d - d * 0.65 * (y - 8.) / (h - 8.) };
                        let front = edge(y + 3.) - 0.4;
                        let back = (front - 5.).max(0.3);
                        m.block("shelf", a, [y, y + 0.5], [back, front]);
                        m.block("shelf", a, [y + 0.5, y + 3.], [front - 0.5, front]);
                        let lean = (back - 2.2).max(0.1);
                        let top = y + step - 0.8;
                        m.profile("body", &[[back, y + 0.5], [back + 0.4, y + 0.5], [lean + 0.4, top], [lean, top]], a);
                        m.line(a[0], front, a[1], front);
                    }
                }
                "revolve" => {
                    let c = d / 2.;
                    m.cone("leg", [0., 0., c], [0., 1.5, c], [8.5, 8.], 28);
                    m.cone("leg", [0., 1.5, c], [0., 4., c], [2., 2.], 16);
                    let t = 0.8;
                    let ring = round_rect(x[0], x[1], 0., d, 1.5);
                    for i in 0..=n {
                        let y = 4. + (h - 4. - t) * i as f64 / n as f64;
                        m.plate("shelf", &ring, [y, y + t]);
                        if i < n {
                            let y = [y + t, 4. + (h - 4. - t) * (i + 1) as f64 / n as f64];
                            m.block("body", [-5., 5.], y, [c - 5., c + 5.]);
                            // A slatted guard holds the books on each side.
                            for turn in [0., 90., 180., 270.] {
                                m.within([0., 0., c], turn, |m| {
                                    for s in [-8.4, -6.2, -4.] {
                                        m.block("body", [s - 0.6, s + 0.6], y, [9.2, 9.7]);
                                    }
                                });
                            }
                        }
                    }
                    m.polygon(&ring, true);
                    m.rect(-5., 5., c - 5., c + 5.);
                }
                _ => {
                    m.block("body", [-9., 9.], [0., 1.5], [0., d]);
                    m.block("body", [-1., 1.], [1.5, h], [0., d - 0.5]);
                    for i in 0..n {
                        let s = if i % 2 == 0 { 1. } else { -1. };
                        let y = 12. + 11. * i as f64;
                        let end = s * (w / 2.);
                        let flat = [(s * 6f64).min(end), (s * 6f64).max(end)];
                        m.block("shelf", flat, [y, y + 0.9], [0., d]);
                        let mut arm = vec![[s, y - 6.], [s * 6., y], [s * 6., y + 0.9], [s, y - 4.8]];
                        if s < 0. {
                            arm.reverse();
                        }
                        m.facing("shelf", &arm, [0., d]);
                        m.line(s * 6., 0., s * 6., d);
                    }
                }
            }
        });
    }

    // Whole walls. Sections share a base height and a cornice.
    for (id, name, size, theme, words) in [
        ("library-96", "Library Wall with Base Cabinets, 96\" Wide", [96., 96., 18.], WHITE, "library,built-in,crown"),
        ("library-144", "Library Wall with Base Cabinets, 144\" Wide", [144., 96., 18.], NAVY, "library,built-in,crown"),
        ("library-ladder", "Library Wall with Rolling Ladder", [120., 96., 32.], WALNUT, "library,built-in,ladder"),
        ("media", "Media Wall with Side Bookcases", [132., 90., 20.], WHITE, "media,television,entertainment"),
        ("media-low", "Media Wall with Floating Shelves", [108., 84., 18.], OAK, "media,television,modern"),
        ("fireplace", "Fireplace Surround Bookcases", [156., 96., 16.], CREAM, "fireplace,alcove,built-in"),
        ("window", "Window Seat Between Bookcases", [120., 90., 20.], WHITE, "window seat,reading nook"),
        ("desk", "Built-In Desk Wall", [108., 90., 24.], SAGE, "desk,office,built-in"),
        ("door", "Bookcase Wall around a Doorway", [120., 100., 14.], GREEN, "doorway,library,built-in"),
        ("murphy", "Bookcase Wall with Reading Niche", [108., 90., 24.], BLUE, "niche,daybed,reading nook"),
    ] {
        let support = match id {
            "window" | "murphy" => 18.,
            _ => 0.,
        };
        kit.one("Shelving/Built-In Walls", (&format!("built-in-{id}"), name), size, theme, Place::Floor, support, &format!("bookcase,shelving,wall unit,{words}"), |m, x, h, d| {
            m.style = Style::Shaker;
            m.pull = Pull::Knob;
            let top = h - 3.;
            // One section with a cabinet below shallower shelves.
            let section = |m: &mut Solid, x: [f64; 2], d: f64, base: f64, face: &str, n: usize| {
                m.cabinet(x, base, d - 0.6, face, 0);
                m.block("top", x, [base, base + 1.25], [0., d]);
                m.carcass(x, [base + 1.25, top], [0., 11.], n);
                for x in [[x[0], x[0] + 1.5], [x[1] - 1.5, x[1]]] {
                    m.block("body", x, [base + 1.25, top], [11., 11.75]);
                }
                m.rect(x[0], x[1], 0., d);
                m.line(x[0], 11.75, x[1], 11.75);
            };
            match id {
                "library-96" | "library-144" | "library-ladder" => {
                    let deep = if id == "library-ladder" { 18. } else { d };
                    let n = ((x[1] - x[0]) / 32.).round() as usize;
                    let s = (x[1] - x[0]) / n as f64;
                    for i in 0..n {
                        let a = x[0] + s * i as f64;
                        let face = if i % 2 == 0 { "W" } else { "D D" };
                        section(m, [a, a + s], deep, 30., face, 4);
                    }
                    m.cornice(x, 13.25, top);
                    if id == "library-ladder" {
                        let y = top - 6.;
                        m.cone("hardware", [x[0], y, 13.4], [x[1], y, 13.4], [0.5, 0.5], 10);
                        for c in [x[0] + 1., 0., x[1] - 1.] {
                            m.rod("hardware", [c, y, 11.7], [c, y, 13.4], 0.4);
                        }
                        // The ladder leans on its rail and rolls on the floor.
                        for a in [14., 30.] {
                            let ring = [[d - 3., 0.], [d, 0.], [15.4, y + 4.], [14., y + 4.], [14., y]];
                            m.profile("leg", &ring, [a, a + 1.2]);
                        }
                        for k in 1..8 {
                            let t = 11. * k as f64;
                            let z = d - 1.5 - (d - 16.2) * t / (y + 4.);
                            m.block("leg", [15.2, 30.], [t, t + 1.], [z - 1.4, z + 1.4]);
                            m.line(15.2, z, 30., z);
                        }
                        m.rect(14., 31.2, 14., d);
                    }
                }
                "media" | "media-low" => {
                    let side = if id == "media" { 30. } else { 20. };
                    let i = [x[0] + side, x[1] - side];
                    let base = if id == "media" { 24. } else { 18. };
                    if id == "media" {
                        for x in [[x[0], i[0]], [i[1], x[1]]] {
                            section(m, x, d, base, "W", 4);
                        }
                        m.cornice(x, 13.25, top);
                        m.carcass(i, [top - 14., top], [0., 11.], 0);
                        m.upper = true;
                        m.fronts(i, [top - 14., top], 11., "Px3");
                        m.cabinet(i, base, d - 0.6, "Dx3", 0);
                    } else {
                        for x in [[x[0], i[0]], [i[1], x[1]]] {
                            m.block("body", x, [0., h], [0., 0.6]);
                            for y in [32., 46., 60., 74.] {
                                m.block("shelf", x, [y, y + 1.5], [0.6, 11.]);
                            }
                            m.rect(x[0], x[1], 0., 11.);
                        }
                        m.style = Style::Reeded;
                        m.pull = Pull::None;
                        m.cabinet(x, base, d - 0.6, "Dx4", 0);
                    }
                    let wide = if id == "media" { i } else { x };
                    m.block("top", wide, [base, base + 1.25], [0., d]);
                    m.rect(wide[0], wide[1], 0., d);
                    let y = [base + 1.25, if id == "media" { top - 14. } else { h }];
                    let n = 12;
                    for k in 0..n {
                        let s = (i[1] - i[0]) / n as f64;
                        let a = i[0] + s * k as f64;
                        m.block("interior", [a + 0.1, a + s - 0.1], y, [0.2, 1.]);
                    }
                    m.block("interior", i, y, [0., 0.2]);
                }
                "fireplace" => {
                    let side = 48.;
                    for x in [[x[0], x[0] + side], [x[1] - side, x[1]]] {
                        section(m, x, d, 30., "Rx4", 4);
                        m.cornice(x, 13.25, top);
                    }
                    // The bridge spans the owner's own mantel and chimney.
                    let i = [x[0] + side, x[1] - side];
                    m.block("shelf", i, [top - 12., top - 10.5], [0., 11.]);
                    m.block("body", i, [top - 1.5, top], [0., 11.]);
                    m.block("body", i, [top - 10.5, top - 1.5], [0., 0.25]);
                    for c in [-10., 10.] {
                        m.block("body", [c - 0.4, c + 0.4], [top - 10.5, top - 1.5], [0.25, 10.8]);
                    }
                    m.rect(i[0], i[1], 0., 11.);
                }
                "window" => {
                    let side = 30.;
                    for x in [[x[0], x[0] + side], [x[1] - side, x[1]]] {
                        section(m, x, d, 18., "W", 4);
                    }
                    let i = [x[0] + side, x[1] - side];
                    m.cabinet(i, 14., d - 0.6, "Dx2", 0);
                    m.block("top", i, [14., 15.], [0., d]);
                    m.block("cushion", [i[0] + 0.2, i[1] - 0.2], [15., 18.], [0.2, d - 0.3]);
                    m.block("body", i, [top - 8., top], [10.25, 11.]);
                    m.cornice(x, 13.25, top);
                    m.rect(i[0], i[1], 0., d);
                    for c in [i[0] + 9., i[1] - 9.] {
                        m.block("cushion", [c - 7., c + 7.], [18., 31.], [1., 5.]);
                        m.rect(c - 7., c + 7., 1., 5.);
                    }
                }
                "desk" => {
                    let side = 30.;
                    m.block("top", x, [28.5, 30.], [0., d]);
                    m.rect(x[0], x[1], 0., d);
                    for x in [[x[0], x[0] + side], [x[1] - side, x[1]]] {
                        m.cabinet(x, 28.5, d - 0.6, "D6x2 Dx2", 0);
                        m.carcass(x, [30., top], [0., 12.], 4);
                        m.line(x[0], 12., x[1], 12.);
                    }
                    let i = [x[0] + side, x[1] - side];
                    m.block("body", i, [24., 28.5], [1., d - 1.6]);
                    m.fronts(i, [24., 28.5], d - 1.6, "D");
                    m.carcass(i, [60., top], [0., 12.], 0);
                    m.upper = true;
                    m.fronts(i, [60., top], 12., "Rx2");
                    m.block("shelf", i, [50., 51.], [0., 9.]);
                    m.cornice(x, 14.25, top);
                    m.line(i[0], 0., i[0], d);
                    m.line(i[1], 0., i[1], d);
                }
                "door" => {
                    let gap = 40.;
                    let side = (x[1] - x[0] - gap) / 2.;
                    for x in [[x[0], x[0] + side], [x[1] - side, x[1]]] {
                        section(m, x, d, 30., "W", 4);
                    }
                    let i = across(gap);
                    m.carcass(i, [83., top], [0., 11.], 0);
                    m.block("body", [-0.4, 0.4], [83.75, top - 0.75], [0.25, 10.8]);
                    m.block("body", i, [82., 83.], [0., 11.75]);
                    m.cornice(x, 13.25, top);
                    m.rect(i[0], i[1], 0., 11.75);
                }
                _ => {
                    let side = 18.;
                    for x in [[x[0], x[0] + side], [x[1] - side, x[1]]] {
                        m.carcass(x, [0., top], [0., d], 5);
                        m.rect(x[0], x[1], 0., d);
                    }
                    let i = [x[0] + side, x[1] - side];
                    m.cabinet(i, 13., d - 0.2, "Dx3", 0);
                    m.block("top", i, [13., 14.], [0., d]);
                    m.block("cushion", [i[0] + 0.2, i[1] - 0.2], [14., 18.], [1., d - 0.4]);
                    m.block("body", i, [14., top - 14.], [0., 0.8]);
                    m.carcass(i, [top - 14., top], [0., d - 1.], 0);
                    m.upper = true;
                    m.fronts(i, [top - 14., top], d - 1., "Rx4");
                    let mut ring = vec![[i[0], top - 14.], [i[0], top - 26.]];
                    ring.extend(arc([0., top - 26.], [(i[1] - i[0]) / 2. - 2., 9.], [180., 0.], 20));
                    ring.extend([[i[1], top - 26.], [i[1], top - 14.]]);
                    ring.reverse();
                    m.facing("body", &ring, [d - 1.75, d - 1.]);
                    m.block("top", x, [top, h], [0., d]);
                    m.rect(i[0], i[1], 0., d);
                }
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Garage, laundry and basement shelving

fn utility_models(kit: &mut Kit) {
    for (id, name, size, theme, words) in [
        ("steel-36", "Steel Garage Shelving, 36\" Wide", [36., 72., 18.], STEEL, "steel,rivet,heavy duty"),
        ("steel-48", "Steel Garage Shelving, 48\" Wide", [48., 72., 24.], STEEL, "steel,rivet,heavy duty"),
        ("steel-77", "Heavy-Duty Garage Rack, 77\" Wide", [77., 78., 24.], STEEL, "steel,rack,heavy duty"),
        ("lumber", "Cantilever Lumber Rack", [60., 60., 16.], STEEL, "lumber,wood,cantilever"),
        ("overhead", "Overhead Garage Storage Rack", [96., 30., 48.], STEEL, "ceiling,overhead,suspended"),
        ("bins", "Wall Bin Rack, 24 Bins", [36., 36., 12.], BINS, "bins,parts,hardware"),
        ("bin-floor", "Tote Storage Rack, Nine Totes", [66., 60., 24.], TOTES, "totes,bins,basement"),
        ("workbench", "Workbench with Pegboard and Shelf", [72., 78., 24.], BENCH, "workbench,pegboard,tools"),
        ("tool-wall", "Garage Cabinet Wall", [96., 80., 24.], GARAGE, "cabinet,tools,workbench"),
        ("sports", "Sports Equipment Rack", [48., 60., 18.], STEEL, "sports,balls,bats"),
        ("laundry", "Laundry Shelf with Drying Rods", [60., 30., 14.], WHITE, "laundry,drying,rod"),
        ("laundry-sorter", "Laundry Folding Counter with Hampers", [60., 38., 28.], WHITE, "laundry,folding,hamper"),
        ("broom", "Cleaning Tool Wall Rack", [36., 12., 6.], STEEL, "broom,mop,cleaning"),
        ("wrap", "Craft Storage Wall Unit", [48., 48., 14.], MAPLE, "craft,gift wrap,hobby"),
        ("plant", "Tiered Plant Shelf", [36., 40., 24.], PINE, "plants,garden,steps"),
        ("firewood", "Indoor Firewood Rack with Shelf", [36., 42., 16.], STEEL, "firewood,logs,fireplace"),
    ] {
        let place = match id {
            "bins" => Place::Wall(40.),
            "laundry" => Place::Wall(48.),
            "broom" => Place::Wall(54.),
            "wrap" => Place::Wall(34.),
            "overhead" => Place::Wall(66.),
            "lumber" => Place::Wall(18.),
            _ => Place::Floor,
        };
        let support = match id {
            "workbench" => 36.,
            "laundry-sorter" => 38.,
            _ => 0.,
        };
        kit.one("Utility Storage", (&format!("utility-{id}"), name), size, theme, place, support, &format!("garage,utility,basement,storage,{words}"), |m, x, h, d| {
            let w = x[1] - x[0];
            m.rect(x[0], x[1], 0., d);
            m.style = Style::Shaker;
            match id {
                "steel-36" | "steel-48" | "steel-77" => {
                    let t = 1.6;
                    for a in [x[0], x[1] - t] {
                        for z in [0., d - t] {
                            // Each post is a folded angle.
                            let side = if a < 0. { [a, a + 0.25] } else { [a + t - 0.25, a + t] };
                            m.block("frame", side, [0., h], [z, z + t]);
                            let face = if z == 0. { [0., 0.25] } else { [d - 0.25, d] };
                            let rest = if a < 0. { [a + 0.25, a + t] } else { [a, a + t - 0.25] };
                            m.block("frame", rest, [0., h], face);
                        }
                    }
                    let n = if id == "steel-77" { 4 } else { 5 };
                    for i in 0..n {
                        let y = 4. + (h - 6.) * i as f64 / (n - 1) as f64;
                        let k = [x[0] + 0.3, x[1] - 0.3];
                        for z in [[0.3, 1.3], [d - 1.3, d - 0.3]] {
                            m.block("frame", k, [y - 2., y], z);
                        }
                        for x in [[k[0], k[0] + 1.], [k[1] - 1., k[1]]] {
                            m.block("frame", x, [y - 2., y], [1.3, d - 1.3]);
                        }
                        m.block("shelf", k, [y, y + 0.6], [0.3, d - 0.3]);
                    }
                    m.line(x[0], d - 1.3, x[1], d - 1.3);
                }
                "lumber" => {
                    for i in 0..3 {
                        let c = x[0] + 2. + (w - 4.) * i as f64 / 2.;
                        let edge = [c - 1., c + 1.];
                        m.block("frame", [edge[0].max(x[0]), edge[1].min(x[1])], [0., h], [0., 2.]);
                        for j in 0..5 {
                            let y = 4. + 12. * j as f64;
                            m.profile("frame", &[[2., y - 2.], [d - 0.6, y + 0.4], [d, y + 2.2], [d - 1., y + 2.2], [d - 1.4, y + 1.4], [2., y]], [c - 0.6, c + 0.6]);
                        }
                        m.line(c, 0., c, d);
                    }
                    for y in [16., 40.] {
                        for (a, b) in [(x[0] + 3., -1.), (1., x[1] - 3.)] {
                            m.block("frame", [a, b], [y, y + 2.], [0.2, 1.2]);
                        }
                    }
                    for (y, z) in [(5.4, 4.), (5.8, 8.), (17.6, 5.), (29.6, 5.)] {
                        m.block("shelf", x, [y, y + 1.5], [z, z + 3.5]);
                    }
                }
                "overhead" => {
                    for a in [x[0], x[1] - 1.5] {
                        for z in [0., d - 1.5] {
                            m.block("frame", [a, a + 1.5], [0., h], [z, z + 1.5]);
                        }
                        m.block("frame", [a, a + 1.5], [h - 1.5, h], [1.5, d - 1.5]);
                        m.block("frame", [a, a + 1.5], [0., 1.5], [1.5, d - 1.5]);
                    }
                    for z in [0., d - 1.5] {
                        m.block("frame", [x[0] + 1.5, x[1] - 1.5], [0., 1.5], [z, z + 1.5]);
                    }
                    for i in 1..8 {
                        let c = x[0] + w * i as f64 / 8.;
                        m.block("wire", [c - 0.2, c + 0.2], [1.5, 1.9], [0.2, d - 0.2]);
                        m.line(c, 0., c, d);
                    }
                    for i in 1..24 {
                        let z = d * i as f64 / 24.;
                        m.cone("wire", [x[0] + 0.2, 2., z], [x[1] - 0.2, 2., z], [0.12, 0.12], 4);
                    }
                }
                "bins" => {
                    m.block("frame", x, [0., h], [0., 0.4]);
                    for j in 0..4 {
                        let y = 0.8 + 9. * j as f64;
                        m.block("frame", x, [y + 5.6, y + 6.4], [0.4, 0.9]);
                        for i in 0..6 {
                            let a = x[0] + 6. * i as f64 + 0.25;
                            let b = a + 5.5;
                            m.block("bin", [a, b], [y, y + 0.3], [0.9, d]);
                            m.block("bin", [a, b], [y + 0.3, y + 6.], [0.9, 1.2]);
                            m.block("bin", [a + 0.3, b - 0.3], [y + 0.3, y + 2.6], [d - 0.3, d]);
                            let ring = [[1.2, y + 0.3], [d, y + 0.3], [d, y + 2.6], [d - 4., y + 6.], [1.2, y + 6.]];
                            m.profile("bin", &ring, [a, a + 0.3]);
                            m.profile("bin", &ring, [b - 0.3, b]);
                        }
                    }
                    for i in 1..6 {
                        m.line(x[0] + 6. * i as f64, 0., x[0] + 6. * i as f64, d);
                    }
                }
                "bin-floor" => {
                    let n = 3;
                    let s = w / n as f64;
                    for i in 0..=n {
                        let c = (x[0] + s * i as f64).clamp(x[0] + 0.75, x[1] - 0.75);
                        for z in [0., d - 3.5] {
                            m.block("body", [c - 0.75, c + 0.75], [0., h - 0.75], [z, z + 3.5]);
                        }
                        m.block("body", [c - 0.75, c + 0.75], [0., 3.5], [3.5, d - 3.5]);
                        for j in 0..n {
                            let y = 17. + 19. * j as f64;
                            let rail = [(c - 1.8).max(x[0]), (c + 1.8).min(x[1])];
                            m.block("body", rail, [y, y + 0.75], [0.2, d - 0.2]);
                            if i < n {
                                let a = [x[0] + s * i as f64 + 1.9, x[0] + s * (i + 1) as f64 - 1.9];
                                let bin = [a[0] + 1., a[1] - 1.];
                                m.taper("bin", [bin[0] + 1., bin[1] - 1.], [2., d - 3.], [y - 13., y + 0.8], bin, [1., d - 1.5]);
                                m.block("caster", [a[0], a[1]], [y + 0.8, y + 1.9], [0.6, d - 0.8]);
                            }
                        }
                        m.line(c, 0., c, d);
                    }
                    m.block("shelf", x, [h - 0.75, h], [0., d]);
                }
                "workbench" => {
                    m.block("top", x, [34., 36.], [0., d]);
                    for a in [x[0] + 1., x[1] - 4.5] {
                        for z in [0.5, d - 4.5] {
                            m.block("body", [a, a + 3.5], [0., 34.], [z, z + 3.5]);
                        }
                        m.block("body", [a, a + 1.5], [30.5, 34.], [4., d - 4.5]);
                    }
                    for z in [0.5, d - 2.5] {
                        m.block("body", [x[0] + 4.5, x[1] - 4.5], [30.5, 34.], [z, z + 1.5]);
                    }
                    m.block("shelf", [x[0] + 1., x[1] - 1.], [8., 9.], [0.6, d - 1.]);
                    m.block("shelf", x, [36., 70.], [0., 0.5]);
                    for i in 0..17 {
                        for j in 0..7 {
                            let c = [x[0] + 4. * (i + 1) as f64, 40. + 4. * j as f64];
                            m.facing("caster", &rectangle(c[0] - 0.2, c[0] + 0.2, c[1] - 0.2, c[1] + 0.2), [0.5, 0.56]);
                        }
                    }
                    m.block("shelf", x, [77., h], [0., 10.]);
                    m.block("body", x, [70., 77.], [0., 0.75]);
                    for c in [x[0] + 2., 0., x[1] - 2.] {
                        m.angle_bracket("frame", c, 77., 6.5, 9.);
                    }
                    m.pull = Pull::Cup;
                    m.block("body", [x[1] - 24., x[1] - 5.], [16., 30.5], [2., d - 3.25]);
                    m.fronts([x[1] - 24., x[1] - 5.], [16., 30.5], d - 3.25, "D D");
                    m.rect(x[0], x[1], 0., 10.);
                }
                "tool-wall" => {
                    m.style = Style::Slab;
                    let i = [x[0] + 24., x[1] - 24.];
                    for x in [[x[0], i[0]], [i[1], x[1]]] {
                        m.cabinet(x, h, d, "W", 4);
                        m.line(x[0], d - 1., x[1], d - 1.);
                    }
                    m.cabinet(i, 34.5, d, "Dx2 Dx2 Dx2 Dx2", 0);
                    m.block("top", i, [34.5, 36.], [0., d]);
                    m.block("frame", i, [36., 56.], [0., 0.5]);
                    for k in 1..5 {
                        let y = 36. + 4. * k as f64;
                        m.block("hardware", i, [y, y + 0.3], [0.5, 0.9]);
                    }
                    m.carcass(i, [56., h], [0., 13.], 1);
                    m.upper = true;
                    m.fronts(i, [56., h], 13., "Wx2");
                    m.rect(i[0], i[1], 0., 13.75);
                }
                "sports" => {
                    for c in [x[0] + 0.6, x[1] - 0.6] {
                        for z in [0.6, d - 0.6] {
                            m.cone("frame", [c, 0., z], [c, h, z], [0.6, 0.6], 10);
                        }
                        for y in [4., 24., 44., h - 1.] {
                            m.rod("frame", [c, y, 0.6], [c, y, d - 0.6], 0.4);
                        }
                    }
                    let i = [x[0] + 0.6, x[1] - 0.6];
                    m.wire_basket(i, [3., 16.], [0.6, d - 0.6]);
                    for k in 1..12 {
                        let z = 0.6 + (d - 1.2) * k as f64 / 12.;
                        m.cone("wire", [i[0], 3.1, z], [i[1], 3.1, z], [0.1, 0.1], 4);
                    }
                    for y in [24., 44.] {
                        for z in [2., 6.5, 11.5, d - 2.] {
                            m.rod("frame", [i[0], y, z], [i[1], y, z], 0.35);
                        }
                    }
                    m.rod("frame", [i[0], h - 1., 0.6], [i[1], h - 1., 0.6], 0.5);
                    m.rod("frame", [i[0], h - 1., d - 0.6], [i[1], h - 1., d - 0.6], 0.5);
                    for k in 0..6 {
                        let c = i[0] + 4. + 7.6 * k as f64;
                        m.path("hardware", &[[c, h - 1., d - 0.6], [c, h - 5., d - 0.6], [c, h - 5.6, d], [c, h - 4.6, d + 1.]], 0.2);
                        m.line(c, d - 3., c, d);
                    }
                }
                "laundry" => {
                    m.block("shelf", x, [h - 1.25, h], [0., d]);
                    for c in [x[0] + 0.5, x[1] - 0.5] {
                        m.block("body", [c - 0.5, c + 0.5], [0., h - 1.25], [0., d - 1.]);
                    }
                    m.block("body", [x[0] + 1., x[1] - 1.], [14., 18.], [0., 0.75]);
                    let i = [x[0] + 1., x[1] - 1.];
                    for z in [3., 7., 11.] {
                        m.pole(i, h - 6., z);
                    }
                    m.pole(i, 4., 9.);
                    for k in 0..6 {
                        let c = x[0] + 7.5 + 9. * k as f64;
                        m.path("hardware", &[[c, 17., 0.75], [c, 16., 2.6], [c, 17., 3.2]], 0.22);
                    }
                }
                "laundry-sorter" => {
                    m.counter(x, d, h - 1.5);
                    let a = [x[0] + 0.5, x[1] - 0.5];
                    m.carcass(a, [0., h - 1.5], [0., d - 1.], 0);
                    let s = (a[1] - a[0]) / 3.;
                    for i in 0..3 {
                        let b = [a[0] + s * i as f64, a[0] + s * (i + 1) as f64];
                        if i > 0 {
                            m.block("body", [b[0] - 0.375, b[0] + 0.375], [0.75, h - 2.25], [0.25, d - 1.]);
                            m.line(b[0], 0., b[0], d);
                        }
                        m.caster(b[0] + 3., d - 5., 3.);
                        m.caster(b[1] - 3., d - 5., 3.);
                        m.caster(b[0] + 3., 5., 3.);
                        m.caster(b[1] - 3., 5., 3.);
                        m.block("frame", [b[0] + 1.5, b[1] - 1.5], [3.75, 4.5], [2.5, d - 2.5]);
                        m.fabric_bin([b[0] + 1.5, b[1] - 1.5], [4.5, 30.], [2., d - 2.]);
                    }
                }
                "broom" => {
                    m.block("frame", x, [4., 8.], [0., 1.]);
                    for i in 0..5 {
                        let c = x[0] + 3.6 + 7.2 * i as f64;
                        for s in [-1., 1.] {
                            m.cone("caster", [c + 1.3 * s, 4.6, 2.6], [c + 1.3 * s, 7.4, 2.6], [0.8, 0.8], 12);
                            m.block("frame", [c + 1.3 * s - 0.3, c + 1.3 * s + 0.3], [5., 5.6], [1., 2.6]);
                        }
                        m.disc(c, 2.6, 0.6, false);
                        if i < 4 {
                            let c = c + 3.6;
                            m.path("hardware", &[[c, 5., 1.], [c, 0.6, 2.], [c, 0.2, 4.], [c, 1.8, d - 0.2]], 0.2);
                        }
                    }
                    m.block("shelf", x, [h - 0.75, h], [0., d]);
                    m.block("frame", x, [8., h - 0.75], [0., 0.4]);
                }
                "wrap" => {
                    m.carcass(x, [0., h], [0., d], 0);
                    let a = [x[0] + BOARD, x[1] - BOARD];
                    m.block("shelf", a, [30., 30.75], [0.25, d - 0.2]);
                    m.block("shelf", a, [12., 12.75], [0.25, d - 0.2]);
                    for k in 0..4 {
                        let y = 15.5 + 4. * k as f64;
                        m.cone("rod", [a[0], y, d - 3.], [a[1], y, d - 3.], [0.4, 0.4], 10);
                        m.cone("bin", [a[0] + 2., y, d - 3.], [a[1] - 2., y, d - 3.], [1.4, 1.4], 14);
                    }
                    m.grid(a, [30.75, h - BOARD], [0.25, d - 0.2], [6, 2], 0.5);
                    m.pull = Pull::Knob;
                    for i in 0..4 {
                        let s = (a[1] - a[0]) / 4.;
                        m.drawer([a[0] + s * i as f64, a[0] + s * (i + 1) as f64], [0.75, 12.], d - BOARD);
                    }
                    m.line(x[0], d - 3., x[1], d - 3.);
                }
                "plant" => {
                    for a in [x[0], x[1] - 1.5] {
                        m.block("leg", [a, a + 1.5], [0., h - 1.], [0., 1.5]);
                        m.profile("leg", &[[1.5, h - 3.], [d, 0.], [d - 2., 0.], [1.5, h - 5.]], [a, a + 1.5]);
                    }
                    for i in 0..3 {
                        let y = 12. + 14. * i as f64 - 1.;
                        let z = 16. - 8. * i as f64;
                        for k in 0..3 {
                            let z = z + 2.7 * k as f64;
                            m.block("shelf", x, [y, y + 1.], [z, z + 2.3]);
                        }
                        m.line(x[0], z, x[1], z);
                    }
                    m.block("shelf", x, [h - 1., h], [0., 7.]);
                }
                _ => {
                    for x in [[x[0], x[0] + 1.], [x[1] - 1., x[1]]] {
                        for z in [[0., 1.], [d - 1., d]] {
                            m.block("frame", x, [0., h], z);
                        }
                        m.block("frame", x, [h - 1., h], [1., d - 1.]);
                        m.block("frame", x, [4., 5.], [1., d - 1.]);
                    }
                    let i = [x[0] + 1., x[1] - 1.];
                    for z in [[0., 1.], [d - 1., d]] {
                        for y in [[4., 5.], [h - 1., h]] {
                            m.block("frame", i, y, z);
                        }
                    }
                    m.block("shelf", i, [h - 11., h - 10.], [0., d]);
                    let r = 2.8;
                    for j in 0..3 {
                        let n = 6 - j % 2;
                        for k in 0..n {
                            let c = -5.6 * (n - 1) as f64 / 2. + 5.6 * k as f64;
                            let y = 5. + r + 4.9 * j as f64;
                            m.cone("leg", [c, y, 0.5], [c, y, d - 0.5], [r, r], 9);
                        }
                    }
                    m.line(x[0], d / 2., x[1], d / 2.);
                }
            }
        });
    }
}

const BINS: Theme = &[("frame", "metal-galvanized")];
const TOTES: Theme = &[("body", "wood-pine"), ("shelf", "plywood")];
const BENCH: Theme = &[("body", "wood-pine"), ("shelf", "plywood"), ("top", "counter-butcher-block"), ("frame", "metal-iron")];
const GARAGE: Theme = &[("body", "cabinet-blue-gray"), ("door", "cabinet-blue-gray"), ("top", "counter-butcher-block"), ("frame", "metal-galvanized")];
