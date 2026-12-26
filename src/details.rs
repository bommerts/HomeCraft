//! Example construction details and drafting symbols for the detail manager.
//!
//! Every drawing is an ordinary shared definition in the plan, made of CAD
//! shapes and text notes. The drawings are original, generic illustrations.
//! They are a starting point to edit, not an engineered or approved design.
//!
//! Drawing code uses inches with X to the right and Y up. Sections look
//! along the wall with the exterior at the left. Their origin is a shared
//! anchor, so one drawing can replace another in the same place:
//!
//! * X = 0 is the exterior face of the wall framing.
//! * Y = 0 is the joint named in the hint of the drawing family.
//!
//! Drawings that stack also have a construction point at the anchor of the
//! next drawing. It snaps like other CAD and does not print.
//!
//! Material names and sheet designations are text macros. Changing a macro
//! once updates all of the details in the plan.
use crate::*;
use std::collections::HashSet;
use std::ffi::{CStr, CString};

/// Identifies an installed example, even after it has been renamed.
const DETAIL_KEY: &CStr = c"detailKey";
/// The manager's flag for a definition that is kept without an instance.
const DETAIL: &CStr = c"detail";
const MAX_DEFINITIONS: usize = 4096;
/// The macro editor accepts no more than this.
const MAX_MACROS: usize = 1024;
const MACRO_PREFIX: &str = "hc.";

const NOTE_SIZE: f64 = 1.5;
const TITLE_SIZE: f64 = 2.2;
const SMALL_SIZE: f64 = 1.2;
/// Notes for all sections start in the same column.
const NOTE_X: f64 = 34.;
const TITLE_X: f64 = -30.;
/// Openings are narrow, so their title is closer.
const OPENING_TITLE_X: f64 = -12.;

const FLOOR_RISE: f64 = 11.5;
const WALL_RISE: f64 = 97.125;
const UPPER_RISE: f64 = 10.;

/// Shared wording. A name that the plan already defines keeps its value.
const MACROS: &[(&str, &str)] = &[
    ("verify", "Illustration only. Verify for project."),
    ("series.foundation", "F"),
    ("series.floor", "G"),
    ("series.wall", "W"),
    ("series.upper", "U"),
    ("series.roof", "R"),
    ("series.opening", "O"),
    ("series.interior", "N"),
    ("sheet.plans", "A1.1"),
    ("sheet.elevations", "A2.1"),
    ("sheet.sections", "A3.1"),
    ("sheet.details", "A5.1"),
    ("scale.detail", "SCALE: AS NOTED"),
    ("level.main", "MAIN FLOOR"),
    ("air.gap", "Drained air space"),
    ("anchor", "Anchor bolt per plan"),
    ("backfill", "Compacted backfill"),
    ("baffle", "Vent baffle, clear air path"),
    ("base", "Base trim"),
    ("batt", "Cavity insulation"),
    ("blocking", "Solid blocking"),
    ("board.batten", "Vertical boards and battens"),
    ("brick", "Brick veneer"),
    ("brick.tie", "Veneer tie"),
    ("cabinet.base", "Base cabinet"),
    ("cabinet.wall", "Wall cabinet"),
    ("casing", "Interior casing"),
    ("ceiling", "Ceiling board"),
    ("cmu", "Grouted block, reinforce per plan"),
    ("concrete.footing", "Concrete footing per plan"),
    ("concrete.slab", "Concrete slab per plan"),
    ("concrete.wall", "Concrete wall per plan"),
    ("coping", "Sloped metal coping"),
    ("counter", "Countertop"),
    ("curb", "Framed curb"),
    ("damp", "Dampproofing or waterproofing"),
    ("deck.boards", "Deck boards, slope to drain"),
    ("deck.ledger", "Deck ledger, fasten per plan"),
    ("door", "Door panel"),
    ("door.frame", "Door frame"),
    ("drain", "Perforated drain in gravel"),
    ("eave.vent", "Continuous eave vent"),
    ("fascia", "Fascia and subfascia"),
    ("finish.floor", "Finish floor"),
    ("flashing", "Flashing, lap to drain"),
    ("foam", "Rigid insulation"),
    ("foam.slab", "Slab edge insulation"),
    ("furring", "Furring, vented cavity"),
    ("gable.truss", "Gable end framing"),
    ("grade", "Finish grade, slope away"),
    ("gravel", "Gravel base"),
    ("guard", "Handrail, height per plan"),
    ("gyp", "Interior wall board"),
    ("header", "Header per plan"),
    ("isolation", "Isolation joint"),
    ("joist", "Floor joist per plan"),
    ("joist.roof", "Roof joist per plan"),
    ("ledge", "Veneer ledge"),
    ("lookout", "Rake lookout"),
    ("membrane.roof", "Roof membrane"),
    ("membrane.wet", "Bonded waterproof membrane"),
    ("mortar", "Sloped mortar bed"),
    ("nosing", "Tread nosing"),
    ("plate.bottom", "Bottom plate"),
    ("plate.sill", "Treated sill plate and seal"),
    ("plate.top", "Double top plate"),
    ("rafter", "Rafter per plan"),
    ("rebar", "Reinforcing per plan"),
    ("rim", "Rim board"),
    ("roof.board", "Roof sheathing"),
    ("roofing", "Roofing on underlayment"),
    ("sealant", "Sealant and backer rod"),
    ("shim", "Shim space, air seal"),
    ("siding", "Lap siding"),
    ("sheathing", "Wall sheathing"),
    ("soffit", "Vented soffit"),
    ("splash", "Backsplash"),
    ("stair.riser", "Riser"),
    ("stair.stringer", "Stringer per plan"),
    ("stair.tread", "Tread"),
    ("stucco", "Stucco over drainage layer"),
    ("stud.int", "Interior stud wall"),
    ("stud.jack", "Trimmer and king studs"),
    ("stud.wall", "Stud wall, size per plan"),
    ("subfloor", "Subfloor"),
    ("taper", "Tapered roof insulation"),
    ("threshold", "Threshold set in sealant"),
    ("tile", "Tile on wet area backing"),
    ("trim.ext", "Exterior trim"),
    ("truss", "Raised heel truss per plan"),
    ("vapor", "Ground vapor retarder"),
    ("wrb", "Water-resistive barrier"),
    ("weep", "Weep with through-wall flashing"),
    ("window", "Window unit"),
    ("window.sill", "Sloped sill pan, open to drain"),
    ("window.stool", "Interior stool and apron"),
];

#[derive(Clone, Copy)]
struct Pen {
    weight: f64,
    dash: &'static CStr,
    color: &'static CStr,
    fill: &'static CStr,
}

const INK: &CStr = c"#22211e";
const GRAY: &CStr = c"#7d828a";
const THIN: Pen = Pen {
    weight: 1.,
    dash: c"",
    color: c"",
    fill: c"",
};
/// Outline of material that the section cuts through.
const CUT: Pen = Pen { weight: 2., ..THIN };
const HEAVY: Pen = Pen { weight: 3., ..THIN };
const LIGHT: Pen = Pen {
    color: GRAY,
    ..THIN
};
const DASHED: Pen = Pen {
    dash: c"dashed",
    ..THIN
};
const CENTER: Pen = Pen {
    dash: c"center",
    ..THIN
};
const SOLID: Pen = Pen { fill: INK, ..THIN };

type P = (f64, f64);

/// Coordinates are stored to a thousandth of an inch to keep the plan small.
fn stored(p: P) -> V {
    let trim = |x: f64| (x * 1000.).round() / 1000. + 0.;
    v(trim(p.0), trim(-p.1))
}

fn text(value: &str) -> CString {
    CString::new(value).unwrap_or_default()
}

fn macro_text(key: &str) -> String {
    format!("%{MACRO_PREFIX}{key}%")
}

/// The local members of one definition while it is being drawn.
struct Sketch {
    shapes: json::Owned,
    texts: json::Owned,
}

impl Sketch {
    fn new() -> Self {
        Self {
            shapes: json::Owned::empty_array(),
            texts: json::Owned::empty_array(),
        }
    }

    fn shape(&mut self, kind: &CStr, pen: Pen, points: &[P]) -> PlanEdit<'_> {
        let index = self.shapes.view().count();
        self.shapes.edit().append_object();
        let mut row = self.shapes.edit().into_at(index);
        row.set_text(c"kind", kind);
        row.replace(c"pts", owned_ring(points.iter().map(|&p| stored(p))));
        if pen.weight != 1. {
            row.set_number(c"weight", pen.weight);
        }
        for (key, value) in [
            (c"dash", pen.dash),
            (c"color", pen.color),
            (c"fill", pen.fill),
        ] {
            if !value.is_empty() {
                row.set_text(key, value);
            }
        }
        row
    }

    fn line(&mut self, pen: Pen, a: P, b: P) {
        self.shape(c"line", pen, &[a, b]);
    }

    fn path(&mut self, pen: Pen, points: &[P]) {
        self.shape(c"polyline", pen, points);
    }

    fn area(&mut self, pen: Pen, points: &[P]) {
        self.shape(c"polyline", pen, points)
            .set_flag(c"closed", true);
    }

    fn curve(&mut self, pen: Pen, points: &[P]) {
        self.shape(c"spline", pen, points);
    }

    fn circle(&mut self, pen: Pen, center: P, r: f64) {
        self.shape(c"circle", pen, &[center]).set_number(c"r", r);
    }

    fn rect(&mut self, pen: Pen, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.area(pen, &corners(x0, y0, x1, y1));
    }

    /// Hatching has no outline of its own.
    fn hatch(&mut self, points: &[P], degrees: f64, spacing: f64) {
        let mut row = self.shape(c"polyline", LIGHT, points);
        row.set_flag(c"closed", true);
        row.set_number(c"hatchAngle", -degrees.to_radians());
        row.set_number(c"hatchSpacing", spacing);
    }

    /// The point where the next drawing goes. It is not printed.
    fn anchor(&mut self, at: P) {
        self.shape(c"point", THIN, &[at])
            .set_flag(c"construction", true);
    }

    /// `at` is the top of the first line, at the side named by `align`.
    fn note(&mut self, value: &str, at: P, size: f64, align: &CStr) -> PlanEdit<'_> {
        let index = self.texts.view().count();
        self.texts.edit().append_object();
        let mut row = self.texts.edit().into_at(index);
        row.set_text(c"kind", c"text");
        row.set_text(c"text", &text(value));
        row.set_point(c"at", stored(at));
        row.set_number(c"size", size);
        if !align.is_empty() {
            row.set_text(c"align", align);
        }
        row
    }

    fn centered(&mut self, value: &str, center: P, size: f64) {
        self.note(value, (center.0, center.1 + size * 0.6), size, c"center");
    }

    /// Material notes with leaders. They start in the order of their targets
    /// and trade places until no leaders cross. They stay inside the band.
    fn notes_at(&mut self, x: f64, band: [f64; 2], items: &[(&str, P)]) {
        let mut items = items.to_vec();
        items.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
        let step = ((band[1] - band[0]) / items.len() as f64).min(6.);
        let spare = band[1] - band[0] - step * items.len() as f64;
        let top =
            |i: usize| band[1] - spare * 0.5 - step * i as f64 - (step - NOTE_SIZE * 1.2) * 0.5;
        let start = |i: usize| (x - NOTE_SIZE * 0.3, top(i) - NOTE_SIZE * 0.6);
        // Every trade shortens the leaders, so this settles well in time.
        for _ in 0..items.len() * items.len() {
            let crossed = (0..items.len())
                .flat_map(|i| (0..i).map(move |j| (j, i)))
                .find(|&(j, i)| crosses([start(j), items[j].1], [start(i), items[i].1]));
            let Some((j, i)) = crossed else {
                break;
            };
            items.swap(i, j);
        }
        for (i, (key, tip)) in items.into_iter().enumerate() {
            let mut row = self.note(&macro_text(key), (x, top(i)), NOTE_SIZE, c"");
            let mut leader = row.ensure_array(c"leaders").into_new_row();
            leader.set_text(c"head", c"dot");
            leader.replace(c"pts", owned_ring([stored(tip)]));
        }
    }

    fn notes(&mut self, band: [f64; 2], items: &[(&str, P)]) {
        self.notes_at(NOTE_X, band, items);
    }

    /// Cut framing lumber has a cross through it.
    fn lumber(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.rect(CUT, x0, y0, x1, y1);
        self.line(THIN, (x0, y0), (x1, y1));
        self.line(THIN, (x0, y1), (x1, y0));
    }

    /// Blocking between other members has a single diagonal.
    fn block(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.rect(THIN, x0, y0, x1, y1);
        self.line(THIN, (x0, y0), (x1, y1));
    }

    fn concrete(&mut self, outline: &[P]) {
        self.area(CUT, outline);
        self.aggregate(outline);
    }

    /// The same marks every time, so reinstalling gives the same drawing.
    fn aggregate(&mut self, outline: &[P]) {
        const GRID: f64 = 3.6;
        let (lo, hi) = extent(outline);
        let columns = ((hi.0 - lo.0) / GRID).ceil() as u32;
        let rows = ((hi.1 - lo.1) / GRID).ceil() as u32;
        for j in 0..rows {
            for i in 0..columns {
                let seed = i.wrapping_mul(73) ^ j.wrapping_mul(151);
                let nudge = |n: u32| f64::from((seed.wrapping_mul(n) >> 2) % 9) / 9. - 0.45;
                let p = (
                    lo.0 + (f64::from(i) + 0.5 + nudge(37) * 0.6) * GRID,
                    lo.1 + (f64::from(j) + 0.5 + nudge(59) * 0.6) * GRID,
                );
                if [(0.7, 0.), (-0.7, 0.), (0., 0.7), (0., -0.7)]
                    .iter()
                    .any(|d| !inside(outline, (p.0 + d.0, p.1 + d.1)))
                {
                    continue;
                }
                if seed % 3 == 0 {
                    self.area(
                        LIGHT,
                        &[
                            (p.0 - 0.5, p.1 - 0.35),
                            (p.0 + 0.5, p.1 - 0.3),
                            (p.0 + 0.1, p.1 + 0.5),
                        ],
                    );
                } else {
                    self.circle(
                        Pen {
                            fill: GRAY,
                            ..LIGHT
                        },
                        p,
                        0.12,
                    );
                }
            }
        }
    }

    fn gravel(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let rows = ((y1 - y0) / 2.).floor().max(1.) as i32;
        let dy = (y1 - y0) / f64::from(rows);
        for j in 0..rows {
            let shift = if j % 2 == 0 { 1. } else { 2. };
            let count = ((x1 - x0 - shift) / 2.2).floor() as i32;
            for i in 0..=count {
                let x = x0 + shift + 2.2 * f64::from(i);
                if x + 0.8 <= x1 {
                    self.circle(LIGHT, (x, y0 + (f64::from(j) + 0.5) * dy), 0.8);
                }
            }
        }
    }

    fn earth(&mut self, x0: f64, x1: f64, y: f64) {
        self.line(HEAVY, (x0, y), (x1, y));
        let mut x = x0 + 1.;
        while x + 4. <= x1 {
            for i in 0..3 {
                let a = x + f64::from(i) * 1.2;
                self.line(LIGHT, (a, y - 0.3), (a + 1.6, y - 2.3));
            }
            x += 7.;
        }
    }

    /// Soft insulation as one smooth wave through the cavity.
    fn batt(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let upright = y1 - y0 >= x1 - x0;
        let (along, across) = if upright {
            ([y0, y1], [x0, x1])
        } else {
            ([x0, x1], [y0, y1])
        };
        let width = across[1] - across[0];
        let count = ((along[1] - along[0]) / (width * 0.38).max(0.9)).round() as i32;
        let count = count.clamp(4, 120);
        let wave: Vec<P> = (0..=count)
            .map(|i| {
                let t = along[0] + (along[1] - along[0]) * f64::from(i) / f64::from(count);
                let inset = width * 0.08;
                let s = if i % 2 == 0 {
                    across[0] + inset
                } else {
                    across[1] - inset
                };
                if upright {
                    (s, t)
                } else {
                    (t, s)
                }
            })
            .collect();
        self.curve(LIGHT, &wave);
    }

    fn foam(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.rect(THIN, x0, y0, x1, y1);
        let q = corners(x0, y0, x1, y1);
        self.hatch(&q, 45., 1.4);
        self.hatch(&q, -45., 1.4);
    }

    fn rebar(&mut self, at: P) {
        self.circle(SOLID, at, 0.35);
    }

    /// Zigzag at the right end of a member that continues.
    fn break_mark(&mut self, x: f64, y0: f64, y1: f64) {
        let m = (y0 + y1) * 0.5;
        self.path(
            THIN,
            &[
                (x, y0 - 1.),
                (x, m - 1.),
                (x - 1., m - 0.4),
                (x + 1., m + 0.4),
                (x, m + 1.),
                (x, y1 + 1.),
            ],
        );
    }

    /// A sloped layer with level coordinates and a vertical thickness.
    fn slope(&mut self, pen: Pen, x: [f64; 2], pitch: f64, base: f64, depth: f64) {
        let y = x.map(|x| pitch * x + base);
        self.area(
            pen,
            &[
                (x[0], y[0]),
                (x[1], y[1]),
                (x[1], y[1] + depth),
                (x[0], y[0] + depth),
            ],
        );
    }

    fn title(&mut self, series: &str, number: usize, name: &str, at: P) {
        self.note(
            &format!("{}-{number}  {name}", macro_text(series)),
            (at.0, at.1 - 0.8),
            TITLE_SIZE,
            c"right",
        )
        .set_flag(c"bold", true);
        self.note(
            &macro_text("verify"),
            (at.0, at.1 - 4.4),
            SMALL_SIZE,
            c"right",
        );
    }
}

/// Reach the row just added while its list is still borrowed.
trait NewRow<'a> {
    fn into_new_row(self) -> PlanEdit<'a>;
}

impl<'a> NewRow<'a> for PlanEdit<'a> {
    fn into_new_row(mut self) -> PlanEdit<'a> {
        let index = self.view().count();
        self.append_object();
        self.into_at(index)
    }
}

fn corners(x0: f64, y0: f64, x1: f64, y1: f64) -> [P; 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn extent(points: &[P]) -> (P, P) {
    points.iter().fold(
        ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)),
        |(lo, hi), p| {
            (
                (lo.0.min(p.0), lo.1.min(p.1)),
                (hi.0.max(p.0), hi.1.max(p.1)),
            )
        },
    )
}

fn inside(outline: &[P], p: P) -> bool {
    let mut result = false;
    let previous = outline.iter().cycle().skip(outline.len() - 1);
    for (a, b) in outline.iter().zip(previous) {
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            result = !result;
        }
    }
    result
}

fn crosses(a: [P; 2], b: [P; 2]) -> bool {
    let side = |[p, q]: [P; 2], r: P| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    side(a, b[0]) * side(a, b[1]) < 0. && side(b, a[0]) * side(b, a[1]) < 0.
}

fn polar(center: P, r: f64, degrees: f64) -> P {
    let (s, c) = degrees.to_radians().sin_cos();
    (center.0 + r * c, center.1 + r * s)
}

fn polygon(center: P, r: f64, sides: u32, first: f64) -> Vec<P> {
    (0..sides)
        .map(|i| polar(center, r, first + 360. * f64::from(i) / f64::from(sides)))
        .collect()
}

// Foundations. The origin is the top of the foundation, under the sill.

fn footing(s: &mut Sketch, x0: f64, x1: f64, top: f64) {
    s.concrete(&corners(x0, top - 8., x1, top));
    s.rebar((x0 + 3.5, top - 5.));
    s.rebar((x1 - 3.5, top - 5.));
}

fn footing_drain(s: &mut Sketch, top: f64) {
    s.gravel(-14., top - 8., -4.4, top + 2.);
    s.circle(
        Pen {
            fill: c"#ffffff",
            ..CUT
        },
        (-8.5, top - 4.5),
        2.,
    );
    s.circle(DASHED, (-8.5, top - 4.5), 1.5);
}

fn anchor_bolt(s: &mut Sketch) {
    s.path(HEAVY, &[(2.75, 2.6), (2.75, -7.), (4.75, -7.)]);
    s.line(HEAVY, (1.9, 1.7), (3.6, 1.7));
}

fn crawl_wall(s: &mut Sketch, block: bool) {
    s.anchor((0., 0.));
    footing(s, -4., 12., -32.);
    footing_drain(s, -32.);
    if block {
        for i in 0..4 {
            let y = -32. + 8. * f64::from(i);
            s.rect(CUT, 0., y, 7.625, y + 7.625);
            s.rect(THIN, 1.25, y, 6.375, y + 7.625);
            s.aggregate(&corners(1.25, y, 6.375, y + 7.625));
        }
        s.line(HEAVY, (3.8, -37.), (3.8, -1.5));
    } else {
        s.concrete(&corners(0., -32., 8., 0.));
        for y in [-26., -15., -4.] {
            s.rebar((5.5, y));
        }
        s.line(LIGHT, (5.5, -37.), (5.5, -1.5));
    }
    anchor_bolt(s);
    s.line(HEAVY, (-0.35, -32.), (-0.35, -8.));
    s.earth(-28., -0.6, -8.);
    s.earth(8., 30., -29.);
    s.path(DASHED, &[(30., -28.4), (8.6, -28.4), (8.6, -20.)]);
    let wall = if block {
        ("cmu", (6., -13.))
    } else {
        ("concrete.wall", (6., -11.))
    };
    s.notes(
        [-40., -0.5],
        &[
            ("anchor", (2.75, -5.)),
            wall,
            ("damp", (-0.35, -14.)),
            ("grade", (-10., -8.)),
            ("vapor", (18., -28.4)),
            ("drain", (-7., -36.)),
            ("concrete.footing", (10., -36.)),
        ],
    );
}

fn crawl_concrete(s: &mut Sketch) {
    crawl_wall(s, false);
}

fn crawl_block(s: &mut Sketch) {
    crawl_wall(s, true);
}

fn basement(s: &mut Sketch) {
    s.anchor((0., 0.));
    footing(s, -4., 12., -96.);
    footing_drain(s, -96.);
    s.concrete(&corners(0., -96., 8., 0.));
    for i in 0..6 {
        s.rebar((5.5, -6. - 17. * f64::from(i)));
    }
    s.line(LIGHT, (5.5, -101.), (5.5, -1.5));
    s.concrete(&corners(8.5, -95.5, 30., -91.5));
    s.rect(SOLID, 8., -95.5, 8.5, -91.5);
    s.gravel(12.4, -100., 30., -96.);
    s.path(DASHED, &[(30., -95.75), (8.5, -95.75)]);
    s.break_mark(30., -100., -91.5);
    anchor_bolt(s);
    s.foam(-2.35, -96., -0.35, -8.5);
    s.line(HEAVY, (-0.2, -96.), (-0.2, -8.));
    s.earth(-28., -2.5, -8.);
    s.hatch(&corners(-14., -92., -2.5, -13.), 60., 7.);
    s.notes(
        [-40., -0.5],
        &[
            ("anchor", (2.75, -5.)),
            ("concrete.wall", (6., -12.)),
            ("grade", (-10., -8.)),
            ("damp", (-0.2, -24.)),
            ("foam", (-1.4, -29.)),
            ("rebar", (5.5, -40.)),
        ],
    );
    s.notes(
        [-104., -74.],
        &[
            ("backfill", (-8., -80.)),
            ("concrete.slab", (20., -93.)),
            ("isolation", (8.25, -92.)),
            ("vapor", (25., -95.75)),
            ("concrete.footing", (10., -100.)),
            ("drain", (-7., -101.)),
        ],
    );
}

fn slab_edge(s: &mut Sketch, insulated: bool) {
    s.anchor((0., 0.));
    s.concrete(&[
        (0., 0.),
        (30., 0.),
        (30., -4.),
        (18., -4.),
        (12., -18.),
        (0., -18.),
    ]);
    s.break_mark(30., -8., 0.);
    s.gravel(18.5, -8., 30., -4.2);
    s.path(
        DASHED,
        &[(30., -4.1), (18.1, -4.1), (12.1, -18.1), (0., -18.1)],
    );
    s.rebar((3., -15.));
    s.rebar((9.5, -15.));
    s.rebar((3., -3.));
    anchor_bolt(s);
    let mut notes = vec![
        ("anchor", (2.75, -5.)),
        ("concrete.slab", (22., -2.)),
        ("gravel", (24., -6.)),
        ("vapor", (16., -9.)),
        ("rebar", (9.5, -15.)),
    ];
    if insulated {
        s.foam(-2., -18., 0., 0.);
        s.foam(-26., -20.2, 0., -18.2);
        s.line(CUT, (-2.3, 0.), (-2.3, -9.));
        s.earth(-28., -2.5, -6.);
        notes.push(("foam.slab", (-14., -19.2)));
    } else {
        s.earth(-28., 0., -6.);
        notes.push(("grade", (-10., -6.)));
    }
    s.notes([-22., -0.5], &notes);
}

fn slab_monolithic(s: &mut Sketch) {
    slab_edge(s, false);
}

fn slab_insulated(s: &mut Sketch) {
    slab_edge(s, true);
}

fn slab_floating(s: &mut Sketch) {
    s.anchor((0., 0.));
    footing(s, -4., 12., -32.);
    s.concrete(&corners(0., -32., 8., 0.));
    for y in [-26., -15., -4.] {
        s.rebar((5.5, y));
    }
    anchor_bolt(s);
    s.foam(8., -26., 10., 0.);
    s.concrete(&corners(10., -4., 30., 0.));
    s.break_mark(30., -8., 0.);
    s.path(DASHED, &[(30., -4.15), (10., -4.15)]);
    s.gravel(10.4, -8.4, 30., -4.4);
    s.earth(10.4, 30., -8.6);
    s.earth(-28., 0., -8.);
    s.notes(
        [-40., -0.5],
        &[
            ("concrete.slab", (20., -2.)),
            ("anchor", (2.75, -5.)),
            ("vapor", (24., -4.15)),
            ("gravel", (20., -6.5)),
            ("foam.slab", (9., -15.)),
            ("concrete.wall", (6., -22.)),
            ("concrete.footing", (10., -36.)),
        ],
    );
}

fn brick_ledge(s: &mut Sketch) {
    s.anchor((0., 0.));
    footing(s, -10., 12., -32.);
    s.concrete(&corners(-5.5, -32., 8., 0.));
    for y in [-26., -15., -4.] {
        s.rebar((5.5, y));
        s.rebar((-2.5, y));
    }
    anchor_bolt(s);
    s.earth(-28., -5.5, -4.);
    s.earth(8., 30., -29.);
    s.path(DASHED, &[(30., -28.4), (8.6, -28.4), (8.6, -20.)]);
    s.notes(
        [-40., -0.5],
        &[
            ("ledge", (-3.5, -0.2)),
            ("anchor", (2.75, -5.)),
            ("concrete.wall", (6.5, -11.)),
            ("rebar", (5.5, -15.)),
            ("vapor", (18., -28.4)),
            ("concrete.footing", (10., -36.)),
        ],
    );
}

// First floor framing on a foundation. The origin is under the sill plate.

fn sill_and_rim(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.anchor((0., FLOOR_RISE));
    s.line(HEAVY, (0., 0.1), (5.5, 0.1));
    s.lumber(0., 0.2, 5.5, 1.5);
    s.lumber(0., 1.5, 1.5, 10.75);
    s.rect(CUT, 0., 10.75, 30., FLOOR_RISE);
    s.rect(THIN, -0.5, 0., 0., FLOOR_RISE);
    s.line(DASHED, (-0.75, 0.), (-0.75, FLOOR_RISE));
    s.break_mark(30., 1.5, 10.5);
}

fn floor_perpendicular(s: &mut Sketch) {
    sill_and_rim(s);
    s.path(THIN, &[(30., 1.5), (1.5, 1.5), (1.5, 10.75)]);
    s.batt(1.7, 1.7, 5.5, 10.6);
    s.notes(
        [0., FLOOR_RISE],
        &[
            ("subfloor", (24., 11.1)),
            ("joist", (20., 8.)),
            ("batt", (4., 5.5)),
            ("rim", (0.75, 3.8)),
            ("plate.sill", (4.5, 0.8)),
        ],
    );
}

fn floor_parallel(s: &mut Sketch) {
    sill_and_rim(s);
    s.lumber(15.25, 1.5, 16.75, 10.75);
    s.block(1.5, 1.5, 15.25, 10.75);
    s.notes(
        [0., FLOOR_RISE],
        &[
            ("subfloor", (24., 11.1)),
            ("joist", (16., 8.4)),
            ("blocking", (10., 5.)),
            ("rim", (0.75, 3.8)),
            ("plate.sill", (4.5, 0.8)),
        ],
    );
}

fn floor_deck(s: &mut Sketch) {
    sill_and_rim(s);
    s.path(THIN, &[(30., 1.5), (1.5, 1.5), (1.5, 10.75)]);
    s.lumber(-2.3, 1.8, -0.8, 9.);
    s.path(THIN, &[(-26., 1.8), (-2.3, 1.8), (-2.3, 9.), (-26., 9.)]);
    for i in 0..4 {
        let x = -8.2 - 5.7 * f64::from(i);
        s.rect(CUT, x, 9., x + 5.5, 10.);
    }
    s.break_mark(-26., 1.8, 10.);
    s.path(
        HEAVY,
        &[(-0.9, FLOOR_RISE), (-0.9, 9.2), (-2.6, 9.), (-2.6, 8.)],
    );
    for y in [3.6, 7.2] {
        s.line(CUT, (-3., y), (2.4, y));
    }
    s.notes(
        [0., FLOOR_RISE],
        &[
            ("subfloor", (24., 11.1)),
            ("flashing", (-0.9, 10.4)),
            ("deck.boards", (-5., 9.5)),
            ("joist", (20., 5.)),
            ("deck.ledger", (-1.5, 3.)),
        ],
    );
}

fn floor_brick(s: &mut Sketch) {
    sill_and_rim(s);
    s.path(THIN, &[(30., 1.5), (1.5, 1.5), (1.5, 10.75)]);
    s.batt(1.7, 1.7, 5.5, 10.6);
    brick(s, 0., FLOOR_RISE);
    s.path(HEAVY, &[(-5.3, 0.2), (-0.7, 0.2), (-0.7, 7.)]);
    s.notes(
        [0., FLOOR_RISE],
        &[
            ("subfloor", (24., 11.1)),
            ("joist", (20., 8.)),
            ("brick", (-3.5, 6.)),
            ("rim", (0.75, 3.8)),
            ("weep", (-3., 0.2)),
        ],
    );
}

// Walls. The origin is the top of the subfloor.

fn brick(s: &mut Sketch, y0: f64, y1: f64) {
    let q = corners(-5.125, y0, -1.5, y1);
    s.area(CUT, &q);
    s.hatch(&q, 45., 1.6);
    let courses = ((y1 - y0) / 2.6667 - 1e-6).floor() as i32;
    for i in 1..=courses {
        let y = y0 + 2.6667 * f64::from(i);
        s.line(THIN, (-5.125, y), (-1.5, y));
    }
}

fn lap_siding(s: &mut Sketch, back: f64, y0: f64, y1: f64) {
    let mut y = y0;
    while y < y1 - 1e-6 {
        let top = (y + 6.).min(y1);
        let taper = 0.75 - 0.45 * (top - y) / 6.;
        s.area(
            THIN,
            &[
                (back, y),
                (back - 0.75, y),
                (back - taper, top),
                (back, top),
            ],
        );
        y += 6.;
    }
}

fn framed_wall(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.anchor((0., WALL_RISE));
    s.lumber(0., 0., 5.5, 1.5);
    s.lumber(0., 94.125, 5.5, 95.625);
    s.lumber(0., 95.625, 5.5, WALL_RISE);
    s.line(CUT, (0., 1.5), (0., 94.125));
    s.line(CUT, (5.5, 1.5), (5.5, 94.125));
    s.batt(0., 1.7, 5.5, 93.9);
    s.rect(THIN, -0.5, 0., 0., WALL_RISE);
    s.rect(CUT, 5.5, 0.75, 6., WALL_RISE);
    s.rect(CUT, 6., 0.75, 6.6, 6.);
    s.rect(THIN, 6., 0., 30., 0.75);
}

fn wall_notes(s: &mut Sketch, cladding: &[(&str, P)]) {
    let mut upper = vec![("plate.top", (3.5, 95.)), ("gyp", (5.75, 84.))];
    upper.extend_from_slice(cladding);
    s.notes([58., WALL_RISE], &upper);
    s.notes(
        [0., 40.],
        &[
            ("stud.wall", (5.5, 34.)),
            ("batt", (3., 28.)),
            ("sheathing", (-0.25, 20.)),
            ("base", (6.3, 5.)),
            ("plate.bottom", (4., 1.)),
            ("finish.floor", (20., 0.4)),
        ],
    );
}

fn wall_lap(s: &mut Sketch) {
    framed_wall(s);
    s.line(DASHED, (-0.7, 0.), (-0.7, WALL_RISE));
    lap_siding(s, -0.9, 0., WALL_RISE);
    wall_notes(s, &[("siding", (-1.3, 74.)), ("wrb", (-0.7, 66.))]);
}

fn wall_board(s: &mut Sketch) {
    framed_wall(s);
    s.line(DASHED, (-0.7, 0.), (-0.7, WALL_RISE));
    s.rect(CUT, -1.65, 0., -0.9, WALL_RISE);
    s.rect(THIN, -2.4, 0., -1.65, WALL_RISE);
    wall_notes(s, &[("board.batten", (-2., 74.)), ("wrb", (-0.7, 66.))]);
}

fn wall_stucco(s: &mut Sketch) {
    framed_wall(s);
    s.line(DASHED, (-0.7, 0.), (-0.7, WALL_RISE));
    let q = corners(-1.8, 0., -0.9, WALL_RISE);
    s.area(CUT, &q);
    s.hatch(&q, 45., 0.6);
    s.path(HEAVY, &[(-2.1, 0.), (-0.9, 0.), (-0.9, 3.5)]);
    wall_notes(s, &[("stucco", (-1.4, 74.)), ("wrb", (-0.7, 66.))]);
}

fn wall_brick(s: &mut Sketch) {
    framed_wall(s);
    s.line(DASHED, (-0.7, 0.), (-0.7, WALL_RISE));
    brick(s, 0., WALL_RISE);
    for i in 0..6 {
        let y = 8. + 16. * f64::from(i);
        s.path(HEAVY, &[(-3.8, y), (-0.6, y), (-0.6, y + 1.5)]);
    }
    wall_notes(
        s,
        &[
            ("brick", (-3.5, 80.)),
            ("brick.tie", (-1.2, 72.)),
            ("air.gap", (-1.1, 68.)),
            ("wrb", (-0.7, 63.)),
        ],
    );
}

fn wall_foam(s: &mut Sketch) {
    framed_wall(s);
    s.line(DASHED, (-0.65, 0.), (-0.65, WALL_RISE));
    s.foam(-2.8, 0., -0.8, WALL_RISE);
    s.rect(THIN, -3.55, 0., -2.8, WALL_RISE);
    lap_siding(s, -3.55, 0., WALL_RISE);
    wall_notes(
        s,
        &[
            ("siding", (-3.9, 80.)),
            ("furring", (-3.2, 74.)),
            ("foam", (-1.8, 68.)),
            ("wrb", (-0.65, 63.)),
        ],
    );
}

// Upper floor framing. The origin is the top of the wall plates below.

fn upper_common(s: &mut Sketch, rim: f64) {
    s.anchor((0., 0.));
    s.anchor((rim, UPPER_RISE));
    s.lumber(rim, 0., rim + 1.5, 9.25);
    s.rect(CUT, rim, 9.25, 30., UPPER_RISE);
    s.rect(THIN, rim - 0.5, 0., rim, UPPER_RISE);
    s.rect(CUT, 6., -0.5, 30., 0.);
    s.break_mark(30., 0., 9.);
}

fn upper_perpendicular(s: &mut Sketch) {
    upper_common(s, 0.);
    s.path(THIN, &[(30., 0.), (1.5, 0.), (1.5, 9.25)]);
    s.batt(1.7, 0.2, 5.5, 9.1);
    s.notes(
        [0., UPPER_RISE],
        &[
            ("subfloor", (24., 9.6)),
            ("joist", (20., 6.)),
            ("rim", (0.75, 3.)),
            ("ceiling", (22., -0.25)),
        ],
    );
}

fn upper_parallel(s: &mut Sketch) {
    upper_common(s, 0.);
    s.lumber(15.25, 0., 16.75, 9.25);
    s.block(1.5, 0., 15.25, 9.25);
    s.notes(
        [0., UPPER_RISE],
        &[
            ("subfloor", (24., 9.6)),
            ("joist", (16., 7.)),
            ("blocking", (10., 4.)),
            ("ceiling", (22., -0.25)),
        ],
    );
}

fn upper_cantilever(s: &mut Sketch) {
    upper_common(s, -16.);
    s.path(THIN, &[(30., 0.), (-14.5, 0.), (-14.5, 9.25)]);
    s.block(0., 0., 1.5, 9.25);
    s.batt(-14.3, 0.4, -0.2, 9.);
    s.rect(CUT, -16.5, -0.75, -0.5, 0.);
    s.notes(
        [0., UPPER_RISE],
        &[
            ("subfloor", (24., 9.6)),
            ("joist", (20., 6.)),
            ("blocking", (0.9, 4.)),
            ("soffit", (-8., -0.4)),
        ],
    );
}

// Roof edges. The origin is the top of the wall plates.

fn eave_ceiling(s: &mut Sketch) {
    s.rect(CUT, 6., -0.5, 30., 0.);
}

fn roof_layers(s: &mut Sketch, x: [f64; 2], pitch: f64, top: f64) {
    s.slope(CUT, x, pitch, top, 0.6);
    s.slope(THIN, x, pitch, top + 0.6, 0.6);
}

/// Boxed eave with a level soffit back to the wall.
fn eave_box(s: &mut Sketch, tail: f64, bottom: f64, top: f64) {
    s.lumber(tail - 1.5, bottom, tail, top);
    s.rect(CUT, tail - 2.25, bottom - 0.6, tail - 1.5, top + 0.2);
    let middle = (tail - 0.5) * 0.5;
    s.rect(CUT, tail - 1.5, bottom - 0.5, middle - 1., bottom);
    s.rect(CUT, middle + 1., bottom - 0.5, -0.5, bottom);
    s.line(
        DASHED,
        (middle - 1., bottom - 0.25),
        (middle + 1., bottom - 0.25),
    );
    s.rect(THIN, -0.5, bottom - 0.5, 0., 0.);
}

fn eave_rafter(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.area(
        CUT,
        &[
            (-16., -9.75),
            (0., -1.75),
            (0., 0.),
            (3.5, 0.),
            (30., 13.25),
            (30., 21.35),
            (-16., -1.65),
        ],
    );
    roof_layers(s, [-18.6, 30.], 0.5, 6.4);
    eave_box(s, -16., -9.75, -2.5);
    s.path(THIN, &[(30., 5.5), (14.5, 5.5)]);
    s.line(THIN, (5.5, 0.), (30., 0.));
    s.batt(8.5, 0.2, 30., 5.);
    s.line(DASHED, (1., 0.2), (30., 14.7));
    eave_ceiling(s);
    s.notes(
        [0., 24.],
        &[
            ("roofing", (24., 19.4)),
            ("roof.board", (20., 16.7)),
            ("rafter", (26., 16.)),
            ("baffle", (24., 11.7)),
            ("batt", (24., 3.)),
            ("ceiling", (28., -0.25)),
            ("fascia", (-17., -4.)),
            ("soffit", (-4., -10.)),
        ],
    );
}

fn eave_truss(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.rect(CUT, 0., 0., 30., 3.5);
    s.slope(CUT, [-16., 30.], 0.5, 10.1, 3.9);
    s.area(CUT, &[(0., 3.5), (3.5, 3.5), (3.5, 11.85), (0., 10.1)]);
    s.area(
        THIN,
        &[(18., 3.5), (21., 3.5), (30., 16.), (30., 19.5), (28.4, 18.)],
    );
    roof_layers(s, [-18.6, 30.], 0.5, 14.);
    eave_box(s, -16., 2.1, 5.2);
    s.rect(CUT, -0.5, 0., 0., 10.);
    s.batt(3.8, 3.7, 30., 11.6);
    s.line(DASHED, (3.5, 12.4), (30., 23.8));
    eave_ceiling(s);
    s.notes(
        [0., 31.],
        &[
            ("roofing", (24., 26.9)),
            ("roof.board", (20., 24.3)),
            ("truss", (26., 25.)),
            ("baffle", (24., 21.2)),
            ("batt", (26., 7.)),
            ("fascia", (-17., 4.)),
            ("soffit", (-4., 1.9)),
            ("ceiling", (28., -0.25)),
        ],
    );
}

fn eave_open(s: &mut Sketch) {
    const PITCH: f64 = 1. / 3.;
    s.anchor((0., 0.));
    s.area(
        CUT,
        &[
            (-20., -3.2),
            (-18.5, -6.3),
            (-14., -5.83),
            (0., -1.17),
            (0., 0.),
            (3.5, 0.),
            (30., 8.83),
            (30., 14.63),
            (-20., -2.04),
        ],
    );
    roof_layers(s, [-21., 30.], PITCH, 4.63);
    s.block(0., 1.2, 1.5, 4.6);
    s.circle(CUT, (0.75, 3.), 0.7);
    s.path(THIN, &[(30., 5.5), (20., 5.5)]);
    s.line(THIN, (5.5, 0.), (30., 0.));
    s.batt(8.5, 0.2, 30., 4.2);
    s.line(DASHED, (4., 1.), (30., 9.6));
    s.path(HEAVY, &[(-19., -1.), (-21.3, -1.8), (-21.3, -3.4)]);
    eave_ceiling(s);
    s.notes(
        [0., 20.],
        &[
            ("roofing", (24., 13.5)),
            ("roof.board", (18., 11.)),
            ("rafter", (26., 11.)),
            ("baffle", (24., 7.6)),
            ("eave.vent", (0.75, 3.)),
            ("batt", (24., 2.2)),
            ("ceiling", (28., -0.25)),
        ],
    );
}

fn parapet(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.lumber(0., 0., 1.5, 9.25);
    s.path(THIN, &[(30., 0.), (1.5, 0.), (1.5, 9.25)]);
    s.rect(CUT, 0., 9.25, 30., 10.);
    s.lumber(0., 10., 5.5, 11.5);
    s.lumber(0., 31., 5.5, 32.5);
    s.lumber(0., 32.5, 5.5, 34.);
    s.line(CUT, (0., 11.5), (0., 31.));
    s.line(CUT, (5.5, 11.5), (5.5, 31.));
    s.batt(0., 11.7, 5.5, 30.8);
    s.rect(THIN, -0.5, 0., 0., 34.);
    lap_siding(s, -0.9, 0., 33.);
    s.rect(THIN, 5.5, 10., 6., 34.);
    s.foam(6., 10., 30., 13.);
    s.area(
        CUT,
        &[(6., 13.), (30., 13.), (30., 13.5), (10., 15.), (6., 17.5)],
    );
    s.path(HEAVY, &[(30., 13.8), (10., 15.3), (6.3, 17.8), (6.3, 34.)]);
    s.area(
        CUT,
        &[
            (-2.4, 31.5),
            (-2.4, 35.2),
            (7.4, 34.6),
            (7.4, 31.5),
            (7., 31.5),
            (7., 34.2),
            (-2., 34.8),
            (-2., 31.5),
        ],
    );
    s.break_mark(30., 0., 13.);
    s.batt(1.8, 0.3, 30., 6.);
    eave_ceiling(s);
    s.notes(
        [0., 36.],
        &[
            ("coping", (5., 34.7)),
            ("membrane.roof", (6.3, 26.)),
            ("taper", (20., 13.6)),
            ("foam", (24., 11.5)),
            ("roof.board", (27., 9.6)),
            ("joist.roof", (22., 7.5)),
            ("batt", (18., 3.)),
            ("ceiling", (28., -0.25)),
        ],
    );
}

fn gable_rake(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.rect(CUT, 0., 0., 1.5, 10.5);
    s.lumber(0., 0., 1.5, 3.5);
    s.lumber(24., 10.5, 25.5, 14.);
    s.lumber(24., 0., 25.5, 3.5);
    s.rect(CUT, -12., 10.5, 24., 14.);
    s.lumber(-13.5, 10.5, -12., 14.);
    s.rect(CUT, -14.25, 9.8, -13.5, 14.8);
    s.rect(CUT, -14.6, 14., 30., 14.6);
    s.rect(THIN, -14.9, 14.6, 30., 15.2);
    s.path(HEAVY, &[(-12.5, 14.6), (-15.2, 14.6), (-15.2, 12.8)]);
    s.rect(CUT, -13.5, 10., -0.5, 10.5);
    s.rect(THIN, -0.5, 0., 0., 10.);
    lap_siding(s, -0.9, 0., 9.8);
    s.batt(1.8, 0.2, 23.8, 9.);
    eave_ceiling(s);
    s.break_mark(30., 0., 15.);
    s.notes(
        [0., 20.],
        &[
            ("roofing", (24., 14.9)),
            ("roof.board", (20., 14.3)),
            ("lookout", (16., 12.)),
            ("fascia", (-13., 11.5)),
            ("soffit", (-6., 10.2)),
            ("gable.truss", (1.2, 6.)),
            ("batt", (18., 4.)),
            ("ceiling", (28., -0.25)),
        ],
    );
}

// Openings. The origin is the edge of the rough opening at the framing face.

fn opening_wall(s: &mut Sketch, edge: f64, end: f64) {
    let (lo, hi) = (edge.min(end), edge.max(end));
    s.rect(THIN, -0.5, lo, 0., hi);
    s.rect(CUT, 5.5, lo, 6., hi);
    s.line(CUT, (0., lo), (0., hi));
    s.line(CUT, (5.5, lo), (5.5, hi));
    s.line(DASHED, (-0.7, lo), (-0.7, hi));
}

const OPENING_X: f64 = 14.;

/// `up` is -1 for the bottom of an opening, which mirrors the unit.
fn window_unit(s: &mut Sketch, up: f64) {
    let mut part = |pen: Pen, x0: f64, y0: f64, x1: f64, y1: f64| {
        let (a, b) = (y0 * up, y1 * up);
        s.rect(pen, x0, a.min(b), x1, a.max(b));
    };
    part(CUT, -0.8, -2.5, 2.6, -0.5);
    part(CUT, 0.2, -4.4, 1.9, -2.5);
    part(THIN, 0.75, -14., 0.9, -4.);
    part(THIN, 1.25, -14., 1.4, -4.);
    part(SOLID, -0.8, -0.5, -0.65, 1.3);
    for x in [0.4, 1.9] {
        s.circle(LIGHT, (x, -0.25 * up), 0.2);
    }
}

fn window_head(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.lumber(0., 0., 5.5, 1.5);
    s.lumber(0., 1.5, 1.5, 10.75);
    s.lumber(1.5, 1.5, 3., 10.75);
    s.foam(3., 1.5, 5.5, 10.75);
    s.lumber(0., 10.75, 5.5, 12.25);
    opening_wall(s, 0., 18.);
    window_unit(s, 1.);
    s.rect(CUT, -1.9, -0.5, -0.9, 3.);
    s.path(HEAVY, &[(-0.75, 6.), (-0.75, 3.2), (-2.1, 3.), (-2.1, 2.4)]);
    lap_siding(s, -0.9, 3.5, 18.);
    s.rect(CUT, 2.6, -1.25, 6., -0.5);
    s.rect(CUT, 6., -1., 6.7, 2.25);
    s.notes_at(
        OPENING_X,
        [-14., 18.],
        &[
            ("siding", (-1.3, 14.)),
            ("header", (2.3, 7.)),
            ("foam", (4.5, 5.)),
            ("flashing", (-0.75, 4.)),
            ("trim.ext", (-1.4, 1.)),
            ("casing", (6.4, 0.5)),
            ("shim", (1.9, -0.25)),
            ("window", (1.2, -3.4)),
        ],
    );
}

fn window_sill(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.lumber(0., -1.5, 5.5, 0.);
    s.batt(0., -18., 5.5, -1.7);
    opening_wall(s, 0., -18.);
    window_unit(s, -1.);
    s.path(HEAVY, &[(5.2, 1.), (5.2, 0.3), (-0.9, 0.05), (-0.9, -3.)]);
    s.area(
        CUT,
        &[(-3., -0.9), (-3., -0.2), (-0.85, 0.3), (-0.85, -0.9)],
    );
    lap_siding(s, -0.9, -18., -1.);
    s.rect(CUT, 2.6, 0.5, 7.5, 1.25);
    s.rect(CUT, 6., -2.75, 6.7, 0.5);
    s.notes_at(
        OPENING_X,
        [-18., 14.],
        &[
            ("window", (1.2, 3.4)),
            ("window.stool", (7., 0.9)),
            ("window.sill", (4., 0.2)),
            ("trim.ext", (-2., -0.5)),
            ("wrb", (-0.7, -5.)),
            ("siding", (-1.4, -9.)),
            ("batt", (3., -10.)),
            ("gyp", (5.75, -14.)),
        ],
    );
}

fn window_jamb(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.lumber(0., 0., 5.5, 1.5);
    s.lumber(0., 1.5, 5.5, 3.);
    s.batt(0., 3.2, 5.5, 18.);
    opening_wall(s, 0., 18.);
    window_unit(s, 1.);
    s.rect(CUT, -1.9, -0.5, -0.9, 3.);
    s.circle(SOLID, (-1.4, 3.25), 0.22);
    s.rect(CUT, -1.7, 3.5, -0.9, 18.);
    s.rect(CUT, 2.6, -1.25, 6., -0.5);
    s.rect(CUT, 6., -1., 6.7, 2.25);
    s.notes_at(
        OPENING_X,
        [-14., 18.],
        &[
            ("siding", (-1.3, 14.)),
            ("batt", (3., 9.)),
            ("sealant", (-1.4, 3.25)),
            ("stud.jack", (4., 2.)),
            ("trim.ext", (-1.4, 1.)),
            ("casing", (6.4, 0.5)),
            ("shim", (1.9, -0.25)),
            ("window", (1.2, -3.4)),
        ],
    );
}

/// Frame with an inswing panel that closes against the stop.
fn door_unit(s: &mut Sketch) {
    s.area(
        CUT,
        &[
            (-0.6, -0.5),
            (6., -0.5),
            (6., -1.25),
            (4., -1.25),
            (4., -1.85),
            (-0.6, -1.85),
        ],
    );
    s.rect(CUT, 4.1, -14., 5.85, -1.4);
    s.circle(LIGHT, (4.05, -1.6), 0.2);
    for x in [1., 4.5] {
        s.circle(LIGHT, (x, -0.25), 0.2);
    }
}

fn door_head(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.lumber(0., 0., 5.5, 1.5);
    s.lumber(0., 1.5, 1.5, 10.75);
    s.lumber(1.5, 1.5, 3., 10.75);
    s.foam(3., 1.5, 5.5, 10.75);
    s.lumber(0., 10.75, 5.5, 12.25);
    opening_wall(s, 0., 18.);
    door_unit(s);
    s.rect(CUT, -1.9, -1., -0.9, 3.);
    s.path(HEAVY, &[(-0.75, 6.), (-0.75, 3.2), (-2.1, 3.), (-2.1, 2.4)]);
    lap_siding(s, -0.9, 3.5, 18.);
    s.rect(CUT, 6., -1., 6.7, 2.25);
    s.notes_at(
        OPENING_X,
        [-14., 18.],
        &[
            ("siding", (-1.3, 14.)),
            ("header", (2.3, 7.)),
            ("flashing", (-0.75, 4.)),
            ("trim.ext", (-1.4, 1.)),
            ("casing", (6.4, 0.5)),
            ("shim", (4.5, -0.25)),
            ("door.frame", (3., -1.2)),
            ("door", (5., -8.)),
        ],
    );
}

fn door_jamb(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.lumber(0., 0., 5.5, 1.5);
    s.lumber(0., 1.5, 5.5, 3.);
    s.batt(0., 3.2, 5.5, 18.);
    opening_wall(s, 0., 18.);
    door_unit(s);
    s.rect(CUT, -1.9, -1., -0.9, 3.);
    s.circle(SOLID, (-1.4, 3.25), 0.22);
    s.rect(CUT, -1.7, 3.5, -0.9, 18.);
    s.rect(CUT, 6., -1., 6.7, 2.25);
    s.notes_at(
        OPENING_X,
        [-14., 18.],
        &[
            ("siding", (-1.3, 14.)),
            ("batt", (3., 9.)),
            ("sealant", (-1.4, 3.25)),
            ("stud.jack", (4., 2.)),
            ("casing", (6.4, 0.5)),
            ("shim", (4.5, -0.25)),
            ("door.frame", (3., -1.2)),
            ("door", (5., -8.)),
        ],
    );
}

fn door_sill(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.rect(CUT, 0., -0.75, 12., 0.);
    s.lumber(0., -10., 1.5, -0.75);
    s.path(THIN, &[(12., -10.), (1.5, -10.), (1.5, -0.75)]);
    s.rect(THIN, -0.5, -10., 0., -0.05);
    s.path(HEAVY, &[(5.8, 0.9), (5.8, 0.15), (-0.7, 0.05), (-0.7, -4.)]);
    s.area(
        CUT,
        &[(-2.4, 0.2), (-2.4, 0.5), (3.6, 1.1), (5.6, 1.1), (5.6, 0.2)],
    );
    s.rect(CUT, 4.1, 1.35, 5.85, 14.);
    s.curve(CUT, &[(4.3, 1.35), (4.6, 1.1), (5., 1.35), (5.4, 1.1)]);
    s.lumber(-2.3, -8.5, -0.8, -1.3);
    s.rect(CUT, -8., -1.3, -2.5, -0.3);
    s.rect(THIN, 6., 0., 12., 0.75);
    s.notes_at(
        OPENING_X,
        [-10., 14.],
        &[
            ("door", (5., 8.)),
            ("threshold", (2., 0.7)),
            ("finish.floor", (9., 0.4)),
            ("subfloor", (10., -0.4)),
            ("flashing", (-0.7, -1.)),
            ("deck.ledger", (-1.5, -5.)),
            ("rim", (0.75, -7.)),
        ],
    );
}

// Interior details. The origin is on the floor at the framing or wall face.

fn partition(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.anchor((0., WALL_RISE));
    s.lumber(0., 0., 3.5, 1.5);
    s.lumber(0., 94.125, 3.5, 95.625);
    s.lumber(0., 95.625, 3.5, WALL_RISE);
    for x in [0., 3.5] {
        s.line(CUT, (x, 1.5), (x, 94.125));
    }
    s.block(0., 46., 3.5, 47.5);
    for (x, side) in [(0., -1.), (3.5, 1.)] {
        let layer = |a: f64, b: f64| {
            let (a, b) = (x + side * a, x + side * b);
            [a.min(b), a.max(b)]
        };
        let [a, b] = layer(0., 0.5);
        s.rect(CUT, a, 0.75, b, WALL_RISE);
        let [a, b] = layer(0.5, 1.1);
        s.rect(CUT, a, 0.75, b, 6.);
        let [a, b] = layer(0.5, 24.);
        s.rect(THIN, a, 0., b, 0.75);
    }
    s.notes(
        [58., WALL_RISE],
        &[("plate.top", (3., 95.)), ("gyp", (3.75, 84.))],
    );
    s.notes(
        [0., 50.],
        &[
            ("blocking", (2., 46.8)),
            ("stud.int", (3.5, 34.)),
            ("base", (4.4, 5.)),
            ("plate.bottom", (3., 1.)),
            ("finish.floor", (20., 0.4)),
        ],
    );
}

fn stair(s: &mut Sketch) {
    const RISE: f64 = 7.5;
    const RUN: f64 = 10.;
    s.anchor((0., 0.));
    s.rect(CUT, -20., -0.75, 40., 0.);
    let mut cut = vec![(9., 0.), (0., 0.)];
    for i in 0..4 {
        let (x, y) = (RUN * f64::from(i), RISE * f64::from(i + 1));
        cut.extend([(x, y - 1.), (x + RUN, y - 1.)]);
        s.rect(CUT, x - 0.75, y - RISE, x, y - 1.);
        s.rect(CUT, x - 1.75, y - 1., x + RUN - 0.75, y);
        s.circle(SOLID, (x - 1.75, y - 0.5), 0.45);
    }
    cut.push((40., 23.25));
    s.area(THIN, &cut);
    // The rail runs parallel to the nosings.
    let rail = |x: f64| 0.75 * (x + 1.75) + RISE + 36.;
    s.area(
        CUT,
        &[
            (-8., rail(-8.) - 1.),
            (38., rail(38.) - 1.),
            (38., rail(38.) + 1.),
            (-8., rail(-8.) + 1.),
        ],
    );
    for i in 0..4 {
        let x = RUN * f64::from(i) + 4.;
        s.line(LIGHT, (x, RISE * f64::from(i + 1)), (x, rail(x) - 1.));
    }
    s.notes_at(
        46.,
        [0., 76.],
        &[
            ("guard", (30., rail(30.))),
            ("nosing", (28.25, 29.5)),
            ("stair.tread", (24., 22.)),
            ("stair.riser", (19.6, 18.)),
            ("stair.stringer", (26., 15.)),
            ("subfloor", (36., -0.4)),
        ],
    );
}

fn cabinets_section(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.rect(CUT, -0.5, 0., 0., 96.);
    s.line(CUT, (-4., 0.), (-4., 96.));
    s.line(THIN, (-0.5, 0.), (-0.5, 96.));
    s.rect(CUT, -4., -0.75, 30., 0.);
    for (a, b) in [(31., 34.5), (54., 57.5), (80.5, 84.)] {
        s.lumber(-2., a, -0.5, b);
    }
    // Base cabinet with a drawer over a door.
    s.rect(CUT, 0., 4., 23.25, 34.5);
    s.rect(THIN, 0., 0., 20.5, 4.);
    s.rect(THIN, 0.25, 4.75, 22.5, 33.75);
    s.rect(CUT, 23.25, 28.2, 24., 34.2);
    s.rect(CUT, 23.25, 4.2, 24., 28.);
    s.rect(THIN, 2., 29., 23.25, 33.);
    s.line(THIN, (0.25, 17.), (16., 17.));
    s.rect(CUT, 0., 34.5, 25.5, 36.);
    s.rect(CUT, 0., 36., 0.4, 54.);
    s.rect(CUT, 0., 54., 11.25, 84.);
    s.rect(THIN, 0.25, 54.75, 10.5, 83.25);
    s.rect(CUT, 11.25, 54.2, 12., 83.8);
    for y in [64., 74.] {
        s.line(CUT, (0.25, y), (10., y));
    }
    s.notes(
        [0., 90.],
        &[
            ("blocking", (-1., 82.)),
            ("cabinet.wall", (6., 78.)),
            ("splash", (0.3, 46.)),
            ("counter", (18., 35.3)),
            ("cabinet.base", (18., 24.)),
            ("finish.floor", (28., -0.3)),
        ],
    );
}

fn shower_curb(s: &mut Sketch) {
    s.anchor((0., 0.));
    s.rect(CUT, -14., -0.75, 30., 0.);
    for y in [0., 1.5, 3.] {
        s.lumber(0., y, 3.5, y + 1.5);
    }
    // Shower base slopes away from the curb, toward the drain.
    s.area(CUT, &[(4., 0.), (30., 0.), (30., 0.8), (4., 1.5)]);
    s.aggregate(&[(4., 0.), (30., 0.), (30., 0.8), (4., 1.5)]);
    s.path(
        HEAVY,
        &[
            (30., 1.),
            (4.2, 1.7),
            (4.2, 4.8),
            (-0.3, 5.1),
            (-0.3, 0.1),
            (-5., 0.1),
        ],
    );
    s.slope(CUT, [4.8, 30.], -0.0271, 2.05, 0.4);
    s.rect(CUT, 4.4, 1.9, 4.8, 4.9);
    s.area(CUT, &[(-1.2, 5.3), (5.2, 4.9), (5.2, 5.5), (-1.2, 5.9)]);
    s.rect(CUT, -0.9, 0.5, -0.5, 5.2);
    s.rect(CUT, -14., 0.1, -0.9, 0.5);
    s.rect(LIGHT, 1.4, 5.8, 1.8, 24.);
    s.break_mark(30., -0.75, 2.);
    s.notes(
        [-1., 20.],
        &[
            ("tile", (4.6, 4.)),
            ("curb", (2.5, 2.8)),
            ("membrane.wet", (18., 1.4)),
            ("mortar", (24., 0.4)),
            ("subfloor", (27., -0.4)),
        ],
    );
}

// Drafting symbols, sized for plans at a quarter inch to the foot.

fn dot(s: &mut Sketch, at: P, r: f64) {
    s.circle(SOLID, at, r);
}

fn bubble(s: &mut Sketch, upper: &str, lower: &str) {
    s.circle(CUT, (0., 0.), 9.);
    s.line(THIN, (-9., 0.), (9., 0.));
    s.centered(upper, (0., 4.2), 5.);
    s.centered(&macro_text(lower), (0., -3.6), 4.);
}

fn north_arrow(s: &mut Sketch) {
    s.circle(CUT, (0., 0.), 12.);
    s.area(SOLID, &[(0., 12.), (0., -4.), (-6., -10.4)]);
    s.area(CUT, &[(0., 12.), (0., -4.), (6., -10.4)]);
    s.centered("N", (0., 17.), 7.);
}

fn section_mark(s: &mut Sketch) {
    let (a, b) = (polar((0., 0.), 9., 45.), polar((0., 0.), 9., -45.));
    s.area(SOLID, &[a, (9. * 2_f64.sqrt(), 0.), b, (9., 0.)]);
    bubble(s, "1", "sheet.sections");
    s.path(HEAVY, &[(0., -9.), (0., -30.)]);
}

fn detail_mark(s: &mut Sketch) {
    bubble(s, "1", "sheet.details");
    s.line(THIN, (9., 0.), (24., 0.));
    let q = rounded(24., -14., 64., 14., 5.);
    s.area(
        Pen {
            weight: 2.,
            ..DASHED
        },
        &q,
    );
}

fn rounded(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Vec<P> {
    [
        (x1 - r, y1 - r, 0.),
        (x0 + r, y1 - r, 90.),
        (x0 + r, y0 + r, 180.),
        (x1 - r, y0 + r, 270.),
    ]
    .into_iter()
    .flat_map(|(x, y, start)| (0..=4).map(move |i| polar((x, y), r, start + 22.5 * f64::from(i))))
    .collect()
}

fn elevation_mark(s: &mut Sketch) {
    s.area(
        SOLID,
        &[
            polar((0., 0.), 9., 135.),
            (0., 9. * 2_f64.sqrt()),
            polar((0., 0.), 9., 45.),
            (0., 9.),
        ],
    );
    bubble(s, "1", "sheet.elevations");
}

fn interior_elevations(s: &mut Sketch) {
    s.area(CUT, &polygon((0., 0.), 16., 4, 0.));
    s.circle(
        Pen {
            fill: c"#ffffff",
            ..CUT
        },
        (0., 0.),
        8.,
    );
    s.centered(&macro_text("sheet.elevations"), (0., 0.), 4.);
    for (value, x, y) in [
        ("1", 0., 11.),
        ("2", 11., 0.),
        ("3", 0., -11.),
        ("4", -11., 0.),
    ] {
        s.centered(value, (x, y), 3.5);
    }
}

fn grid_bubble(s: &mut Sketch) {
    s.circle(CUT, (0., 0.), 9.);
    s.centered("A", (0., 0.), 7.);
    s.line(CENTER, (0., -9.), (0., -72.));
}

fn level_mark(s: &mut Sketch) {
    s.circle(CUT, (0., 0.), 4.);
    for start in [0., 180.] {
        let mut quarter: Vec<P> = (0..=6)
            .map(|i| polar((0., 0.), 4., start + 15. * f64::from(i)))
            .collect();
        quarter.push((0., 0.));
        s.area(SOLID, &quarter);
    }
    s.line(CENTER, (4., 0.), (72., 0.));
    s.note(&macro_text("level.main"), (10., 8.5), 6., c"");
    s.note("0'-0\"", (10., -1.5), 5., c"");
}

fn revision_mark(s: &mut Sketch) {
    s.area(CUT, &polygon((0., 0.), 9., 3, 90.));
    s.centered("1", (0., -0.5), 6.);
}

fn break_line(s: &mut Sketch) {
    s.path(
        CUT,
        &[
            (-48., 0.),
            (-4., 0.),
            (-2., 6.),
            (2., -6.),
            (4., 0.),
            (48., 0.),
        ],
    );
}

fn center_mark(s: &mut Sketch) {
    s.line(CENTER, (0., -48.), (0., 48.));
    s.centered("%centerline%", (0., 53.), 7.);
}

fn match_line(s: &mut Sketch) {
    s.line(
        Pen {
            weight: 4.,
            dash: c"center",
            ..THIN
        },
        (-72., 0.),
        (72., 0.),
    );
    s.centered("MATCH LINE", (0., 7.), 6.);
    s.centered(
        &format!("SEE SHEET {}", macro_text("sheet.plans")),
        (0., -7.),
        5.,
    );
}

fn slope_arrow(s: &mut Sketch) {
    s.line(CUT, (-24., 0.), (16., 0.));
    s.area(SOLID, &[(24., 0.), (15., 2.8), (15., -2.8)]);
    s.centered("SLOPE", (-4., 5.5), 6.);
    s.centered("2%", (-4., -5.5), 6.);
}

fn pitch_mark(s: &mut Sketch) {
    s.path(CUT, &[(0., 0.), (24., 12.), (0., 12.), (0., 0.)]);
    s.centered("12", (12., 17.), 6.);
    s.centered("6", (-5., 6.), 6.);
}

fn scale_bar(s: &mut Sketch) {
    for (i, (a, b)) in [(0., 24.), (24., 48.), (48., 96.), (96., 192.)]
        .into_iter()
        .enumerate()
    {
        s.rect(if i % 2 == 0 { SOLID } else { CUT }, a, 0., b, 4.);
    }
    for (x, value) in [
        (0., "0"),
        (24., "2"),
        (48., "4"),
        (96., "8"),
        (192., "16 FT"),
    ] {
        s.line(THIN, (x, 4.), (x, 6.));
        s.centered(value, (x, 11.), 6.);
    }
}

fn door_tag(s: &mut Sketch) {
    s.circle(CUT, (0., 0.), 8.);
    s.centered("101", (0., 0.), 6.);
}

fn window_tag(s: &mut Sketch) {
    s.area(CUT, &polygon((0., 0.), 9., 6, 0.));
    s.centered("W1", (0., 0.), 6.);
}

fn wall_tag(s: &mut Sketch) {
    s.area(CUT, &polygon((0., 0.), 9., 4, 0.));
    s.centered("A", (0., 0.), 6.);
}

fn room_tag(s: &mut Sketch) {
    s.centered("ROOM NAME", (0., 9.), 7.);
    s.rect(CUT, -12., -8., 12., 3.);
    s.centered("101", (0., -2.5), 6.);
}

fn key_note(s: &mut Sketch) {
    s.area(CUT, &rounded(-8., -5.5, 8., 5.5, 2.));
    s.centered("1", (0., 0.), 6.);
    s.line(THIN, (8., 0.), (28., 0.));
    dot(s, (28., 0.), 1.);
}

fn drawing_title(s: &mut Sketch) {
    bubble(s, "1", "sheet.details");
    s.line(HEAVY, (9., 0.), (120., 0.));
    s.note("DRAWING TITLE", (13., 11.), 8., c"")
        .set_flag(c"bold", true);
    s.note(&macro_text("scale.detail"), (13., -2.), 5., c"");
}

fn spot_elevation(s: &mut Sketch) {
    s.line(CUT, (-4., 0.), (4., 0.));
    s.line(CUT, (0., -4.), (0., 4.));
    s.note("EL. 100.0", (6., 7.), 5., c"");
}

fn material_legend(s: &mut Sketch) {
    const NAMES: [&str; 10] = [
        "CONCRETE",
        "EARTH",
        "GRAVEL",
        "FRAMING LUMBER",
        "BLOCKING",
        "FINISH WOOD",
        "BRICK",
        "BATT INSULATION",
        "RIGID INSULATION",
        "STEEL",
    ];
    s.note("MATERIAL LEGEND", (0., 9.), 6., c"")
        .set_flag(c"bold", true);
    for (i, name) in NAMES.into_iter().enumerate() {
        let (x0, y1) = (0., -14. * i as f64);
        let (x1, y0) = (24., y1 - 10.);
        let q = corners(x0, y0, x1, y1);
        match i {
            0 => s.aggregate(&q),
            1 => s.earth(x0, x1, y1 - 3.),
            2 => s.gravel(x0, y0, x1, y1),
            3 => s.lumber(x0, y0, x1, y1),
            4 => s.block(x0, y0, x1, y1),
            5 => {
                for k in 1..5 {
                    let y = y0 + 2. * f64::from(k);
                    s.curve(LIGHT, &[(x0, y), (6., y + 0.7), (15., y - 0.7), (x1, y)]);
                }
            }
            6 => s.hatch(&q, 45., 2.),
            7 => s.batt(x0, y0, x1, y1),
            8 => {
                s.hatch(&q, 45., 2.);
                s.hatch(&q, -45., 2.);
            }
            _ => {
                for k in 0..3 {
                    let x = 2. + 8. * f64::from(k);
                    s.line(LIGHT, (x, y0), (x + 5., y1));
                    s.line(LIGHT, (x + 1., y0), (x + 6., y1));
                }
            }
        }
        s.rect(CUT, x0, y0, x1, y1);
        s.note(name, (30., y1 - 2.), 5., c"");
    }
}

// Site and utility symbols. The origin is the location of the feature.

fn lettered(s: &mut Sketch, value: &str) {
    s.circle(CUT, (0., 0.), 7.);
    s.centered(value, (0., 0.), 5.);
}

fn property_corner(s: &mut Sketch) {
    s.circle(CUT, (0., 0.), 4.);
    dot(s, (0., 0.), 1.2);
    s.note("PROPERTY CORNER", (7., 3.), 5., c"");
}

fn benchmark(s: &mut Sketch) {
    s.circle(CUT, (0., 0.), 6.);
    s.area(SOLID, &[(0., 0.), (6., 0.), (4.24, 4.24), (0., 6.)]);
    s.area(SOLID, &[(0., 0.), (-6., 0.), (-4.24, -4.24), (0., -6.)]);
    s.note("BENCHMARK", (9., 3.), 5., c"");
}

fn water_meter(s: &mut Sketch) {
    lettered(s, "WM");
}

fn gas_meter(s: &mut Sketch) {
    lettered(s, "GM");
}

fn electric_meter(s: &mut Sketch) {
    lettered(s, "EM");
}

fn utility_pole(s: &mut Sketch) {
    dot(s, (0., 0.), 4.);
    s.line(CUT, (-12., 0.), (12., 0.));
    s.centered("PP", (0., 9.), 5.);
}

fn cleanout(s: &mut Sketch) {
    s.circle(CUT, (0., 0.), 4.);
    s.line(THIN, (-2.8, -2.8), (2.8, 2.8));
    s.line(THIN, (-2.8, 2.8), (2.8, -2.8));
    s.note("CO", (7., 3.), 5., c"");
}

fn catch_basin(s: &mut Sketch) {
    s.rect(CUT, -9., -9., 9., 9.);
    for i in 0..5 {
        let x = -6. + 3. * f64::from(i);
        s.line(THIN, (x, -7.), (x, 7.));
    }
    s.note("CB", (12., 3.), 5., c"");
}

fn hose_bibb(s: &mut Sketch) {
    s.line(CUT, (0., 0.), (0., 6.));
    s.area(SOLID, &[(-3., 6.), (3., 6.), (0., 10.)]);
    s.note("HB", (5., 10.), 5., c"");
}

fn downspout(s: &mut Sketch) {
    s.rect(CUT, -2., 0., 2., 3.);
    s.line(THIN, (0., 3.), (0., 14.));
    s.area(SOLID, &[(0., 18.), (-1.8, 13.), (1.8, 13.)]);
    s.note("DS", (5., 9.), 5., c"");
}

fn tree_outline(s: &mut Sketch, pen: Pen) {
    let edge: Vec<P> = (0..24)
        .map(|i| {
            polar(
                (0., 0.),
                if i % 2 == 0 { 48. } else { 42. },
                15. * f64::from(i),
            )
        })
        .collect();
    s.shape(c"spline", pen, &edge).set_flag(c"closed", true);
}

fn tree_existing(s: &mut Sketch) {
    tree_outline(s, CUT);
    dot(s, (0., 0.), 3.);
    s.centered("EXISTING TREE", (0., -54.), 6.);
}

fn tree_removed(s: &mut Sketch) {
    tree_outline(s, DASHED);
    s.line(CUT, (-30., -30.), (30., 30.));
    s.line(CUT, (-30., 30.), (30., -30.));
    s.centered("REMOVE TREE", (0., -54.), 6.);
}

fn drainage_arrow(s: &mut Sketch) {
    s.curve(
        CUT,
        &[
            (-30., 0.),
            (-22., 3.),
            (-12., -3.),
            (-2., 3.),
            (8., -1.),
            (16., 0.),
        ],
    );
    s.area(SOLID, &[(24., 0.), (15., 2.8), (15., -2.8)]);
    s.centered("DRAINAGE", (-4., 9.), 6.);
}

fn silt_fence(s: &mut Sketch) {
    s.line(CUT, (0., 0.), (120., 0.));
    for i in 0..=5 {
        let x = 24. * f64::from(i);
        s.rect(SOLID, x - 1., -3., x + 1., 3.);
    }
    s.centered("SILT FENCE", (60., 8.), 6.);
}

struct Detail {
    /// Part of the saved plan. Never reuse a key for another drawing.
    key: &'static str,
    name: &'static str,
    draw: fn(&mut Sketch),
}

const fn detail(key: &'static str, name: &'static str, draw: fn(&mut Sketch)) -> Detail {
    Detail { key, name, draw }
}

struct Family {
    key: &'static str,
    name: &'static str,
    /// Starts the names of its details, which keeps them together in lists.
    prefix: &'static str,
    hint: &'static str,
    /// Macro with the letter of the detail numbers, and the title's top right.
    title: Option<(&'static str, P)>,
    details: &'static [Detail],
}

const FAMILIES: &[Family] = &[
    Family {
        key: "foundation",
        name: "Foundation sections",
        prefix: "Foundation",
        hint:
            "Anchor: top of foundation at the exterior framing face. Floor sections stack on top.",
        title: Some(("series.foundation", (TITLE_X, 0.))),
        details: &[
            detail(
                "crawl-concrete",
                "Crawl space, concrete wall",
                crawl_concrete,
            ),
            detail("crawl-block", "Crawl space, block wall", crawl_block),
            detail("basement", "Basement wall and slab", basement),
            detail("slab-monolithic", "Thickened slab edge", slab_monolithic),
            detail("slab-insulated", "Insulated slab edge", slab_insulated),
            detail("slab-floating", "Stem wall with slab", slab_floating),
            detail("brick-ledge", "Wall with veneer ledge", brick_ledge),
        ],
    },
    Family {
        key: "floor",
        name: "First floor framing sections",
        prefix: "Floor",
        hint: "Anchor: top of foundation. Every section rises 11 1/2\" to the wall anchor.",
        title: Some(("series.floor", (TITLE_X, FLOOR_RISE))),
        details: &[
            detail(
                "perpendicular",
                "Joists bearing on sill",
                floor_perpendicular,
            ),
            detail("parallel", "Joists parallel to wall", floor_parallel),
            detail("deck", "Deck ledger at rim", floor_deck),
            detail("brick", "Brick veneer at rim", floor_brick),
        ],
    },
    Family {
        key: "wall",
        name: "Exterior wall sections",
        prefix: "Wall",
        hint: "Anchor: top of subfloor. Every section rises 97 1/8\" to the top of the plates.",
        title: Some(("series.wall", (TITLE_X, WALL_RISE))),
        details: &[
            detail("lap", "Lap siding", wall_lap),
            detail("board-batten", "Board and batten", wall_board),
            detail("stucco", "Stucco", wall_stucco),
            detail("brick", "Brick veneer", wall_brick),
            detail("exterior-foam", "Exterior insulation", wall_foam),
        ],
    },
    Family {
        key: "upper",
        name: "Upper floor framing sections",
        prefix: "Upper floor",
        hint: "Anchor: top of wall plates. Every section rises 10\" to the next wall anchor.",
        title: Some(("series.upper", (TITLE_X, UPPER_RISE))),
        details: &[
            detail(
                "perpendicular",
                "Joists bearing on wall",
                upper_perpendicular,
            ),
            detail("parallel", "Joists parallel to wall", upper_parallel),
            detail("cantilever", "Cantilevered floor", upper_cantilever),
        ],
    },
    Family {
        key: "roof",
        name: "Roof edge sections",
        prefix: "Roof",
        hint: "Anchor: top of wall plates at the exterior framing face.",
        title: Some(("series.roof", (TITLE_X, 20.))),
        details: &[
            detail("eave-rafter", "Rafter with boxed eave", eave_rafter),
            detail("eave-truss", "Raised heel truss", eave_truss),
            detail("eave-open", "Exposed rafter tail", eave_open),
            detail("parapet", "Low slope with parapet", parapet),
            detail("rake", "Gable rake overhang", gable_rake),
        ],
    },
    Family {
        key: "opening",
        name: "Window and door details",
        prefix: "Opening",
        hint: "Anchor: edge of the rough opening at the exterior framing face.",
        title: Some(("series.opening", (OPENING_TITLE_X, 12.))),
        details: &[
            detail("window-head", "Window head", window_head),
            detail("window-jamb", "Window jamb plan", window_jamb),
            detail("window-sill", "Window sill", window_sill),
            detail("door-head", "Exterior door head", door_head),
            detail("door-jamb", "Exterior door jamb plan", door_jamb),
            detail("door-sill", "Exterior door sill", door_sill),
        ],
    },
    Family {
        key: "interior",
        name: "Interior sections",
        prefix: "Interior",
        hint: "Anchor: floor line at the framing, wall or first riser face.",
        title: Some(("series.interior", (TITLE_X, 12.))),
        details: &[
            detail("partition", "Stud partition", partition),
            detail("stair", "Stair and handrail", stair),
            detail("cabinets", "Base and wall cabinets", cabinets_section),
            detail("shower-curb", "Shower curb", shower_curb),
        ],
    },
    Family {
        key: "symbol",
        name: "Drafting symbols",
        prefix: "Symbol",
        hint: "Marks, tags, title and legend sized for plans at 1/4\" to the foot.",
        title: None,
        details: &[
            detail("north", "North arrow", north_arrow),
            detail("section", "Section mark", section_mark),
            detail("detail", "Detail callout", detail_mark),
            detail("elevation", "Exterior elevation mark", elevation_mark),
            detail(
                "interior-elevation",
                "Interior elevation marks",
                interior_elevations,
            ),
            detail("grid", "Grid bubble", grid_bubble),
            detail("level", "Level mark", level_mark),
            detail("revision", "Revision triangle", revision_mark),
            detail("break", "Break line", break_line),
            detail("center", "Centerline", center_mark),
            detail("match", "Match line", match_line),
            detail("slope", "Slope arrow", slope_arrow),
            detail("pitch", "Roof pitch mark", pitch_mark),
            detail("scale-bar", "Graphic scale", scale_bar),
            detail("door-tag", "Door tag", door_tag),
            detail("window-tag", "Window tag", window_tag),
            detail("wall-tag", "Wall type tag", wall_tag),
            detail("room-tag", "Room tag", room_tag),
            detail("key-note", "Key note with leader", key_note),
            detail("title", "Drawing title", drawing_title),
            detail("spot", "Spot elevation", spot_elevation),
            detail("materials", "Material legend", material_legend),
        ],
    },
    Family {
        key: "site",
        name: "Site and utility symbols",
        prefix: "Site",
        hint: "Survey, utility, drainage and tree symbols centered on the feature.",
        title: None,
        details: &[
            detail("corner", "Property corner", property_corner),
            detail("benchmark", "Benchmark", benchmark),
            detail("water", "Water meter", water_meter),
            detail("gas", "Gas meter", gas_meter),
            detail("electric", "Electric meter", electric_meter),
            detail("pole", "Utility pole", utility_pole),
            detail("cleanout", "Sewer cleanout", cleanout),
            detail("basin", "Catch basin", catch_basin),
            detail("hose", "Hose bibb", hose_bibb),
            detail("downspout", "Downspout", downspout),
            detail("tree", "Existing tree", tree_existing),
            detail("tree-remove", "Tree to remove", tree_removed),
            detail("drainage", "Drainage flow", drainage_arrow),
            detail("silt-fence", "Silt fence", silt_fence),
        ],
    },
];

impl Family {
    fn key(&self, detail: &Detail) -> CString {
        text(&format!("hc.{}.{}", self.key, detail.key))
    }

    fn sketch(&self, index: usize) -> Sketch {
        let detail = &self.details[index];
        let mut s = Sketch::new();
        (detail.draw)(&mut s);
        if let Some((series, at)) = self.title {
            s.title(series, index + 1, detail.name, at);
        }
        s
    }

    fn missing<'a>(&'a self, installed: &'a HashSet<&CStr>) -> impl Iterator<Item = usize> + 'a {
        (0..self.details.len())
            .filter(move |&i| !installed.contains(self.key(&self.details[i]).as_c_str()))
    }
}

fn installed_keys(drawing: PlanRef<'_>) -> HashSet<&CStr> {
    drawing
        .field(c"cadBlockDefs")
        .children()
        .map(|def| def.text(DETAIL_KEY))
        .filter(|key| !key.is_empty())
        .collect()
}

#[derive(Debug, PartialEq)]
enum InstallError {
    /// The plan has other data where the definitions or macros belong.
    Unsuitable,
    TooManyDefinitions,
    TooManyMacros,
}

impl InstallError {
    fn message(&self) -> &'static [u16] {
        match self {
            Self::Unsuitable => {
                wide_str!("This plan cannot store the example details. Nothing was added.")
            }
            Self::TooManyDefinitions => {
                wide_str!("The plan has too many CAD blocks and details. Delete unused ones first.")
            }
            Self::TooManyMacros => {
                wide_str!("The plan has too many text macros for the example notes. Delete unused macros first.")
            }
        }
    }
}

/// Names of our macros in these notes, without the prefix.
fn used_macros(texts: PlanRef<'_>, used: &mut HashSet<&'static str>) {
    for row in texts.children() {
        let value = row.text(c"text").to_string_lossy();
        for word in value
            .split('%')
            .filter_map(|s| s.strip_prefix(MACRO_PREFIX))
        {
            used.extend(MACROS.iter().map(|m| m.0).filter(|&name| name == word));
        }
    }
}

/// Add the missing details of these families. Existing definitions and
/// macros are never changed. All checks come before the first edit.
fn install(mut drawing: PlanEdit<'_>, families: &[Family]) -> Result<usize, InstallError> {
    let plan = drawing.view();
    let defs = plan.field(c"cadBlockDefs");
    let macros = plan.settings().field(c"textMacros");
    if plan.settings().kind() != OBJECT
        || (plan.has(c"cadBlockDefs") && defs.kind() != ARRAY)
        || (plan.settings().has(c"textMacros") && macros.kind() != ARRAY)
    {
        return Err(InstallError::Unsuitable);
    }
    let installed = installed_keys(plan);
    let mut names: HashSet<CString> = defs
        .children()
        .map(|def| def.text(c"name").to_owned())
        .collect();
    let mut used = HashSet::new();
    let mut rows = Vec::new();
    for family in families {
        for i in family.missing(&installed) {
            let sketch = family.sketch(i);
            used_macros(sketch.texts.view(), &mut used);
            let base = format!("{}: {}", family.prefix, family.details[i].name);
            let name = (1..)
                .map(|n| {
                    text(&if n == 1 {
                        base.clone()
                    } else {
                        format!("{base} {n}")
                    })
                })
                .find(|name| !names.contains(name))
                .expect("unlimited names");
            names.insert(name.clone());
            rows.push((family.key(&family.details[i]), name, sketch));
        }
    }
    let wording: Vec<_> = MACROS
        .iter()
        .filter(|(name, _)| used.contains(name))
        .map(|&(name, value)| (text(&format!("{MACRO_PREFIX}{name}")), text(value)))
        .filter(|(name, _)| !macros.children().any(|m| m.is(c"name", name)))
        .collect();
    if rows.is_empty() {
        return Ok(0);
    }
    if defs.count() as usize + rows.len() > MAX_DEFINITIONS {
        return Err(InstallError::TooManyDefinitions);
    }
    if macros.count() as usize + wording.len() > MAX_MACROS {
        return Err(InstallError::TooManyMacros);
    }
    if !wording.is_empty() {
        let mut settings = drawing.field(c"settings");
        let mut list = settings.ensure_array(c"textMacros");
        for (name, value) in wording {
            let mut row = list.append_object();
            row.set_text(c"name", &name);
            row.set_text(c"value", &value);
        }
    }
    let count = rows.len();
    for (key, name, sketch) in rows {
        let mut def = drawing.append_entity(c"cadBlockDefs", None);
        def.set_text(c"name", &name);
        def.set_flag(DETAIL, true);
        def.set_text(DETAIL_KEY, &key);
        def.replace(c"shapes", sketch.shapes);
        def.replace(c"texts", sketch.texts);
    }
    Ok(count)
}

/// One row for everything, then one for each family. The hint of a family
/// explains its anchor, and a complete family cannot be chosen again.
fn family_choices(drawing: PlanRef<'_>) -> Vec<ListChoice> {
    let installed = installed_keys(drawing);
    let missing: Vec<_> = FAMILIES
        .iter()
        .map(|family| family.missing(&installed).count())
        .collect();
    let left: usize = missing.iter().sum();
    let all: usize = FAMILIES.iter().map(|family| family.details.len()).sum();
    let state = |left: usize, all: usize| match left {
        0 => format!("All {all} are in this plan."),
        n if n == all => format!("Adds {all} drawings."),
        n => format!("Adds {n} missing drawings of {all}."),
    };
    let mut rows = vec![ListChoice::new(
        c"All example details and symbols",
        &text(&format!(
            "{} Generic illustrations to edit and verify for each project.",
            state(left, all)
        )),
        0,
        left != 0,
    )];
    rows.extend(
        FAMILIES
            .iter()
            .zip(missing)
            .enumerate()
            .map(|(i, (family, left))| {
                let hint = format!("{} {}", state(left, family.details.len()), family.hint);
                ListChoice::new(&text(family.name), &text(&hint), i as i32 + 1, left != 0)
            }),
    );
    rows
}

fn chosen_families(pick: i32) -> Option<&'static [Family]> {
    match usize::try_from(pick).ok()? {
        0 => Some(FAMILIES),
        n => FAMILIES.get(n - 1..n),
    }
}

/// Ask for a family of example details and add its missing drawings to the
/// active plan as one step that can be undone.
///
/// # Safety
/// Run on the editor thread with a live drawing. No borrow of the drawing
/// may span this call, which opens a dialog and edits the plan.
pub(crate) unsafe fn install_examples() {
    if visiting_specs() || !on_editor_thread() {
        return;
    }
    // SAFETY: the editor thread owns the live drawing and its selection.
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let prompt = ChoicePrompt::new(
        wide_str!("Construction Detail Examples"),
        // SAFETY: the rows are copied before the dialog dispatches messages.
        family_choices(unsafe { PlanRef::from_raw(plan()) }),
        0,
        wide_str!("Add"),
    );
    // SAFETY: a null owner selects the main window.
    let pick = unsafe { prompt.show(null_mut()) };
    let Some(families) = chosen_families(pick) else {
        return;
    };
    // SAFETY: only the drawing that is open now is read.
    if !unsafe { mark.current() } {
        return;
    }
    // SAFETY: the drawing is unchanged since the dialog opened, and the
    // edit ends before the commit refreshes the editor.
    match install(unsafe { PlanEdit::from_raw(plan()) }, families) {
        Ok(0) => {}
        Ok(_) => {
            app().action.set(fixed_text(c"Add example details"));
            unsafe { changed(true) };
        }
        // SAFETY: the message is static and terminated.
        Err(error) => unsafe { notice(error.message().as_ptr().cast_mut()) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> json::Owned {
        json::Owned::from_bytes(br#"{"levels":[{"id":"floor"}],"settings":{}}"#).unwrap()
    }

    fn every_sketch() -> impl Iterator<Item = (&'static Family, usize, Sketch)> {
        FAMILIES
            .iter()
            .flat_map(|f| (0..f.details.len()).map(move |i| (f, i, f.sketch(i))))
    }

    fn expanded(value: &CStr) -> String {
        let mut out = value.to_str().unwrap().replace("%centerline%", "C");
        for (name, value) in MACROS {
            out = out.replace(&macro_text(name), value);
        }
        out
    }

    /// Left, top, right and bottom with Y up, using the layout's own widths.
    fn text_box(note: PlanRef<'_>) -> [f64; 4] {
        let size = note.num(c"size");
        let bold = if note.flag(c"bold") { 1.05 } else { 1. };
        let width = expanded(note.text(c"text")).chars().count() as f64 * size * 0.6 * bold;
        let at = note.point(c"at");
        let left = at.x
            - match note.text(c"align").to_bytes() {
                b"right" => width,
                b"center" => width * 0.5,
                _ => 0.,
            };
        [left, -at.y, left + width, -at.y - size * 1.2]
    }

    #[test]
    fn keys_and_names_are_unique_and_every_macro_is_known_and_used() {
        let mut keys = HashSet::new();
        let mut names = HashSet::new();
        let mut used = HashSet::new();
        for (family, i, sketch) in every_sketch() {
            let detail = &family.details[i];
            assert!(keys.insert(family.key(detail)));
            assert!(names.insert(format!("{}: {}", family.prefix, detail.name)));
            used_macros(sketch.texts.view(), &mut used);
            for note in sketch.texts.view().children() {
                let shown = expanded(note.text(c"text"));
                assert!(!shown.contains(MACRO_PREFIX), "{shown}");
            }
        }
        assert_eq!(keys.len(), 70);
        for (i, (name, value)) in MACROS.iter().enumerate() {
            assert!(used.contains(name), "unused macro {name}");
            assert!(valid_macro_name(format!("{MACRO_PREFIX}{name}").as_bytes()));
            assert!(!value.contains('%') && !value.is_empty());
            assert!(!MACROS[..i].iter().any(|other| other.0 == *name));
        }
    }

    #[test]
    fn drawings_are_small_and_use_valid_native_shapes() {
        for (family, i, sketch) in every_sketch() {
            let name = family.details[i].name;
            let shapes = sketch.shapes.view();
            assert!((1..=400).contains(&shapes.count()), "{name}");
            assert!(sketch.texts.view().count() <= 24, "{name}");
            for shape in shapes.children() {
                let pts = shape.field(c"pts");
                let expected = match shape.text(c"kind").to_bytes() {
                    b"line" => 2..=2,
                    b"arc" => 3..=3,
                    b"circle" | b"point" => 1..=1,
                    b"polyline" | b"spline" => 2..=200,
                    other => panic!("{name}: {other:?}"),
                };
                assert!(expected.contains(&pts.count()), "{name}");
                for p in pts.children().map(|p| p.xy()) {
                    assert!(p.x.abs() < 300. && p.y.abs() < 300., "{name}");
                }
                if shape.is(c"kind", c"circle") {
                    assert!(shape.num(c"r") > 0.05);
                } else if pts.count() > 1 {
                    let start = pts.at(0).xy();
                    assert!(pts.children().any(|p| dist(p.xy(), start) > 0.05), "{name}");
                }
            }
        }
    }

    #[test]
    fn sections_share_anchors_and_keep_their_text_apart_when_stacked() {
        for (family, i, sketch) in every_sketch() {
            let name = family.details[i].name;
            let boxes: Vec<_> = sketch.texts.view().children().map(text_box).collect();
            for (k, a) in boxes.iter().enumerate() {
                for b in &boxes[..k] {
                    let apart = a[2] <= b[0] || b[2] <= a[0] || a[3] >= b[1] || b[3] >= a[1];
                    assert!(apart, "{}: {name}: {a:?} {b:?}", family.key);
                }
            }
            if family.title.is_none() {
                continue;
            }
            let anchors: Vec<V> = sketch
                .shapes
                .view()
                .children()
                .filter(|s| s.is(c"kind", c"point"))
                .map(|s| {
                    assert!(s.flag(c"construction"));
                    s.field(c"pts").at(0).xy()
                })
                .collect();
            assert!(anchors[0].x == 0. && anchors[0].y == 0., "{name}");
            let band = match family.key {
                "foundation" => [-120., 0.],
                "floor" => [0., FLOOR_RISE],
                "wall" => [0., WALL_RISE],
                "upper" => [0., UPPER_RISE],
                "roof" => [0., 40.],
                _ => continue,
            };
            for q in &boxes {
                assert!(
                    q[1] <= band[1] + 1e-6 && q[3] >= band[0] - 1e-6,
                    "{name}: {q:?}"
                );
            }
            if ["floor", "wall", "upper"].contains(&family.key) {
                assert_eq!(anchors.len(), 2, "{name}");
                assert_eq!(anchors[1].y, -band[1], "{name}");
            }
        }
    }

    #[test]
    fn section_text_stays_clear_of_the_drawing() {
        for (family, i, sketch) in every_sketch().filter(|(f, ..)| f.title.is_some()) {
            let mut right = f64::MIN;
            let mut left = f64::MAX;
            for p in sketch
                .shapes
                .view()
                .children()
                .flat_map(|s| s.field(c"pts").children())
            {
                right = right.max(p.num(c"x"));
                left = left.min(p.num(c"x"));
            }
            for q in sketch.texts.view().children().map(text_box) {
                assert!(
                    q[0] >= right || q[2] <= left,
                    "{}: {}: {q:?} {left} {right}",
                    family.key,
                    family.details[i].name
                );
            }
        }
    }

    #[test]
    fn installing_twice_adds_nothing_and_missing_drawings_come_back() {
        let mut plan = blank();
        let all: usize = FAMILIES.iter().map(|f| f.details.len()).sum();
        assert_eq!(install(plan.edit(), &FAMILIES[1..2]), Ok(4));
        assert_eq!(install(plan.edit(), FAMILIES), Ok(all - 4));
        let defs = plan.view().field(c"cadBlockDefs");
        assert_eq!(defs.count() as usize, all);
        let mut ids = HashSet::new();
        for def in defs.children() {
            assert!(def.flag(DETAIL));
            assert!(!def.id().is_empty() && ids.insert(def.id().to_owned()));
            for key in [c"shapes", c"texts"] {
                assert!(def.field(key).children().all(|part| !part.has(c"id")));
            }
        }
        let stamp = plan.view().stamp(0);
        assert_eq!(install(plan.edit(), FAMILIES), Ok(0));
        assert_eq!(plan.view().stamp(0), stamp);
        assert!(family_choices(plan.view()).len() == FAMILIES.len() + 1);
        // A renamed example is still installed. A deleted one can return.
        let mut defs = plan.edit().into_field(c"cadBlockDefs");
        defs.at(0).set_text(c"name", c"Mine");
        defs.remove(1);
        assert_eq!(install(plan.edit(), FAMILIES), Ok(1));
        let macros = plan.view().settings().field(c"textMacros");
        assert_eq!(macros.count() as usize, MACROS.len());
    }

    #[test]
    fn existing_wording_and_names_are_kept() {
        let mut plan = json::Owned::from_bytes(
            br#"{"settings":{"textMacros":[{"name":"hc.rim","value":"LVL rim"}]},
            "cadBlockDefs":[{"id":"mine","name":"Floor: Joists bearing on sill","shapes":[]}]}"#,
        )
        .unwrap();
        assert_eq!(install(plan.edit(), &FAMILIES[1..2]), Ok(4));
        let drawing = plan.view();
        let macros = drawing.settings().field(c"textMacros");
        assert!(macros.at(0).is(c"value", c"LVL rim"));
        assert_eq!(
            macros
                .children()
                .filter(|m| m.is(c"name", c"hc.rim"))
                .count(),
            1
        );
        // Only wording for the installed family is added.
        assert!(!macros.children().any(|m| m.is(c"name", c"hc.stucco")));
        let defs = drawing.field(c"cadBlockDefs");
        assert!(defs.at(0).is(c"id", c"mine") && !defs.at(0).has(DETAIL));
        assert!(defs.at(1).is(c"name", c"Floor: Joists bearing on sill 2"));
    }

    #[test]
    fn unsuitable_or_full_plans_are_not_changed() {
        for source in [
            &br#"{}"#[..],
            br#"{"settings":{},"cadBlockDefs":{}}"#,
            br#"{"settings":{"textMacros":7}}"#,
        ] {
            let mut plan = json::Owned::from_bytes(source).unwrap();
            let stamp = plan.view().stamp(0);
            assert_eq!(
                install(plan.edit(), FAMILIES),
                Err(InstallError::Unsuitable)
            );
            assert_eq!(plan.view().stamp(0), stamp);
        }
        let mut plan = blank();
        let mut defs = json::Owned::empty_array();
        for _ in 0..MAX_DEFINITIONS - 3 {
            defs.edit().append_object();
        }
        plan.edit().replace(c"cadBlockDefs", defs);
        let stamp = plan.view().stamp(0);
        assert_eq!(
            install(plan.edit(), &FAMILIES[1..2]),
            Err(InstallError::TooManyDefinitions)
        );
        assert_eq!(plan.view().stamp(0), stamp);
        let mut plan = blank();
        let mut macros = json::Owned::empty_array();
        for _ in 0..MAX_MACROS {
            macros.edit().append_object();
        }
        plan.edit()
            .field(c"settings")
            .replace(c"textMacros", macros);
        let stamp = plan.view().stamp(0);
        assert_eq!(
            install(plan.edit(), FAMILIES),
            Err(InstallError::TooManyMacros)
        );
        assert_eq!(plan.view().stamp(0), stamp);
    }

    #[test]
    fn leaders_do_not_cross() {
        for (family, i, sketch) in every_sketch() {
            let leaders: Vec<[P; 2]> = sketch
                .texts
                .view()
                .children()
                .filter(|note| note.has(c"leaders"))
                .map(|note| {
                    let (at, size) = (note.point(c"at"), note.num(c"size"));
                    let tip = note.field(c"leaders").at(0).field(c"pts").at(0).xy();
                    [(at.x - size * 0.3, at.y + size * 0.6), (tip.x, tip.y)]
                })
                .collect();
            for (k, a) in leaders.iter().enumerate() {
                assert!(
                    leaders[..k].iter().all(|b| !crosses(*a, *b)),
                    "{}: {}",
                    family.key,
                    family.details[i].name
                );
            }
        }
    }

    #[test]
    fn choices_map_to_their_families() {
        assert!(chosen_families(-1).is_none());
        assert_eq!(chosen_families(0).unwrap().len(), FAMILIES.len());
        assert_eq!(chosen_families(1).unwrap()[0].key, "foundation");
        let last = FAMILIES.len() as i32;
        assert_eq!(chosen_families(last).unwrap()[0].key, "site");
        assert!(chosen_families(last + 1).is_none());
    }
}
