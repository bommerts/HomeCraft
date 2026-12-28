//! Editable 2D blocks for the CAD Block rows of the public inventory.
//!
//! Each row gets an original HomeCraft drawing chosen from its name. It is
//! built when the row is first used and then stored in the plan as an
//! ordinary shared definition, made of CAD shapes and text notes.
//!
//! The drawings are generic illustrations, never an engineered or approved
//! design. A size that is part of a name is drawn at that size. Everything a
//! code, a maker or an engineer decides is a blank or a note to verify it.
//! Hardware shapes are approximate and carry no fastener or load data.
//!
//! Drawing code uses inches with X to the right and Y up.
use crate::inventory::Row;
use crate::*;
use std::ffi::{CStr, CString};

/// Shared with the detail manager, which lists and edits these definitions.
const DETAIL_KEY: &CStr = c"detailKey";
const DETAIL: &CStr = c"detail";
const MAX_DEFINITIONS: usize = 4096;
const VERIFY: &str = "Illustration only. Verify for project.";
const MAKER: &str = "Approximate shape. Confirm model, size and fasteners with maker.";
/// Lettering of tables and note sheets, for plans at a quarter inch scale.
const SHEET_SIZE: f64 = 4.5;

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
/// Outline of material that a section cuts through.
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
const METAL: Pen = Pen {
    fill: c"#c9cdd2",
    ..CUT
};
const MASK: Pen = Pen {
    fill: c"#ffffff",
    ..THIN
};

type P = (f64, f64);

/// Coordinates are kept to a thousandth of an inch to keep the plan small.
fn stored(p: P) -> V {
    let trim = |x: f64| (x * 1000.).round() / 1000. + 0.;
    v(trim(p.0), trim(-p.1))
}

fn owned_text(value: &str) -> CString {
    CString::new(value).unwrap_or_default()
}

fn corners(x0: f64, y0: f64, x1: f64, y1: f64) -> [P; 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn polar(center: P, r: f64, degrees: f64) -> P {
    let (s, c) = degrees.to_radians().sin_cos();
    (center.0 + r * c, center.1 + r * s)
}

fn polygon(center: P, r: f64, sides: i32, first: f64) -> Vec<P> {
    (0..sides)
        .map(|i| polar(center, r, first + 360. * i as f64 / sides as f64))
        .collect()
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

/// The members of one definition while it is being drawn.
struct Sketch {
    shapes: json::Owned,
    texts: json::Owned,
    labels: Vec<(String, P)>,
    lo: P,
    hi: P,
}

impl Sketch {
    fn new() -> Self {
        Self {
            shapes: json::Owned::empty_array(),
            texts: json::Owned::empty_array(),
            labels: Vec::new(),
            lo: (f64::MAX, f64::MAX),
            hi: (f64::MIN, f64::MIN),
        }
    }

    fn grow(&mut self, p: P, r: f64) {
        self.lo = (self.lo.0.min(p.0 - r), self.lo.1.min(p.1 - r));
        self.hi = (self.hi.0.max(p.0 + r), self.hi.1.max(p.1 + r));
    }

    fn shape(&mut self, kind: &CStr, pen: Pen, points: &[P]) -> PlanEdit<'_> {
        for &p in points {
            self.grow(p, 0.);
        }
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

    fn arc(&mut self, pen: Pen, center: P, r: f64, from: f64, to: f64) {
        let mid = polar(center, r, (from + to) * 0.5);
        self.shape(
            c"arc",
            pen,
            &[polar(center, r, from), mid, polar(center, r, to)],
        );
    }

    fn circle(&mut self, pen: Pen, center: P, r: f64) {
        self.grow(center, r);
        self.shape(c"circle", pen, &[center]).set_number(c"r", r);
    }

    fn rect(&mut self, pen: Pen, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.area(pen, &corners(x0, y0, x1, y1));
    }

    fn hatch(&mut self, points: &[P], degrees: f64, spacing: f64) {
        let mut row = self.shape(c"polyline", LIGHT, points);
        row.set_flag(c"closed", true);
        row.set_number(c"hatchAngle", -degrees.to_radians());
        row.set_number(c"hatchSpacing", spacing);
    }

    /// `at` is the top of the first line, at the side named by `align`.
    fn note(&mut self, value: &str, at: P, size: f64, align: &CStr) -> PlanEdit<'_> {
        let index = self.texts.view().count();
        self.texts.edit().append_object();
        let mut row = self.texts.edit().into_at(index);
        row.set_text(c"kind", c"text");
        row.set_text(c"text", &owned_text(value));
        row.set_point(c"at", stored(at));
        row.set_number(c"size", size);
        if !align.is_empty() {
            row.set_text(c"align", align);
        }
        row
    }

    fn mid(&mut self, value: &str, center: P, size: f64) {
        self.note(value, (center.0, center.1 + size * 0.6), size, c"center");
    }

    /// A material note. `finish` puts them in one column with leaders.
    fn tag(&mut self, value: &str, tip: P) {
        self.labels.push((value.to_owned(), tip));
    }

    /// Dimension between two points that are level or plumb.
    fn dim(&mut self, a: P, b: P, value: &str) {
        let size = ((b.0 - a.0).abs() + (b.1 - a.1).abs()) * 0.07;
        let t = size.clamp(0.35, 5.);
        self.line(LIGHT, a, b);
        for p in [a, b] {
            self.line(
                THIN,
                (p.0 - t * 0.5, p.1 - t * 0.5),
                (p.0 + t * 0.5, p.1 + t * 0.5),
            );
        }
        let m = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        if (a.1 - b.1).abs() < 0.001 {
            self.mid(value, (m.0, m.1 - t), t);
        } else {
            self.note(value, (m.0 - t * 0.5, m.1 + t * 0.6), t, c"right");
        }
    }

    /// Place the material notes, then the title below everything else.
    fn finish(&mut self, name: &str) {
        let mut items = std::mem::take(&mut self.labels);
        if items.is_empty() {
            return;
        }
        let (lo, hi) = (self.lo, self.hi);
        let size = ((hi.0 - lo.0).max(hi.1 - lo.1) / 46.).clamp(0.12, 6.);
        items.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
        let step = size * 2.4;
        let count = items.len();
        let first = (lo.1 + hi.1) * 0.5 + step * count as f64 * 0.5;
        let x = hi.0 + size * 5.;
        let start = |i: usize| (x - size * 0.3, first - step * i as f64 - size * 0.6);
        // Every trade shortens the leaders, so this settles.
        for _ in 0..count * count {
            let crossed = (0..count)
                .flat_map(|i| (0..i).map(move |j| (j, i)))
                .find(|&(j, i)| crosses([start(j), items[j].1], [start(i), items[i].1]));
            let Some((j, i)) = crossed else {
                break;
            };
            items.swap(i, j);
        }
        for (i, (value, tip)) in items.into_iter().enumerate() {
            let mut row = self.note(&value, (x, first - step * i as f64), size, c"");
            let mut leader = row.ensure_array(c"leaders");
            leader.append_object();
            let mut leader = leader.into_at(0);
            leader.set_text(c"head", c"dot");
            leader.replace(c"pts", owned_ring([stored(tip)]));
        }
        let y = lo.1.min(first - step * count as f64) - size * 3.;
        self.note(name, (lo.0, y), size * 1.4, c"")
            .set_flag(c"bold", true);
        self.note(VERIFY, (lo.0, y - size * 2.2), size * 0.8, c"");
    }

    // Materials.

    /// Cut framing lumber has a cross through it.
    fn wood(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.rect(CUT, x0, y0, x1, y1);
        self.line(THIN, (x0, y0), (x1, y1));
        self.line(THIN, (x0, y1), (x1, y0));
    }

    /// Blocking between other members has a single diagonal.
    fn block(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.rect(THIN, x0, y0, x1, y1);
        self.line(THIN, (x0, y0), (x1, y1));
    }

    fn panel(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.rect(THIN, x0, y0, x1, y1);
        let thin = (x1 - x0).min(y1 - y0);
        self.hatch(&corners(x0, y0, x1, y1), 45., (thin * 1.5).max(0.8));
    }

    fn foam(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.rect(THIN, x0, y0, x1, y1);
        let q = corners(x0, y0, x1, y1);
        self.hatch(&q, 45., 1.4);
        self.hatch(&q, -45., 1.4);
    }

    /// Outline with the same light aggregate marks every time.
    fn concrete(&mut self, outline: &[P]) {
        self.area(CUT, outline);
        let (mut lo, mut hi) = (outline[0], outline[0]);
        for p in outline {
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
        let grid = (((hi.0 - lo.0) * (hi.1 - lo.1)) / 40.).sqrt().max(3.2);
        let columns = ((hi.0 - lo.0) / grid).ceil() as i32;
        let rows = ((hi.1 - lo.1) / grid).ceil() as i32;
        for j in 0..rows {
            for i in 0..columns {
                let shift = if j % 2 == 0 { 0.3 } else { 0.7 };
                let p = (
                    lo.0 + (i as f64 + shift) * grid,
                    lo.1 + (j as f64 + 0.5) * grid,
                );
                if ![(0.6, 0.), (-0.6, 0.), (0., 0.6), (0., -0.6)]
                    .iter()
                    .all(|d| inside(outline, (p.0 + d.0, p.1 + d.1)))
                {
                    continue;
                }
                if (i + 2 * j) % 3 == 0 {
                    self.area(
                        LIGHT,
                        &[
                            (p.0 - 0.5, p.1 - 0.35),
                            (p.0 + 0.5, p.1 - 0.3),
                            (p.0 + 0.1, p.1 + 0.5),
                        ],
                    );
                } else {
                    self.circle(LIGHT, p, 0.14);
                }
            }
        }
    }

    fn slab(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.concrete(&corners(x0, y0, x1, y1));
    }

    fn gravel(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let step = ((x1 - x0) * (y1 - y0) / 45.).sqrt().max(2.2).min(y1 - y0);
        let rows = ((y1 - y0) / step).floor().max(1.) as i32;
        let columns = ((x1 - x0) / step).floor().max(1.) as i32;
        let (dx, dy) = ((x1 - x0) / columns as f64, (y1 - y0) / rows as f64);
        for j in 0..rows {
            for i in 0..columns {
                let p = (x0 + (i as f64 + 0.5) * dx, y0 + (j as f64 + 0.5) * dy);
                self.circle(LIGHT, p, step * 0.38);
            }
        }
    }

    fn earth(&mut self, x0: f64, x1: f64, y: f64) {
        self.line(HEAVY, (x0, y), (x1, y));
        let step = ((x1 - x0) / 8.).max(5.);
        let mut x = x0;
        while x + 4. <= x1 {
            for i in 0..3 {
                let a = x + i as f64 * 1.2;
                self.line(LIGHT, (a, y - 0.3), (a + 1.6, y - 2.3));
            }
            x += step;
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
        let count = count.clamp(4, 100);
        let wave: Vec<P> = (0..=count)
            .map(|i| {
                let t = along[0] + (along[1] - along[0]) * i as f64 / count as f64;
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

    fn bar(&mut self, at: P) {
        self.circle(SOLID, at, 0.35);
    }

    fn bars(&mut self, x0: f64, x1: f64, y: f64, count: i32) {
        for i in 0..count {
            let t = i as f64 / (count - 1).max(1) as f64;
            self.bar((x0 + (x1 - x0) * t, y));
        }
    }

    fn cmu(&mut self, x: f64, y: f64, w: f64) {
        self.rect(CUT, x, y, x + w, y + 7.625);
        self.rect(THIN, x + 1.25, y, x + w - 1.25, y + 7.625);
    }

    /// Zigzag across the end of a member that continues.
    fn break_v(&mut self, x: f64, y0: f64, y1: f64) {
        let m = (y0 + y1) * 0.5;
        let d = ((y1 - y0) * 0.06).clamp(0.5, 3.);
        self.path(
            THIN,
            &[
                (x, y0 - d),
                (x, m - d),
                (x - d, m - d * 0.4),
                (x + d, m + d * 0.4),
                (x, m + d),
                (x, y1 + d),
            ],
        );
    }

    fn break_h(&mut self, y: f64, x0: f64, x1: f64) {
        let m = (x0 + x1) * 0.5;
        let d = ((x1 - x0) * 0.06).clamp(0.5, 3.);
        self.path(
            THIN,
            &[
                (x0 - d, y),
                (m - d, y),
                (m - d * 0.4, y - d),
                (m + d * 0.4, y + d),
                (m + d, y),
                (x1 + d, y),
            ],
        );
    }

    /// A straight member of width `w` around the line from `a` to `b`.
    fn member(&mut self, pen: Pen, a: P, b: P, w: f64) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let n = w * 0.5 / dx.hypot(dy).max(0.001);
        let (x, y) = (-dy * n, dx * n);
        self.area(
            pen,
            &[
                (a.0 - x, a.1 - y),
                (b.0 - x, b.1 - y),
                (b.0 + x, b.1 + y),
                (a.0 + x, a.1 + y),
            ],
        );
    }

    /// A sloped layer with a vertical thickness. `base` is its height at zero.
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

    fn arrow(&mut self, pen: Pen, tail: P, tip: P, size: f64) {
        let angle = (tail.1 - tip.1).atan2(tail.0 - tip.0).to_degrees();
        self.line(pen, tail, tip);
        self.area(
            SOLID,
            &[
                tip,
                polar(tip, size, angle + 18.),
                polar(tip, size, angle - 18.),
            ],
        );
    }

    fn screw(&mut self, head: P, tip: P, w: f64) {
        let (dx, dy) = (tip.0 - head.0, tip.1 - head.1);
        let n = w / dx.hypot(dy).max(0.001);
        let (x, y) = (-dy * n, dx * n);
        self.line(HEAVY, head, tip);
        self.line(HEAVY, (head.0 - x, head.1 - y), (head.0 + x, head.1 + y));
    }

    // Assemblies.

    /// Framed wall in section, with its double top plate ending at `y1`.
    fn stud_wall(&mut self, x: f64, d: f64, y0: f64, y1: f64, filled: bool) {
        self.wood(x, y0, x + d, y0 + 1.5);
        self.wood(x, y1 - 1.5, x + d, y1);
        self.wood(x, y1 - 3., x + d, y1 - 1.5);
        self.rect(THIN, x, y0 + 1.5, x + d, y1 - 3.);
        if filled {
            self.batt(x, y0 + 1.5, x + d, y1 - 3.);
        }
    }

    /// Wall framing that a break line ends at `y0`.
    fn wall_top(&mut self, x: f64, d: f64, y0: f64, y1: f64, filled: bool) {
        self.wood(x, y1 - 1.5, x + d, y1);
        self.wood(x, y1 - 3., x + d, y1 - 1.5);
        self.line(THIN, (x, y0), (x, y1 - 3.));
        self.line(THIN, (x + d, y0), (x + d, y1 - 3.));
        if filled {
            self.batt(x, y0, x + d, y1 - 3.);
        }
        self.break_h(y0, x, x + d);
    }

    fn wall_base(&mut self, x: f64, d: f64, y0: f64, y1: f64, filled: bool) {
        self.wood(x, y0, x + d, y0 + 1.5);
        self.line(THIN, (x, y0 + 1.5), (x, y1));
        self.line(THIN, (x + d, y0 + 1.5), (x + d, y1));
        if filled {
            self.batt(x, y0 + 1.5, x + d, y1);
        }
        self.break_h(y1, x, x + d);
    }

    /// Floor framing on a plate at `y`, with a rim at its left end.
    fn floor(&mut self, x0: f64, x1: f64, y: f64, h: f64, parallel: bool) {
        self.wood(x0, y, x0 + 1.5, y + h);
        if parallel {
            let mut x = x0 + 12.;
            while x + 1.5 < x1 {
                self.wood(x, y, x + 1.5, y + h);
                x += 16.;
            }
        } else {
            self.rect(THIN, x0 + 1.5, y, x1, y + h);
            self.break_v(x1, y, y + h);
        }
        self.panel(x0, y + h, x1, y + h + 0.75);
    }

    fn ijoist(&mut self, x: f64, y: f64, h: f64, flange: f64) {
        let f = flange * 0.5;
        self.wood(x - f, y, x + f, y + 1.375);
        self.wood(x - f, y + h - 1.375, x + f, y + h);
        self.panel(x - 0.1875, y + 1.375, x + 0.1875, y + h - 1.375);
    }

    /// Side view of an I-joist from `x0` to `x1`.
    fn ijoist_side(&mut self, x0: f64, x1: f64, y: f64, h: f64) {
        self.rect(CUT, x0, y, x1, y + h);
        self.line(THIN, (x0, y + 1.375), (x1, y + 1.375));
        self.line(THIN, (x0, y + h - 1.375), (x1, y + h - 1.375));
    }

    /// Concrete wall with its top at zero, centered on its footing.
    fn stem(&mut self, x: f64, w: f64, h: f64, footing: P) {
        let (fw, fh) = footing;
        let c = x + w * 0.5;
        self.slab(x, -h, x + w, 0.);
        self.slab(c - fw * 0.5, -h - fh, c + fw * 0.5, -h);
        self.bars(c - fw * 0.5 + 3., c + fw * 0.5 - 3., -h - fh + 3.5, 2);
        self.line(LIGHT, (c, -h - fh + 3.5), (c, -2.));
        self.bar((c + 1., -3.));
    }

    fn sill(&mut self, x: f64, w: f64) {
        self.wood(x, 0., x + w, 1.5);
        let c = x + w * 0.5;
        self.path(HEAVY, &[(c, 2.6), (c, -7.), (c + 2., -7.)]);
        self.line(HEAVY, (c - 0.9, 1.8), (c + 0.9, 1.8));
    }

    /// One pour with a deeper edge. The top is at zero.
    fn mono_slab(&mut self, x1: f64, t: f64, depth: f64, width: f64, mats: i32) {
        let k = width + (depth - t) * 0.6;
        self.gravel(k + 1., -t - 4., x1, -t);
        self.line(DASHED, (k, -t - 0.2), (x1, -t - 0.2));
        self.concrete(&[
            (0., 0.),
            (x1, 0.),
            (x1, -t),
            (k, -t),
            (width, -depth),
            (0., -depth),
        ]);
        self.bars(3., width - 3., -depth + 3.5, 2);
        self.mats(3., x1 - 2., 0., t, mats);
        self.break_v(x1, -t, 0.);
    }

    /// One layer of bars at mid depth, or one near each face.
    fn mats(&mut self, x0: f64, x1: f64, top: f64, t: f64, mats: i32) {
        let levels = if mats == 2 {
            vec![top - t * 0.25, top - t * 0.75]
        } else {
            vec![top - t * 0.5]
        };
        for y in levels {
            self.line(CUT, (x0, y), (x1, y));
            self.bars(x0 + 2., x1 - 2., y + 0.4, 5);
        }
    }

    fn drain(&mut self, x: f64, y: f64) {
        self.gravel(x - 6., y - 5., x + 6., y + 7.);
        self.circle(
            Pen {
                fill: c"#ffffff",
                ..CUT
            },
            (x, y),
            2.,
        );
        self.circle(DASHED, (x, y), 1.5);
    }

    fn post(&mut self, x: f64, w: f64, y0: f64, y1: f64) {
        self.rect(CUT, x, y0, x + w, y1);
        for t in [0.3, 0.62] {
            self.line(LIGHT, (x + w * t, y0), (x + w * t, y1));
        }
    }

    /// Framing elevation. An opening is its left edge, width, sill and head.
    fn frame(&mut self, w: f64, h: f64, opening: Option<[f64; 4]>, header: f64) {
        self.rect(CUT, 0., 0., w, 1.5);
        self.rect(CUT, 0., h - 1.5, w, h);
        self.rect(CUT, 0., h - 3., w, h - 1.5);
        let mut studs = vec![0.];
        let mut x = 15.25;
        while x + 1.5 < w - 1.5 {
            studs.push(x);
            x += 16.;
        }
        studs.push(w - 1.5);
        let Some([x0, ow, sill, head]) = opening else {
            for x in studs {
                self.rect(THIN, x, 1.5, x + 1.5, h - 3.);
            }
            return;
        };
        let x1 = x0 + ow;
        for x in studs {
            if x + 1.5 <= x0 - 3. || x >= x1 + 3. {
                self.rect(THIN, x, 1.5, x + 1.5, h - 3.);
            } else if x >= x0 && x + 1.5 <= x1 {
                if sill > 4. {
                    self.rect(THIN, x, 1.5, x + 1.5, sill - 1.5);
                }
                if head + header < h - 4. {
                    self.rect(THIN, x, head + header, x + 1.5, h - 3.);
                }
            }
        }
        for (king, jack) in [(x0 - 3., x0 - 1.5), (x1 + 1.5, x1)] {
            self.rect(THIN, king, 1.5, king + 1.5, h - 3.);
            self.rect(THIN, jack, 1.5, jack + 1.5, head);
        }
        self.block(x0 - 1.5, head, x1 + 1.5, head + header);
        if sill > 4. {
            self.rect(CUT, x0, sill - 1.5, x1, sill);
        }
    }

    fn nails(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, count: i32) {
        for i in 0..count {
            let t = (i as f64 + 0.5) / count as f64;
            self.circle(SOLID, (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t), 0.45);
        }
    }

    /// Wood panel over a frame, with marks at its edge fastening.
    fn sheathed(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.rect(DASHED, x0, y0, x1, y1);
        self.hatch(&corners(x0, y0, x1, y1), 45., ((x1 - x0) / 7.).max(5.));
        let (a, b, c, d) = (x0 + 1., y0 + 1., x1 - 1., y1 - 1.);
        self.nails(a, b, c, b, 9);
        self.nails(a, d, c, d, 9);
        self.nails(a, b, a, d, 13);
        self.nails(c, b, c, d, 13);
    }

    /// Triangular truss over supports at zero and `span`.
    fn truss(&mut self, span: f64, pitch: f64, heel: f64, scissor: f64, tail: f64) {
        let m = span * 0.5;
        let top = |x: f64| heel + pitch * x.min(span - x);
        let low = |x: f64| scissor * x.min(span - x);
        for k in [1., -1.] {
            let x = |t: f64| if k > 0. { t } else { span - t };
            self.member(CUT, (x(-tail), top(-tail)), (x(m), top(m)), 3.5);
            self.member(CUT, (x(0.), low(0.)), (x(m), low(m)), 3.5);
            self.member(
                THIN,
                (x(m * 0.5), top(m * 0.5)),
                (x(m * 0.66), low(m * 0.66)),
                3.5,
            );
            self.member(THIN, (x(m), top(m)), (x(m * 0.66), low(m * 0.66)), 3.5);
            if heel > 6. {
                self.member(THIN, (x(0.), 0.), (x(0.), heel), 3.5);
                self.member(THIN, (x(0.), 0.), (x(m * 0.5), top(m * 0.5)), 3.5);
            }
        }
        if scissor > 0. {
            self.member(THIN, (m, low(m)), (m, top(m)), 3.5);
        }
        for p in [(m, top(m)), (0., heel * 0.5), (span, heel * 0.5)] {
            self.rect(LIGHT, p.0 - 3., p.1 - 2., p.0 + 3., p.1 + 2.);
        }
    }

    /// Rafter with a level seat on a wall whose plate is at zero. The result
    /// is the height of the top edge of the rafter at zero.
    fn rafter(&mut self, pitch: f64, depth: f64, tail: f64, x1: f64) -> f64 {
        let seat = 3.5;
        let low = |x: f64| pitch * (x - seat);
        let rise = depth * (1. + pitch * pitch).sqrt();
        self.area(
            CUT,
            &[
                (-tail, low(-tail)),
                (0., low(0.)),
                (0., 0.),
                (seat, 0.),
                (x1, low(x1)),
                (x1, low(x1) + rise),
                (-tail, low(-tail) + rise),
            ],
        );
        low(0.) + rise
    }

    /// End of a truss on the same wall, with a result like `rafter`.
    fn heel(&mut self, pitch: f64, heel: f64, tail: f64, x1: f64) -> f64 {
        self.rect(CUT, 0., 0., x1, 3.5);
        self.slope(CUT, [-tail, x1], pitch, heel - 3.7, 3.7);
        if heel > 9. {
            self.rect(CUT, 0., 3.5, 3.5, heel - 3.7);
        }
        self.member(
            THIN,
            (x1 * 0.55, 3.5),
            (x1 * 0.8, pitch * x1 * 0.8 + heel - 3.7),
            3.5,
        );
        self.rect(LIGHT, 0.5, 0.8, 8., (heel - 0.6).max(3.4));
        self.break_v(x1, 0., pitch * x1 + heel);
        heel
    }

    fn roofing(&mut self, pitch: f64, top: f64, tail: f64, x1: f64) {
        self.slope(THIN, [-tail, x1], pitch, top, 0.5);
        self.slope(LIGHT, [-tail - 0.75, x1], pitch, top + 0.5, 0.4);
        let end = top - pitch * tail;
        self.wood(-tail - 1.5, end - 6., -tail, end);
    }

    fn eave_wall(&mut self, d: f64) {
        self.wall_top(0., d, -30., 0., true);
        self.panel(-0.5, -30., 0., 0.);
        self.rect(THIN, d, -30., d + 0.5, 0.);
    }

    fn stairs(&mut self, count: i32, rise: f64, run: f64) {
        let mut steps = vec![(0., 0.)];
        for i in 0..count {
            let (x, y) = (i as f64 * run, (i + 1) as f64 * rise);
            steps.push((x, y));
            steps.push((x + run, y));
        }
        let end = (count as f64 * run, count as f64 * rise);
        steps.push((end.0, end.1 - 11.));
        steps.push((run * 0.9, 0.));
        self.area(CUT, &steps);
        for i in 0..count {
            let (x, y) = (i as f64 * run, (i + 1) as f64 * rise);
            self.rect(THIN, x - 1., y, x + run, y + 1.);
        }
    }

    // Tables and sheets of notes.

    fn table<T: AsRef<str>>(&mut self, title: &str, header: &str, rows: &[T]) {
        let size = SHEET_SIZE;
        let mut lines: Vec<Vec<&str>> = vec![header.split('|').collect()];
        lines.extend(
            rows.iter()
                .map(|row| row.as_ref().split('|').collect::<Vec<_>>()),
        );
        let columns = lines[0].len();
        let mut edges = vec![0.];
        for i in 0..columns {
            let widest = lines
                .iter()
                .filter_map(|line| line.get(i))
                .map(|cell| cell.chars().count())
                .max()
                .unwrap_or(0);
            edges.push(edges[i] + (widest as f64 * 0.65 + 2.).max(8.) * size);
        }
        // A long title may need more room than the columns do.
        let need = (title.chars().count() as f64 * 0.85 + 2.) * size;
        let spare = (need - edges[columns]).max(0.) / columns as f64;
        for (i, x) in edges.iter_mut().enumerate() {
            *x += spare * i as f64;
        }
        let (width, step) = (edges[columns], size * 2.2);
        let bottom = -step * (lines.len() + 1) as f64;
        self.rect(CUT, 0., bottom, width, 0.);
        self.note(title, (width * 0.5, -size * 0.4), size * 1.25, c"center")
            .set_flag(c"bold", true);
        for (i, line) in lines.iter().enumerate() {
            let y = -step * (i + 1) as f64;
            self.line(if i < 2 { CUT } else { THIN }, (0., y), (width, y));
            for (cell, &x) in line.iter().zip(&edges) {
                if !cell.is_empty() {
                    self.note(cell, (x + size, y - size * 0.5), size, c"")
                        .set_flag(c"bold", i == 0);
                }
            }
        }
        for &x in &edges[1..columns] {
            self.line(THIN, (x, -step), (x, bottom));
        }
    }

    /// Numbered notes in one editable text, inside a border.
    fn sheet(&mut self, title: &str, lines: &[&str]) {
        let size = SHEET_SIZE;
        let mut body = String::new();
        for (i, line) in lines.iter().enumerate() {
            body += &format!("{}{}. {line}", if i == 0 { "" } else { "\n" }, i + 1);
        }
        let widest = body.lines().map(|s| s.chars().count()).max().unwrap_or(0);
        let width = (widest as f64 * 0.65)
            .max(title.chars().count() as f64 * 0.95)
            .max(VERIFY.len() as f64 * 0.65)
            * size
            + size * 2.;
        let bottom = -size * (5.8 + 1.25 * lines.len() as f64);
        self.rect(CUT, 0., bottom, width, 0.);
        self.line(THIN, (0., -size * 2.6), (width, -size * 2.6));
        self.note(title, (size, -size * 0.6), size * 1.3, c"")
            .set_flag(c"bold", true);
        self.note(&body, (size, -size * 3.2), size, c"");
        self.note(VERIFY, (size, bottom + size * 1.4), size * 0.8, c"");
    }
}

// Sections through walls, floors and roofs.

#[derive(Clone, Copy)]
enum M {
    Board,
    Panel,
    /// Studs with insulation between them, or without it.
    Stud,
    Bare,
    Foam,
    Gap,
    Strips,
    Siding,
    Concrete,
}

/// Plan section, listed from the exterior or the first face inward.
fn assembly(s: &mut Sketch, layers: &[(M, f64, &str)]) {
    const W: f64 = 48.;
    let total: f64 = layers.iter().map(|l| l.1).sum();
    let mut y1 = total;
    for &(material, t, label) in layers {
        let y0 = y1 - t;
        match material {
            M::Board => s.rect(THIN, 0., y0, W, y1),
            M::Panel => s.panel(0., y0, W, y1),
            M::Foam => s.foam(0., y0, W, y1),
            M::Gap => {}
            M::Concrete => s.slab(0., y0, W, y1),
            M::Stud | M::Bare => {
                for i in 0..3 {
                    let x = 4. + 16. * i as f64;
                    s.wood(x, y0, x + 1.5, y1);
                    if matches!(material, M::Stud) && i < 2 {
                        s.batt(x + 1.5, y0, x + 16., y1);
                    }
                }
            }
            M::Strips => {
                for i in 0..3 {
                    let x = 3. + 16. * i as f64;
                    s.wood(x, y0, x + 3.5, y1);
                }
            }
            M::Siding => {
                s.rect(CUT, 0., y0, W, y1);
                for i in 1..6 {
                    let x = 8. * i as f64;
                    s.line(THIN, (x, y0), (x, y1));
                }
            }
        }
        s.tag(
            label,
            (
                if matches!(material, M::Stud) {
                    30.
                } else {
                    45.
                },
                (y0 + y1) * 0.5,
            ),
        );
        y1 = y0;
    }
    s.break_v(0., 0., total);
    s.break_v(W, 0., total);
}

const GYP: (M, f64, &str) = (M::Board, 0.5, "Wall board, type per plan");
const SHEATH: (M, f64, &str) = (M::Panel, 0.5, "Wall sheathing and weather barrier");
const LAP: (M, f64, &str) = (M::Siding, 0.75, "Siding");
const STRIP: (M, f64, &str) = (M::Strips, 0.75, "Furring strips, vented drainage gap");
const S4: (M, f64, &str) = (M::Stud, 3.5, "2x4 studs, insulated cavity");
const S6: (M, f64, &str) = (M::Stud, 5.5, "2x6 studs, insulated cavity");
const B4: (M, f64, &str) = (M::Bare, 3.5, "2x4 studs, open cavity");
const B6: (M, f64, &str) = (M::Bare, 5.5, "2x6 studs, open cavity");

fn rim_joint(s: &mut Sketch, parallel: bool, h: f64) {
    s.wall_top(0., 5.5, -26., 0., false);
    s.floor(0., 42., 0., h, parallel);
    s.wall_base(0., 5.5, h + 0.75, h + 28., false);
    s.panel(-0.5, -26., 0., h + 28.);
    s.tag("Panel sheathing laps the rim", (-0.25, h * 0.5));
    s.tag("Rim board", (0.8, h * 0.7));
    s.tag("Subfloor", (26., h + 0.4));
    s.tag("Double top plate", (4., -1.5));
    s.tag("Bottom plate, fasten to rim per plan", (4., h + 1.5));
}

fn cmu_wall(s: &mut Sketch, courses: i32) {
    for i in 0..courses {
        s.cmu(0., 8. * i as f64, 7.625);
    }
    s.line(HEAVY, (3.8, -4.), (3.8, 8. * courses as f64 - 2.));
}

fn crawl(s: &mut Sketch) {
    s.stem(0., 8., 30., (16., 8.));
    s.earth(-26., 0., -8.);
    s.earth(8., 44., -28.);
    s.line(DASHED, (8.5, -27.4), (44., -27.4));
    s.tag("Concrete stem wall per plan", (6., -18.));
    s.tag("Footing per plan", (10., -34.));
    s.tag("Ground vapor retarder", (30., -27.4));
    s.tag("Finish grade, slope away", (-14., -8.));
}

fn slab_notes(s: &mut Sketch, t: f64) {
    s.tag("Concrete slab per plan", (34., -t * 0.35));
    s.tag("Vapor retarder", (32., -t - 0.2));
    s.tag("Compacted base", (30., -t - 2.5));
    s.tag("Reinforcing per plan", (22., -t * 0.5));
}

fn eave_notes(s: &mut Sketch, pitch: f64, top: f64, framing: &str) {
    s.tag("Roofing on underlayment", (24., pitch * 24. + top + 0.7));
    s.tag("Roof sheathing", (18., pitch * 18. + top + 0.25));
    s.tag(framing, (14., pitch * 14. + top - 1.8));
    s.tag("Double top plate", (4., -1.5));
    s.tag("Stud wall per plan", (3., -20.));
}

/// Ceiling insulation that keeps clear of the sloped sheathing.
fn attic(s: &mut Sketch, x0: f64, x1: f64, h: f64) {
    s.batt(x0, 3.5, x1, 3.5 + h);
    s.rect(THIN, 6., -0.5, x1, 0.);
    s.tag(
        "Ceiling insulation, keep vent path clear",
        (x1 - 5., 3.5 + h * 0.5),
    );
    s.tag("Ceiling board", (x1 - 9., -0.25));
}

fn gable(s: &mut Sketch, h: f64) {
    s.eave_wall(5.5);
    s.wood(0., 0., 3.5, 1.5);
    s.rect(THIN, 0., 1.5, 3.5, h - 3.5);
    s.wood(0., h - 3.5, 3.5, h);
    s.panel(-0.5, 0., 0., h);
    s.panel(-14., h, 44., h + 0.5);
    s.tag("Roof sheathing", (30., h + 0.25));
    s.tag("Gable end framing", (1.8, h * 0.5));
    s.tag("Double top plate", (4., -1.5));
}

// Fasteners and hardware.

#[derive(Clone, Copy, PartialEq)]
enum Head {
    Hex,
    Through,
    Hook,
    Flat,
    Washer,
    Plain,
}

/// A fastener that hangs from the surface at zero, drawn at its true length.
fn fastener(s: &mut Sketch, len: f64, dia: f64, head: Head, threads: f64) {
    let r = dia * 0.5;
    match head {
        Head::Hex => {
            s.rect(METAL, -dia * 1.3, 0., dia * 1.3, dia * 0.2);
            s.rect(METAL, -dia * 0.9, dia * 0.2, dia * 0.9, dia * 0.9);
            for x in [-0.4, 0.4] {
                s.line(THIN, (x * dia, dia * 0.2), (x * dia, dia * 0.9));
            }
        }
        Head::Washer => {
            s.rect(METAL, -dia * 1.6, 0., dia * 1.6, dia * 0.3);
            s.rect(METAL, -dia * 0.8, dia * 0.3, dia * 0.8, dia * 1.1);
        }
        Head::Flat => s.area(
            METAL,
            &[
                (-dia * 1.4, dia * 0.5),
                (dia * 1.4, dia * 0.5),
                (r, -dia * 0.6),
                (-r, -dia * 0.6),
            ],
        ),
        Head::Plain => s.rect(METAL, -dia * 1.1, 0., dia * 1.1, dia * 0.25),
        Head::Through | Head::Hook => {
            let top = if head == Head::Hook { 3. } else { dia * 1.4 };
            s.rect(METAL, -r, 0., r, top);
            s.rect(METAL, -dia * 1.3, 0., dia * 1.3, dia * 0.2);
            s.rect(METAL, -dia * 0.9, dia * 0.2, dia * 0.9, dia * 1.1);
        }
    }
    match head {
        Head::Through => {
            s.rect(METAL, -r, -len, r, 0.);
            s.rect(
                METAL,
                -dia * 1.3,
                dia * 1.6 - len,
                dia * 1.3,
                dia * 1.8 - len,
            );
            s.rect(
                METAL,
                -dia * 0.9,
                dia * 0.7 - len,
                dia * 0.9,
                dia * 1.6 - len,
            );
        }
        Head::Hook => {
            let hook = dia * 4.;
            s.path(THIN, &[(-r, 0.), (-r, -len), (hook, -len)]);
            s.path(
                THIN,
                &[(r, 0.), (r, -len + dia), (hook, -len + dia), (hook, -len)],
            );
        }
        _ => s.area(
            METAL,
            &[
                (-r, 0.),
                (r, 0.),
                (r, -len + dia),
                (0., -len),
                (-r, -len + dia),
            ],
        ),
    }
    let count = (threads / (dia * 0.35)).clamp(3., 26.) as i32;
    let (y0, y1) = if head == Head::Hook {
        (3. - dia * 0.3, 3. - threads)
    } else {
        (-len + threads, -len + dia)
    };
    let w = if head == Head::Hook || head == Head::Through {
        r
    } else {
        dia * 0.65
    };
    for i in 0..count {
        let y = y0 + (y1 - y0) * i as f64 / count as f64;
        s.line(THIN, (-w, y), (w, y - dia * 0.2));
    }
    s.dim((-dia * 2.6, -len), (-dia * 2.6, 0.), &format!("{len}\""));
}

fn maker(s: &mut Sketch, name: &str, tip: P) {
    s.tag(name, tip);
    s.tag(MAKER, tip);
}

fn holes(s: &mut Sketch, points: &[P]) {
    for &p in points {
        s.circle(THIN, p, 0.1);
    }
}

/// Post in a metal base, bearing at zero or set into concrete.
fn post_base(s: &mut Sketch, w: f64, straps: f64, standoff: f64, embedded: bool) {
    s.post(0., w, standoff, 14.);
    s.break_h(14., 0., w);
    for x in [-0.12, w] {
        s.rect(METAL, x, standoff, x + 0.12, standoff + straps);
    }
    s.rect(METAL, -0.12, standoff - 0.12, w + 0.12, standoff);
    if standoff > 0.3 {
        s.rect(METAL, 0.4, 0., w - 0.4, 0.12);
        s.rect(THIN, 0.4, 0.12, 0.52, standoff - 0.12);
        s.rect(THIN, w - 0.52, 0.12, w - 0.4, standoff - 0.12);
    }
    s.nails(w * 0.3, standoff + 0.8, w * 0.7, standoff + straps - 0.8, 4);
    if embedded {
        s.slab(-5., -10., w + 5., 0.);
        for x in [0.6, w - 0.6] {
            s.path(
                HEAVY,
                &[(x, 0.), (x, -6.), (x + if x < 1. { -1. } else { 1. }, -6.)],
            );
        }
        s.tag("Concrete pier per plan", (w + 3., -6.));
    }
}

/// Column cap with a beam seat of width `beam` over a post of width `post`.
fn post_cap(s: &mut Sketch, beam: f64, post: f64, end: bool) {
    let w = 11.;
    s.post(w * 0.5 - post * 0.5, post, -12., 0.);
    s.break_h(-12., w * 0.5 - post * 0.5, w * 0.5 + post * 0.5);
    let x1 = if end { w * 0.5 + post * 0.5 } else { w };
    s.rect(METAL, 0., 0., x1, 6.);
    s.rect(METAL, w * 0.5 - post * 0.5, -5., w * 0.5 + post * 0.5, 0.);
    s.rect(THIN, -8., 0.12, if end { x1 } else { w + 8. }, 9.);
    s.nails(1.2, 1.5, x1 - 1.2, 1.5, 3);
    s.nails(1.2, 4.5, x1 - 1.2, 4.5, 3);
    s.nails(w * 0.5, -4., w * 0.5, -1., 2);
    s.dim((0., 10.5), (x1, 10.5), "Side plate");
    s.tag(&format!("Seat for {beam} in. wide beam"), (x1 - 1., 7.5));
}

fn hanger_front(s: &mut Sketch, w: f64, h: f64, slope: f64) {
    for x in [-1.6, w + 0.1] {
        s.rect(METAL, x, 0.4, x + 1.5, h);
        holes(
            s,
            &[
                (x + 0.75, 1.2),
                (x + 0.5, h * 0.4),
                (x + 1., h * 0.65),
                (x + 0.75, h - 0.7),
            ],
        );
    }
    s.path(HEAVY, &[(0., h), (0., 0.), (w, 0.), (w, h)]);
    s.wood(0.1, 0.1, w - 0.1, h + 2.);
    if slope > 0. {
        s.rect(METAL, 0., -0.12, w, slope);
    }
}

fn hanger_side(s: &mut Sketch, h: f64, seat: f64, slope: f64) {
    s.rect(CUT, -1.5, -1., 0., h + 3.);
    s.rect(METAL, 0., 0., 0.12, h);
    s.area(
        METAL,
        &[
            (0., 0.),
            (seat, slope * seat),
            (seat, slope * seat + 1.),
            (1., h),
            (0., h),
        ],
    );
    let rise = slope * 14.;
    s.area(
        THIN,
        &[
            (0.2, 0.1),
            (14., rise + 0.1),
            (14., rise + h + 1.8),
            (0.2, h + 1.8),
        ],
    );
    holes(s, &[(0.8, h * 0.3), (0.8, h * 0.6), (1.4, h * 0.45)]);
    s.break_v(14., rise, rise + h + 1.8);
}

/// Rafter tie seen square to the wall, from the plate to the rafter.
fn roof_tie(s: &mut Sketch, below: f64, above: f64, wing: f64) {
    s.wall_top(0., 5.5, -14., 0., false);
    s.rect(CUT, 2., 0., 3.5, 7.25);
    s.area(
        METAL,
        &[
            (3.5, above),
            (3.5 + wing, above),
            (3.5 + wing, 0.4),
            (5.4, -below),
            (2.6, -below),
            (3.5, 0.),
        ],
    );
    holes(
        s,
        &[
            (4., above - 0.6),
            (3.9, above * 0.5),
            (3.4, -below + 0.5),
            (4.6, -below + 0.5),
            (4., -below * 0.5),
        ],
    );
    s.tag("Rafter or truss", (2.6, 5.));
    s.tag("Top plates", (1., -1.5));
}

// Symbols and small marks.

fn dot_label(s: &mut Sketch, value: &str, r: f64) {
    s.circle(THIN, (0., 0.), r);
    s.mid(value, (0., 0.), r * 0.7);
}

fn fan(s: &mut Sketch, r: f64, blades: i32) {
    for i in 0..blades {
        let a = 360. * i as f64 / blades as f64;
        s.curve(
            THIN,
            &[
                (0., 0.),
                polar((0., 0.), r * 0.6, a + 18.),
                polar((0., 0.), r * 0.9, a),
                polar((0., 0.), r * 0.6, a - 12.),
                (0., 0.),
            ],
        );
    }
    s.circle(SOLID, (0., 0.), r * 0.08);
}

fn scale_bar(s: &mut Sketch, unit: f64, count: i32, label: &str) {
    for i in 0..count {
        let x = i as f64 * unit;
        s.rect(if i % 2 == 0 { SOLID } else { THIN }, x, 0., x + unit, 4.);
    }
    for i in 0..=count {
        s.mid(
            &format!("{}'", i as f64 * unit / 12.),
            (i as f64 * unit, 9.),
            5.,
        );
    }
    s.mid(label, (unit * count as f64 * 0.5, -6.), 5.);
}

fn north(s: &mut Sketch, x: f64, style: i32) {
    s.circle(THIN, (x, 0.), 12.);
    match style {
        0 => {
            s.area(SOLID, &[(x, 18.), (x, -8.), (x - 7., -11.)]);
            s.area(THIN, &[(x, 18.), (x, -8.), (x + 7., -11.)]);
        }
        1 => s.arrow(CUT, (x, -12.), (x, 18.), 7.),
        _ => {
            for i in 0..4 {
                let a = 90. * i as f64 + 90.;
                let r = if i == 0 { 18. } else { 11. };
                s.area(
                    SOLID,
                    &[(x, 0.), polar((x, 0.), r, a), polar((x, 0.), 3.5, a - 45.)],
                );
                s.area(
                    THIN,
                    &[(x, 0.), polar((x, 0.), r, a), polar((x, 0.), 3.5, a + 45.)],
                );
            }
        }
    }
    s.mid("N", (x, 24.), 7.);
}

/// Draw the block for a row. False means the name has no drawing.
fn draw(s: &mut Sketch, name: &str) -> bool {
    symbols(s, name)
        || hardware(s, name)
        || fasteners(s, name)
        || foundations(s, name)
        || decks(s, name)
        || roofs(s, name)
        || walls(s, name)
        || lumber(s, name)
        || stairs(s, name)
        || tables(s, name)
        || sheets(s, name)
}

fn symbols(s: &mut Sketch, name: &str) -> bool {
    let o = (0., 0.);
    match name {
        "Rabs Cross Arrow" => {
            s.line(CUT, (-9., 0.), (9., 0.));
            s.line(CUT, (0., -5.), (0., 5.));
            s.line(CUT, (-3., -3.), (3., 3.));
        }
        "Joist Rafter Direction Block Rabs" => {
            s.arrow(CUT, (0., 0.), (-60., 0.), 8.);
            s.arrow(CUT, (0., 0.), (60., 0.), 8.);
            s.mid("JOIST / RAFTER: SIZE ____ AT ____ O.C.", (0., 7.), 5.);
        }
        "Rabs Fill-In-The-Blank Dimension For Client" => {
            s.line(THIN, (0., 0.), (96., 0.));
            for x in [0., 96.] {
                s.line(THIN, (x, -8.), (x, 8.));
                s.line(CUT, (x - 3., -3.), (x + 3., 3.));
            }
            s.mid("____ ft ____ in", (48., 8.), 6.);
            s.mid("Measured by: ________", (48., -8.), 4.);
        }
        "Rabs Joist Spacing Block(Place and Explode)" => {
            for i in 0..7 {
                let x = 16. * i as f64;
                s.rect(THIN, x, 0., x + 1.5, 96.);
            }
            s.dim((16., -8.), (32., -8.), "16\" o.c.");
            s.mid("Explode to move or respace joists", (49., 104.), 4.5);
        }
        "Rabs Resizable Zone Switch" => {
            s.rect(DASHED, 0., 0., 144., 96.);
            s.circle(THIN, (12., 84.), 7.);
            s.mid("S", (12., 84.), 8.);
            s.mid("ZONE ____", (72., 48.), 8.);
        }
        "ADA SIGN LOCATION" => {
            s.rect(CUT, 0., 0., 36., 80.);
            s.circle(THIN, (32., 38.), 1.5);
            s.rect(THIN, 41., 50., 49., 58.);
            s.mid("SIGN", (45., 54.), 2.2);
            s.line(HEAVY, (-12., 0.), (72., 0.));
            s.dim((60., 0.), (60., 50.), "____");
            s.tag("Sign on latch side, clear of door swing", (49., 56.));
            s.tag("Mounting height per adopted accessibility code", (60., 25.));
        }
        "Break Line Layout" => s.path(
            CUT,
            &[
                (0., 0.),
                (22., 0.),
                (24., 5.),
                (28., -5.),
                (30., 0.),
                (52., 0.),
            ],
        ),
        "Rabs Continuation Handle Arrow Head" => {
            s.circle(THIN, (-4., 0.), 4.);
            s.area(SOLID, &[(0., 3.), (9., 0.), (0., -3.)]);
        }
        "Rabs Decorative Arrowhead" => {
            s.area(SOLID, &[(0., 0.), (-12., 5.), (-8., 0.), (-12., -5.)]);
            s.line(CUT, (-24., 0.), (-8., 0.));
        }
        "Rabs Decorative Arrowhead V2" => {
            s.area(SOLID, &[(0., 0.), (-9., 4.), (-6., 0.), (-9., -4.)]);
            for x in [-10., -13.] {
                s.path(CUT, &[(x - 3., 4.), (x, 0.), (x - 3., -4.)]);
            }
            s.line(CUT, (-28., 0.), (-6., 0.));
            s.circle(THIN, (-30., 0.), 2.);
        }
        "Rabs Diamond Arrow" => {
            s.area(SOLID, &[(0., 0.), (-6., 4.), (-12., 0.), (-6., -4.)]);
            s.line(CUT, (-28., 0.), (-12., 0.));
        }
        "Section Arrow" => {
            s.area(SOLID, &[(-12., 0.), (0., 12.), (12., 0.)]);
            s.circle(MASK, o, 8.5);
            s.line(THIN, (-8.5, 0.), (8.5, 0.));
            s.mid("#", (0., 4.), 5.);
            s.mid("SHEET", (0., -3.5), 2.8);
        }
        "Double Arrow" => {
            s.arrow(CUT, o, (-24., 0.), 7.);
            s.arrow(CUT, o, (24., 0.), 7.);
        }
        "RD Logo" => {
            s.rect(CUT, 0., 0., 48., 30.);
            s.path(CUT, &[(6., 14.), (24., 26.), (42., 14.)]);
            s.mid("YOUR LOGO", (24., 8.), 5.);
        }
        "Double Line" => {
            s.line(THIN, (0., 0.), (96., 0.));
            s.line(THIN, (0., 3.), (96., 3.));
        }
        "Break Line With Fill" => {
            s.area(
                Pen {
                    color: c"#ffffff",
                    ..MASK
                },
                &[
                    (0., 0.),
                    (22., 0.),
                    (24., 5.),
                    (28., -5.),
                    (30., 0.),
                    (52., 0.),
                    (52., -12.),
                    (0., -12.),
                ],
            );
            s.path(
                CUT,
                &[
                    (0., 0.),
                    (22., 0.),
                    (24., 5.),
                    (28., -5.),
                    (30., 0.),
                    (52., 0.),
                ],
            );
        }
        "Slope Block" => {
            s.area(CUT, &[(0., 0.), (24., 0.), (24., 8.)]);
            s.mid("12", (12., -4.), 5.);
            s.mid("__", (30., 4.), 5.);
        }
        "Air Handler CAD Block" => {
            s.rect(CUT, 0., 0., 22., 24.);
            s.rect(THIN, 3., 3., 19., 14.);
            s.line(THIN, (3., 3.), (19., 14.));
            s.line(THIN, (3., 14.), (19., 3.));
            s.mid("AHU", (11., 19.), 5.);
        }
        "Condenser CAD Block" => {
            s.rect(DASHED, -18., -18., 18., 18.);
            s.rect(CUT, -14., -14., 14., 14.);
            s.circle(THIN, o, 11.);
            fan(s, 10., 3);
            s.mid("COND", (0., -23.), 5.);
        }
        "CAD Block Vacancy Sensor" => {
            dot_label(s, "VS", 5.);
            s.line(THIN, (0., -5.), (0., -10.));
        }
        "vacancy sensor block" => {
            s.circle(THIN, o, 5.);
            s.mid("VS", o, 3.5);
            for r in [8., 11.] {
                s.arc(THIN, o, r, 45., 135.);
            }
            s.mid("VACANCY SENSOR", (0., -10.), 3.);
        }
        "D/W CAD BLOCK" => {
            s.rect(CUT, 0., 0., 24., 24.);
            s.line(THIN, (0., 2.), (24., 2.));
            s.line(DASHED, (0., 0.), (24., 24.));
            s.mid("DW", (12., 14.), 6.);
        }
        "DSP CAD BLOCK" => {
            s.circle(CUT, o, 5.);
            s.circle(THIN, o, 1.75);
            for i in 0..4 {
                let a = 90. * i as f64 + 45.;
                s.line(THIN, polar(o, 1.75, a), polar(o, 4., a));
            }
            s.mid("DSP", (0., -9.), 4.);
        }
        "GFI CAD BLOCK" => {
            s.circle(CUT, o, 4.);
            for x in [-1.5, 1.5] {
                s.line(CUT, (x, -7.), (x, 7.));
            }
            s.note("GFI", (6., 2.4), 4., c"");
        }
        "LED 4 CAD BLOCK" => {
            s.circle(CUT, o, 2.);
            s.circle(LIGHT, o, 3.);
            s.mid("LED 4\"", (0., -7.), 3.);
        }
        "LED 4" => {
            s.circle(CUT, o, 2.);
            s.line(THIN, (-3.5, 0.), (3.5, 0.));
            s.line(THIN, (0., -3.5), (0., 3.5));
            s.mid("4\" LED", (0., -7.), 3.);
        }
        "RECESSED LIGHT WET LOCATION" => {
            s.circle(CUT, o, 3.);
            s.circle(THIN, o, 4.);
            s.line(THIN, polar(o, 3., 45.), polar(o, 3., 225.));
            s.line(THIN, polar(o, 3., 135.), polar(o, 3., 315.));
            s.mid("WET LOC.", (0., -8.), 3.);
        }
        "WINDOW CAD BLOCK" => {
            s.rect(CUT, 0., 0., 36., 5.5);
            s.rect(THIN, 1.5, 1.5, 34.5, 4.);
            s.line(THIN, (1.5, 2.75), (34.5, 2.75));
        }
        "Arrow Bubble Square" => {
            s.rect(THIN, -8., -8., 8., 8.);
            s.mid("#", o, 8.);
            s.area(SOLID, &[(8., 4.), (15., 0.), (8., -4.)]);
        }
        "Arrow-Area-CAD Block" => {
            s.area(
                THIN,
                &[
                    (0., -4.),
                    (24., -4.),
                    (24., -9.),
                    (38., 0.),
                    (24., 9.),
                    (24., 4.),
                    (0., 4.),
                ],
            );
            s.mid("AREA", (15., 0.), 5.);
        }
        "Rabs Continuation Arrow Head" => {
            s.path(CUT, &[(-6., 5.), (0., 0.), (-6., -5.)]);
            s.path(CUT, &[(-11., 5.), (-5., 0.), (-11., -5.)]);
        }
        "Rabs Arrow For Ft and Inches" => {
            s.arrow(THIN, (24., 0.), (0., 0.), 6.);
            s.arrow(THIN, (72., 0.), (96., 0.), 6.);
            s.mid("__'-__\"", (48., 0.), 6.);
        }
        "Drain Swale" => {
            s.arrow(CENTER, (0., 0.), (120., 0.), 9.);
            for i in 0..5 {
                let x = 12. + 22. * i as f64;
                s.path(THIN, &[(x, 7.), (x + 7., 0.), (x, -7.)]);
            }
            s.mid("DRAINAGE SWALE, SLOPE ____", (60., 14.), 5.);
        }
        "Rabs Scale" => scale_bar(s, 48., 5, "SCALE IN FEET"),
        "GraphicScale" => {
            scale_bar(s, 120., 4, "GRAPHIC SCALE");
            s.rect(CUT, -120., 0., 0., 4.);
            for i in 1..10 {
                let x = -12. * i as f64;
                s.line(THIN, (x, 0.), (x, 4.));
            }
        }
        "GPS Datum Kit" => {
            s.circle(THIN, o, 8.);
            s.area(SOLID, &[o, (8., 0.), polar(o, 8., 45.), (0., 8.)]);
            s.area(SOLID, &[o, (-8., 0.), polar(o, 8., 225.), (0., -8.)]);
            s.line(THIN, (-13., 0.), (13., 0.));
            s.line(THIN, (0., -13.), (0., 13.));
            s.note(
                "DATUM: ________\nLAT: ________\nLONG: ________\nELEV: ________",
                (17., 12.),
                5.,
                c"",
            );
        }
        "1. Site Toolkit" => {
            north(s, 0., 0);
            s.arrow(THIN, (28., 0.), (64., 0.), 7.);
            s.mid("DRAIN ____", (46., 7.), 4.5);
            s.line(CENTER, (80., 0.), (140., 0.));
            s.mid("PROPERTY LINE", (110., 7.), 4.5);
            s.line(DASHED, (80., -18.), (140., -18.));
            s.mid("SETBACK ____", (110., -11.), 4.5);
            s.circle(THIN, (164., 0.), 6.);
            s.line(THIN, (155., 0.), (173., 0.));
            s.line(THIN, (164., -9.), (164., 9.));
            s.mid("SPOT EL. ____", (164., -17.), 4.5);
        }
        "Edge Breaker" => s.curve(
            Pen { weight: 2., ..MASK },
            &[
                (0., 0.),
                (1.5, 8.),
                (-1., 16.),
                (2., 24.),
                (-1.5, 32.),
                (1., 40.),
                (0., 48.),
            ],
        ),
        "Edge breaker 2" => {
            let points: Vec<P> = (0..13_usize)
                .map(|i| ([0., 1.8, -1.2, 0.8, -2.][i % 5], 4. * i as f64))
                .collect();
            s.path(CUT, &points);
        }
        "Wall Insulation Block(Macro Driven)" => {
            s.rect(THIN, 0., 0., 48., 5.5);
            s.batt(0., 0., 48., 5.5);
        }
        "146-Rabs Cabinet Fill" => {
            s.rect(CUT, 0., 0., 36., 24.);
            s.hatch(&corners(0., 0., 36., 24.), 45., 3.);
            s.line(THIN, (0., 1.5), (36., 1.5));
        }
        "Bath Fill Block" => {
            s.rect(CUT, 0., 0., 60., 96.);
            for i in 1..5 {
                s.line(LIGHT, (12. * i as f64, 0.), (12. * i as f64, 96.));
            }
            for i in 1..8 {
                s.line(LIGHT, (0., 12. * i as f64), (60., 12. * i as f64));
            }
        }
        "Lighting Circuit" => {
            s.mid("S", (0., 0.), 8.);
            s.curve(DASHED, &[(5., 2.), (24., 14.), (43., 2.)]);
            s.curve(DASHED, &[(53., 2.), (72., 14.), (91., 2.)]);
            for x in [48., 96.] {
                s.circle(CUT, (x, 0.), 5.);
                s.line(THIN, (x - 8., 0.), (x + 8., 0.));
                s.line(THIN, (x, -8.), (x, 8.));
            }
            s.mid("CIRCUIT ____", (48., -16.), 5.);
        }
        "MM PLAN JOIST TYPE AND LINE" => {
            s.arrow(THIN, (60., 0.), (0., 0.), 6.);
            s.arrow(THIN, (60., 0.), (120., 0.), 6.);
            s.line(THIN, (72., -10.), (72., 10.));
            s.circle(MASK, (72., 0.), 2.);
            s.note("TYPE ____\nSIZE ____ @ ____ O.C.", (6., 14.), 5., c"");
        }
        "MM PLAN TEXT EGRESS LABEL" => {
            s.rect(THIN, -26., -8., 26., 8.);
            s.mid("EGRESS", (0., 3.), 6.);
            s.mid("VERIFY CLEAR OPENING", (0., -4.), 3.5);
        }
        "DC_Flash" => {
            s.path(
                CUT,
                &[(0., 4.), (0., 0.), (2., -0.3), (2., -1.6), (2.4, -1.9)],
            );
            s.rect(LIGHT, 0.1, -3., 1.6, -0.4);
            s.tag("Drip cap flashing, lap behind weather barrier", (0., 2.5));
            s.tag("Trim head", (0.8, -2.));
        }
        "MM ACCESS CRAWLSPACE INDOOR" => {
            s.rect(DASHED, 0., 0., 24., 18.);
            s.line(DASHED, (0., 0.), (24., 18.));
            s.line(DASHED, (0., 18.), (24., 0.));
            s.mid("CRAWL ACCESS, SIZE ____", (12., -5.), 4.);
        }
        "MM PLAN ATTIC ACCESS" => {
            s.rect(DASHED, 0., 0., 30., 22.);
            s.mid("ATTIC", (15., 14.), 4.5);
            s.mid("ACCESS", (15., 8.), 4.5);
            s.mid("SIZE ____", (15., -5.), 4.);
        }
        "MM LAYOUT SCALE GRAPHICS" => {
            scale_bar(s, 24., 8, "SCALE IN FEET");
            for i in 0..=8 {
                let x = 24. * i as f64;
                s.line(THIN, (x, 0.), (x, if i % 2 == 0 { -3. } else { -1.5 }));
            }
        }
        "MM PLAN TEXT WALL TYPE ICON" => {
            s.area(THIN, &polygon(o, 7., 6, 0.));
            s.mid("W-__", o, 4.);
            s.line(THIN, (0., -6.), (0., -14.));
        }
        "MM PLAN WHOLE HOUSE FAN 01" => {
            s.rect(CUT, -12., -12., 12., 12.);
            fan(s, 11., 4);
            s.mid("WHOLE HOUSE FAN", (0., -17.), 4.);
            s.mid("____ CFM", (0., -23.), 4.);
        }
        "MM PLAN WHOLE HOUSE FAN 02" => {
            s.rect(CUT, -18., -18., 18., 18.);
            for i in 1..9 {
                let y = -18. + 4. * i as f64;
                s.line(THIN, (-16., y), (16., y));
            }
            s.circle(DASHED, o, 15.);
            s.mid("WHOLE HOUSE FAN, ____ CFM", (0., -23.), 4.);
        }
        "MM Plan Fan 50 CFM" | "MM Plan Fan 90 CFM" => {
            let half = if name.contains("50") { 5. } else { 7. };
            s.rect(CUT, -half, -half, half, half);
            fan(s, half - 0.7, 4);
            s.mid(name.trim_start_matches("MM Plan "), (0., -half - 5.), 4.);
        }
        "MM SYMBOL BREAK LINE" => s.break_v(0., 0., 72.),
        "MM SYMBOL BREAK LINE 02" => {
            s.break_v(0., 0., 72.);
            s.break_v(4., 0., 72.);
        }
        "MM SYMBOL NORTH ARROWS" => {
            for i in 0..3 {
                north(s, 48. * i as f64, i);
            }
        }
        "PARA-CAD" => {
            s.area(THIN, &[(0., 0.), (30., 0.), (38., 14.), (8., 14.)]);
            s.mid("____", (19., 7.), 6.);
        }
        "Sidebar Label" => {
            s.rect(CUT, 0., 0., 14., 120.);
            s.note("SIDEBAR LABEL", (3., 10.), 7., c"")
                .set_number(c"angle", -90_f64.to_radians());
        }
        "block" => {
            s.rect(CUT, 0., 0., 24., 24.);
            s.line(THIN, (12., 0.), (12., 24.));
            s.line(THIN, (0., 12.), (24., 12.));
            s.mid("BLOCK", (12., -5.), 4.);
        }
        "Global Macro Block" => {
            s.rect(CUT, 0., 0., 150., 40.);
            s.note(
                "FILE: %file%\nFLOOR: %floor_name%\nDATE: %date%\nTIME: %time%",
                (6., 34.),
                5.5,
                c"",
            );
        }
        "Diamond and Square-Reference" => {
            for i in 0..3 {
                for j in 0..3 {
                    let c = (12. * i as f64, 12. * j as f64);
                    s.area(
                        THIN,
                        &[
                            (c.0 - 6., c.1 - 3.),
                            (c.0 - 3., c.1 - 6.),
                            (c.0 + 3., c.1 - 6.),
                            (c.0 + 6., c.1 - 3.),
                            (c.0 + 6., c.1 + 3.),
                            (c.0 + 3., c.1 + 6.),
                            (c.0 - 3., c.1 + 6.),
                            (c.0 - 6., c.1 + 3.),
                        ],
                    );
                }
            }
            s.dim((-6., -10.), (6., -10.), "12\"");
        }
        "Diamond-Reference" => {
            for i in 0..4 {
                for j in 0..4 {
                    let c = (8. * i as f64, 12. * j as f64);
                    s.area(
                        THIN,
                        &[
                            (c.0 - 4., c.1),
                            (c.0, c.1 - 6.),
                            (c.0 + 4., c.1),
                            (c.0, c.1 + 6.),
                        ],
                    );
                }
            }
            s.dim((-4., -10.), (4., -10.), "8\"");
            s.dim((-8., -6.), (-8., 6.), "12\"");
        }
        "Hex-Reference" => {
            let r = 6. / 3_f64.sqrt();
            for j in 0..5 {
                for i in 0..5 {
                    let x = 6. * i as f64 + if j % 2 == 0 { 0. } else { 3. };
                    s.area(THIN, &polygon((x, 1.5 * r * j as f64), r, 6, 30.));
                }
            }
            s.dim((-3., -6.), (3., -6.), "6\"");
        }
        "Subway-Reference" => {
            for j in 0..6 {
                for i in 0..4 {
                    let x = 6. * i as f64 + if j % 2 == 0 { 0. } else { 3. };
                    let y = 3. * j as f64;
                    s.rect(THIN, x, y, x + 6., y + 3.);
                }
            }
            s.dim((0., -2.), (6., -2.), "6\"");
            s.dim((-2., 0.), (-2., 3.), "3\"");
        }
        _ => return false,
    }
    true
}

fn hardware(s: &mut Sketch, name: &str) -> bool {
    let base = name.trim_start_matches("SIMPSON® ");
    match base {
        "A35" => {
            s.area(
                METAL,
                &[
                    (0., 0.),
                    (4.5, 0.),
                    (4.5, 1.4),
                    (1.4, 1.4),
                    (1.4, 4.5),
                    (0., 4.5),
                ],
            );
            s.line(DASHED, (0., 1.4), (1.4, 1.4));
            holes(
                s,
                &[(0.7, 0.7), (2., 0.7), (3.7, 0.7), (0.7, 2.4), (0.7, 3.8)],
            );
            maker(s, "A35 framing angle, flat view", (1., 3.));
        }
        "MM SIMPSON A35" => {
            s.wood(-3.5, -1.5, 5.5, 0.);
            s.rect(CUT, -1.5, 0., 0., 7.25);
            s.path(HEAVY, &[(0.1, 4.5), (0.1, 0.1), (1.5, 0.1)]);
            s.screw((0.1, 3.4), (-1.3, 3.4), 0.2);
            s.screw((0.9, 0.1), (0.9, -1.3), 0.2);
            maker(s, "A35 framing angle, joining rim to plate", (0.1, 4.));
        }
        "BC4" => {
            post_cap(s, 3.5, 3.5, false);
            maker(s, "BC4 post cap", (2., 3.));
        }
        "CC44" => {
            post_cap(s, 3.5, 3.5, false);
            for x in [2.8, 8.2] {
                s.circle(CUT, (x, 3.), 0.4);
            }
            s.circle(CUT, (5.5, -2.5), 0.4);
            maker(s, "CC44 column cap, bolted", (2., 5.));
        }
        "ECC46" => {
            post_cap(s, 3.5, 5.5, true);
            maker(s, "ECC46 end column cap", (2., 3.));
        }
        "CAST-IN-PLACE A/B" => {
            s.slab(-10., -14., 10., 0.);
            s.wood(-2.75, 0., 2.75, 1.5);
            s.path(HEAVY, &[(0., 3.), (0., -9.), (2.5, -9.)]);
            s.rect(METAL, -1.2, 1.5, 1.2, 1.75);
            s.rect(METAL, -0.6, 1.75, 0.6, 2.4);
            s.tag("Treated sill plate", (2.2, 0.8));
            s.tag("Concrete per plan", (7., -11.));
            maker(s, "Cast-in-place anchor bolt", (0., -5.));
        }
        "CBSQ44" | "CBSQ44 IN CONCRETE" => {
            post_base(s, 3.56, 5.5, 1., base != "CBSQ44");
            s.path(METAL, &[(-0.1, 0.), (-0.1, 1.)]);
            maker(s, "CBSQ44 standoff post base", (0.1, 4.));
        }
        "PB44" | "PB44 IN CONCRETE" => {
            post_base(s, 3.56, 4., 0., base != "PB44");
            maker(s, "PB44 post base", (0.1, 3.));
        }
        "PBS-44-R" => {
            post_base(s, 4., 3.5, 1., false);
            s.dim((0., -2.), (4., -2.), "4\" rough");
            maker(s, "PBS44R standoff base for rough post", (0.1, 3.));
        }
        "DTT2Z FRONT" => {
            s.post(-2.75, 5.5, -2., 12.);
            s.rect(METAL, -1.6, 0., 1.6, 7.);
            holes(
                s,
                &[
                    (-1., 2.6),
                    (1., 2.6),
                    (-1., 4.),
                    (1., 4.),
                    (-1., 5.6),
                    (1., 5.6),
                    (0., 6.4),
                ],
            );
            s.rect(METAL, -0.8, 0., 0.8, 0.4);
            s.line(HEAVY, (0., -3.), (0., 1.6));
            maker(s, "DTT2Z tension tie, front", (1.2, 6.));
        }
        "DTT2Z SIDE" | "SIMPSON HTT5 - SIDE VIEW" => {
            let h = if base.contains("HTT5") { 16. } else { 7. };
            s.post(-3.5, 3.5, -1., h + 6.);
            s.rect(METAL, 0., 0., 0.12, h);
            s.area(METAL, &[(0.12, 0.), (1.7, 0.), (1.7, 1.), (0.12, 3.5)]);
            for i in 0..if h > 10. { 9 } else { 4 } {
                let y = 4. + i as f64 * if h > 10. { 1.25 } else { 0.8 };
                s.screw((0.12, y), (-1.8, y), 0.2);
            }
            s.line(HEAVY, (0.95, -6.), (0.95, 2.));
            s.tag("Threaded rod or anchor per plan", (0.95, -4.));
            let label = if h > 10. {
                "HTT5 tension tie, side"
            } else {
                "DTT2Z tension tie, side"
            };
            maker(s, label, (0.06, h - 0.6));
        }
        "GH46-6" | "GH48" | "GH48-8-R" => {
            let deep = if base == "GH46-6" { 5.5 } else { 7.25 };
            let wide = if base.ends_with("-R") { 4. } else { 3.56 };
            hanger_front(s, wide, deep, 0.);
            if base == "GH48-8-R" {
                s.dim((0., -3.), (wide, -3.), "4\" rough");
            }
            s.rect(METAL, -3.5, deep, wide + 3.5, deep + 0.2);
            s.rect(DASHED, -4.5, -2., wide + 4.5, deep);
            s.tag(
                "Top flange over block wall, width per model",
                (wide + 3., deep + 0.1),
            );
            maker(s, &format!("{base} girder hanger"), (-0.8, deep * 0.5));
        }
        "H1" => {
            roof_tie(s, 2.6, 4.5, 1.4);
            s.rect(METAL, 0.6, 1., 2., 4.5);
            holes(s, &[(1.3, 2.), (1.3, 3.8)]);
            maker(s, "H1 tie, wings on both rafter faces", (4.6, 3.));
        }
        "H1 FRONT" => {
            s.wood(-8., -1.5, 8., 0.);
            s.rect(CUT, -0.75, 0., 0.75, 7.25);
            s.area(
                METAL,
                &[
                    (-3., -1.4),
                    (3., -1.4),
                    (3., 0.),
                    (0.9, 0.3),
                    (0.9, 4.5),
                    (0.75, 4.5),
                    (0.75, 0.),
                    (-0.75, 0.),
                    (-0.75, 4.5),
                    (-0.9, 4.5),
                    (-0.9, 0.3),
                    (-3., 0.),
                ],
            );
            holes(s, &[(-2.3, -0.7), (-1.2, -0.7), (1.2, -0.7), (2.3, -0.7)]);
            maker(s, "H1 tie seen along the rafter", (2.6, -0.4));
        }
        "H2" => {
            roof_tie(s, 7., 4., 1.);
            s.rect(METAL, 2.6, -10., 3.9, -5.);
            holes(s, &[(3.2, -6.), (3.2, -7.5), (3.2, -9.)]);
            maker(s, "H2 tie, extends onto the stud", (3.2, -8.5));
        }
        "H2.5" => {
            roof_tie(s, 2.7, 3.2, 1.3);
            maker(s, "H2.5 tie", (4.2, 1.5));
        }
        "LTP5" => {
            s.rect(METAL, 0., 0., 4.5, 5.1);
            s.line(CENTER, (-1., 2.55), (5.5, 2.55));
            for x in [0.6, 2.25, 3.9] {
                holes(s, &[(x, 0.6), (x, 1.8), (x, 3.3), (x, 4.5)]);
            }
            maker(s, "LTP5 flat plate, centered on joint", (4., 2.6));
        }
        "LUS28" => {
            hanger_front(s, 1.56, 6.6, 0.);
            s.rect(CUT, -5., -1., 6.5, 9.25);
            maker(s, "LUS28 joist hanger, front", (-0.8, 5.));
        }
        "SIMPSON 2D LU28 SIDE" => {
            hanger_side(s, 6.4, 1.5, 0.);
            maker(s, "LU28 joist hanger, side", (0.6, 4.));
        }
        "Simpson LRU26Z" => {
            hanger_side(s, 4.2, 2., 0.5);
            s.tag("Sloped rafter", (11., 9.));
            maker(s, "LRU26Z rafter hanger", (0.8, 2.));
        }
        _ => return false,
    }
    true
}

fn fasteners(s: &mut Sketch, name: &str) -> bool {
    let tail = name.trim_end_matches(['"']).trim_end_matches(" INCH");
    let last = tail.rsplit(' ').next().unwrap_or("");
    let len: f64 = last.parse().unwrap_or(8.);
    let what = match name {
        "CAD NAIL" => {
            fastener(s, 3.5, 0.162, Head::Plain, 0.4);
            "Nail. Size and spacing per schedule"
        }
        "LAG BOLT" => {
            fastener(s, 4., 0.5, Head::Hex, 2.4);
            "Lag screw with washer head"
        }
        "MM DETAIL BOLT LAG" => {
            fastener(s, 8., 0.5, Head::Washer, 5.);
            "Lag screw with separate washer"
        }
        n if n.starts_with("MM DETAIL BOLT LAG ") => {
            fastener(s, len, 0.5, Head::Hex, len * 0.6);
            "Lag screw. Drawn 1/2\" diameter"
        }
        n if n.starts_with("MM DETAIL BOLT THRU ") => {
            fastener(s, len, 0.5, Head::Through, 1.5);
            "Through bolt, nut and washers. Drawn 1/2\" diameter"
        }
        n if n.starts_with("SIMPSON TITEN HD ") => {
            fastener(s, len, 0.625, Head::Hex, len * 0.7);
            maker(
                s,
                "Screw anchor for concrete. Drawn 5/8\" diameter",
                (0.2, -len * 0.5),
            );
            return true;
        }
        n if n.starts_with("TIMBERLOK ") => {
            fastener(s, len, 0.19, Head::Hex, 2.);
            maker(s, "Structural wood screw, hex head", (0.05, -len * 0.4));
            return true;
        }
        "MM SIMPSON STRONGDRIVE" => {
            fastener(s, 6., 0.22, Head::Flat, 2.5);
            maker(s, "Structural wood screw, washer head", (0.05, -2.5));
            return true;
        }
        "SIMPSON STTB" => {
            fastener(s, 7., 0.5, Head::Through, 1.5);
            s.slab(-6., -11., 6., -1.);
            s.tag("Post-installed anchor in concrete", (0.2, -4.));
            maker(s, "Embedment per approval and plan", (0.2, -6.));
            return true;
        }
        "SIMPSON® SB5/8X24" => {
            fastener(s, 24., 0.625, Head::Hook, 6.);
            maker(s, "SB5/8x24 anchor bolt, 5/8\" by 24\"", (0.2, -9.));
            return true;
        }
        "MM DETAIL BOLT ANCHOR J" => {
            fastener(s, 10., 0.5, Head::Hook, 4.);
            "J-bolt. Embedment and projection per plan"
        }
        "MM DETAIL ANCHOR BOLT LAYOUT" => {
            s.rect(CUT, 0., 0., 144., 5.5);
            s.line(CUT, (96., 0.), (96., 5.5));
            for x in [8., 56., 88., 104., 136.] {
                s.rect(THIN, x - 1.5, 1.25, x + 1.5, 4.25);
                s.circle(SOLID, (x, 2.75), 0.4);
            }
            s.dim((0., -6.), (8., -6.), "____");
            s.dim((8., 12.), (56., 12.), "____ max");
            s.dim((88., -6.), (104., -6.), "each side of splice");
            s.tag("Sill plate splice", (96., 3.));
            s.tag("Plate washer and bolt per plan", (136., 3.));
            return true;
        }
        _ => return false,
    };
    s.tag(what, (0., -s.hi.1.max(1.)));
    true
}

fn foundations(s: &mut Sketch, name: &str) -> bool {
    let base = name
        .trim_start_matches("MM DETAIL ")
        .trim_start_matches("FOUNDATION ");
    match base {
        "8\" Double Mat Slab Detail-230116" => {
            s.mono_slab(60., 8., 20., 14., 2);
            slab_notes(s, 8.);
            s.dim((-6., -8.), (-6., 0.), "8\"");
        }
        "DOUBLE MATT SLAB2" => {
            s.mono_slab(60., 10., 26., 18., 2);
            s.sill(0., 5.5);
            slab_notes(s, 10.);
        }
        "DOUBLE MAT SLAB" => {
            s.gravel(0., -14., 72., -10.);
            s.slab(0., -10., 72., 0.);
            s.mats(2., 70., 0., 10., 2);
            s.break_v(0., -10., 0.);
            s.break_v(72., -10., 0.);
            slab_notes(s, 10.);
        }
        "CMU Wall To Footing" => {
            cmu_wall(s, 4);
            s.slab(-8., -10., 16., 0.);
            s.bars(-4., 12., -6.5, 3);
            s.path(HEAVY, &[(3.8, 24.), (3.8, -7.), (10., -7.)]);
            s.tag("Block wall, grout and reinforce per plan", (6., 20.));
            s.tag("Dowel, lap per plan", (3.8, 10.));
            s.tag("Footing per plan", (12., -3.));
        }
        "CURB AND DRAINAGE AT SLAB FND" => {
            s.mono_slab(56., 5., 18., 12., 1);
            s.slab(0., 0., 6., 6.);
            s.drain(-10., -14.);
            s.earth(-34., 0., -4.);
            s.tag("Raised concrete curb", (3., 4.));
            s.tag("Perforated drain in gravel", (-9., -14.));
            slab_notes(s, 5.);
        }
        "DRAINAGE AT SLAB" => {
            s.mono_slab(56., 5., 18., 12., 1);
            s.drain(-10., -15.);
            s.earth(-34., 0., -6.);
            s.tag("Perforated drain in gravel, slope to outlet", (-9., -15.));
            slab_notes(s, 5.);
        }
        "Drainags at Slab-Detail-230116" => {
            s.mono_slab(56., 5., 18., 12., 1);
            s.path(
                HEAVY,
                &[
                    (0., -5.),
                    (-16., -8.),
                    (-26., -13.),
                    (-36., -8.),
                    (-46., -7.),
                ],
            );
            s.arrow(THIN, (-3., -2.), (-22., -7.), 3.);
            s.tag("Drainage swale, slope away from slab", (-26., -13.));
            slab_notes(s, 5.);
        }
        "Detail - Foundation Access" => {
            s.rect(CUT, 0., 0., 72., 32.);
            s.rect(HEAVY, 22., 6., 50., 26.);
            s.rect(THIN, 23.5, 7.5, 48.5, 24.5);
            s.earth(-8., 80., 18.);
            s.path(DASHED, &[(14., 18.), (14., 2.), (58., 2.), (58., 18.)]);
            s.dim((22., 38.), (50., 38.), "____ clear");
            s.tag("Access opening in foundation wall", (44., 22.));
            s.tag("Access well where below grade", (58., 8.));
            s.tag("Weathertight cover", (46., 12.));
        }
        "Detail - Foundation, 24\" PC Stem Wall" => {
            s.stem(0., 8., 24., (16., 8.));
            s.sill(0., 5.5);
            s.earth(-24., 0., -8.);
            s.dim((-12., -24.), (-12., 0.), "24\"");
            s.tag("Poured concrete stem wall", (6., -14.));
            s.tag("Footing per plan", (10., -29.));
        }
        "Detail - Foundation, Thickened Slab" => {
            s.gravel(0., -8., 22., -4.);
            s.gravel(50., -8., 72., -4.);
            s.concrete(&[
                (0., 0.),
                (72., 0.),
                (72., -4.),
                (48., -4.),
                (42., -12.),
                (30., -12.),
                (24., -4.),
                (0., -4.),
            ]);
            s.bars(32., 40., -9., 2);
            s.wall_base(33.25, 5.5, 0., 26., false);
            s.tag("Bearing wall above", (37., 14.));
            s.tag("Slab thickened under load", (40., -7.));
            s.tag("Compacted base", (62., -6.));
        }
        "Detail - Foundation, Typical Pier" | "FND-IntPier" => {
            let round = base.starts_with("Detail");
            s.slab(-12., -20., 12., -12.);
            s.bars(-8., 8., -16.5, 3);
            if round {
                s.slab(-6., -12., 6., 8.);
            } else {
                s.concrete(&[(-9., -12.), (9., -12.), (5., 6.), (-5., 6.)]);
            }
            let top = if round { 8. } else { 6. };
            s.post(-1.75, 3.5, top + 0.5, 34.);
            s.rect(METAL, -1.9, top, 1.9, top + 0.5);
            s.rect(CUT, -26., 34., 26., 43.25);
            s.earth(-34., -9., 0.);
            s.earth(9., 34., 0.);
            s.tag("Girder per plan", (18., 38.));
            s.tag("Post and base connector", (1.5, 14.));
            s.tag(
                if round {
                    "Concrete pier"
                } else {
                    "Tapered pier block"
                },
                (4., 2.),
            );
            s.tag("Footing per plan", (9., -18.));
        }
        "Detail - Foundation, Typical Stem Wall" => {
            crawl(s);
            s.sill(0., 5.5);
            s.floor(0., 44., 1.5, 9.25, false);
            s.tag("Floor framing per plan", (30., 6.));
        }
        "Detail-Typical Stem Wall" => {
            s.stem(0., 6., 28., (15., 7.));
            s.sill(0., 5.5);
            s.floor(0., 40., 1.5, 9.25, true);
            s.drain(-13., -32.);
            s.earth(-28., 0., -8.);
            s.tag("Floor joists parallel to wall", (13., 6.));
            s.tag("Concrete stem wall", (4., -14.));
            s.tag("Footing drain", (-12., -32.));
        }
        "Haunch at (E) Slab Detail-230116" | "TYP.HAUNCH" => {
            let existing = base.starts_with("Haunch");
            s.concrete(&[
                (0., 0.),
                (60., 0.),
                (60., -5.),
                (40., -5.),
                (34., -14.),
                (22., -14.),
                (16., -5.),
                (0., -5.),
            ]);
            s.bars(24., 32., -11., 2);
            s.gravel(0., -9., 14., -5.);
            s.gravel(42., -9., 60., -5.);
            if existing {
                s.line(HEAVY, (22., 0.), (22., -14.));
                s.line(CUT, (14., -2.5), (32., -2.5));
                s.tag("Existing slab edge", (21., -1.));
                s.tag("Dowel into existing slab per plan", (15., -2.5));
            }
            s.tag("New haunch, reinforce per plan", (28., -9.));
            s.tag("Compacted base", (52., -7.));
        }
        "SLAB TO RAISED DOWEL" => {
            s.stem(0., 8., 26., (16., 8.));
            s.slab(8.5, -18., 56., -14.);
            s.gravel(8.5, -22., 56., -18.);
            s.path(HEAVY, &[(3., -16.), (22., -16.)]);
            s.sill(0., 5.5);
            s.floor(-40., 5.5, 1.5, 9.25, false);
            s.tag("Dowel, slab to stem wall", (18., -16.));
            s.tag("Slab on grade", (44., -15.));
            s.tag("Raised floor framing", (-24., 6.));
        }
        "SLAB TYP." => {
            s.mono_slab(60., 4., 16., 12., 1);
            s.wall_base(0., 3.5, 0., 26., true);
            s.earth(-22., 0., -6.);
            slab_notes(s, 4.);
            s.tag("Framed wall and anchor per plan", (2., 12.));
        }
        "SLAB UNDERPINNING" => {
            s.mono_slab(56., 5., 16., 12., 1);
            s.slab(-4., -40., 18., -16.);
            s.bars(0., 14., -36., 3);
            s.line(HEAVY, (6., -34.), (6., -8.));
            s.earth(-26., -4., -4.);
            s.tag("Existing slab and footing", (8., -10.));
            s.tag("New underpinning, place in sections", (14., -28.));
            s.tag("Dowel or dry pack per engineer", (6., -17.));
        }
        "SLAB W/CURB" => {
            s.mono_slab(56., 4., 16., 12., 1);
            s.slab(0., 0., 6., 8.);
            s.wall_base(0., 5.5, 8., 34., false);
            slab_notes(s, 4.);
            s.tag("Concrete curb below wall", (4., 5.));
        }
        "Slab With Raised Curb Detail-230116" => {
            s.mono_slab(56., 5., 20., 14., 1);
            s.slab(0., 0., 8., 6.);
            s.line(HEAVY, (4., 4.5), (4., -14.));
            s.earth(-22., 0., 1.);
            slab_notes(s, 5.);
            s.tag("Raised curb with vertical bars", (4., 3.));
        }
        "Slab On Grade Detail 230116" => {
            s.mono_slab(60., 5., 18., 12., 1);
            s.earth(-24., 0., -6.);
            slab_notes(s, 5.);
        }
        "TIE-IN TO EXISTING SLAB" | "Tie-in to Existing Slab Detail-230116" => {
            let edge = base.starts_with("Tie-in");
            s.slab(0., -4., 30., 0.);
            if edge {
                s.concrete(&[
                    (30.4, 0.),
                    (72., 0.),
                    (72., -4.),
                    (46., -4.),
                    (40., -14.),
                    (30.4, -14.),
                ]);
                s.bars(33., 38., -11., 2);
            } else {
                s.slab(30.4, -4., 72., 0.);
            }
            s.line(HEAVY, (22., -2.), (44., -2.));
            s.gravel(0., -8., 28., -4.);
            s.break_v(0., -4., 0.);
            s.break_v(72., -4., 0.);
            s.tag("Existing slab", (12., -1.));
            s.tag("New slab", (60., -1.));
            s.tag("Dowel in adhesive per plan", (40., -2.));
            s.tag("Joint, clean and roughen edge", (30.2, -3.));
        }
        "Deck Ledger Foundation Detail" => {
            crawl(s);
            s.sill(0., 5.5);
            s.floor(0., 40., 1.5, 9.25, false);
            s.wood(-2., -8., -0.4, -0.5);
            s.rect(THIN, -40., -8., -2., -0.5);
            s.screw((-2.2, -4.), (6., -4.), 0.8);
            s.tag("Ledger anchored to concrete per plan", (-1.2, -3.));
            s.tag("Deck joist and hanger", (-24., -4.));
        }
        "FB DETAIL FOUNDATION" => {
            s.slab(-6., -8., 17., 0.);
            s.foam(0., 0., 2.6, 48.);
            s.slab(2.6, 0., 8.6, 48.);
            s.foam(8.6, 0., 11.2, 48.);
            for y in [8., 24., 40.] {
                s.line(THIN, (1., y), (10.2, y));
                s.bar((5.6, y + 0.5));
            }
            s.tag("Insulating form", (1.3, 30.));
            s.tag("Concrete core, reinforce per plan", (6., 36.));
            s.tag("Form tie", (9.6, 24.));
            s.tag("Footing per plan", (13., -5.));
        }
        "CMU 8X8X16" | "CMU 8X8X8" => {
            let w = if base.ends_with("16") { 15.625 } else { 7.625 };
            s.rect(CUT, 0., 0., w, 7.625);
            if w > 10. {
                s.rect(THIN, 1.25, 1.25, 7.2, 6.375);
                s.rect(THIN, 8.425, 1.25, w - 1.25, 6.375);
            } else {
                s.rect(THIN, 1.25, 1.25, w - 1.25, 6.375);
            }
            s.rect(CUT, 0., 12., w, 19.625);
            s.dim((0., -3.), (w, -3.), &format!("{} 5/8\"", w.floor()));
            s.dim((-3., 12.), (-3., 19.625), "7 5/8\"");
            s.tag("Plan", (w - 0.6, 4.));
            s.tag("Face", (w - 1., 16.));
        }
        "DOOR BUCK OUT 1/2" => {
            s.cmu(0., 0., 7.625);
            s.wood(7.7, 0., 9.2, 7.625);
            s.screw((9.3, 4.), (3., 4.), 0.6);
            s.rect(THIN, 9.7, 1.2, 11., 6.4);
            s.tag("Treated buck", (8.4, 6.));
            s.tag("Anchor to wall per plan", (9., 4.));
            s.tag("Door frame, shim and seal", (10.4, 2.));
        }
        "FLOOR SYS POST 19B" | "FLOOR SYS POST FRAME 19A" => {
            s.slab(-12., -12., 12., 0.);
            s.post(-2.75, 5.5, 0.5, 40.);
            s.rect(METAL, -3., 0., 3., 0.5);
            s.rect(CUT, -30., 40., 30., 49.25);
            s.floor(-30., 30., 49.25, 9.25, true);
            if base.contains("FRAME") {
                for k in [-1., 1.] {
                    s.member(CUT, (2.75 * k, 22.), (22. * k, 39.), 3.5);
                }
                s.tag("Knee brace", (14., 32.));
            }
            s.tag("Floor framing", (20., 54.));
            s.tag("Beam per plan", (24., 45.));
            s.tag("Post and connectors per plan", (2., 14.));
            s.tag("Pad footing per plan", (8., -7.));
        }
        "CRAWL DROPPED IN TOP HANGERS"
        | "CRAWL DROPPED ON BEAMS"
        | "CRAWL DROPPED ON KNEE WALL"
        | "CRAWL DROPPED ON LEDGE"
        | "CRAWL DROPPED ON PT LEGS"
        | "CRAWL DROPPED WITH EMBEDDED PT LEDGER" => {
            crawl(s);
            s.sill(0., 5.5);
            let y = -9.25;
            s.rect(CUT, 9., y, 44., 0.);
            s.panel(9., 0., 44., 0.75);
            s.break_v(44., y, 0.);
            s.wall_base(0., 5.5, 1.5, 30., true);
            let label = match base.rsplit(' ').next().unwrap_or("") {
                "HANGERS" => {
                    s.path(
                        HEAVY,
                        &[(4., 1.6), (8.8, 1.6), (8.8, y - 0.2), (12., y - 0.2)],
                    );
                    "Top flange hanger on sill"
                }
                "BEAMS" => {
                    s.wood(12., y - 7.25, 15.5, y);
                    s.post(12., 3.5, -28., y - 7.25);
                    "Beam and posts beside wall"
                }
                "WALL" => {
                    s.wood(10., y - 1.5, 13.5, y);
                    s.rect(THIN, 10., -26.5, 13.5, y - 1.5);
                    s.wood(10., -28., 13.5, -26.5);
                    "Framed knee wall on footing"
                }
                "LEDGE" => {
                    s.slab(8., -30., 13., y - 1.5);
                    s.wood(8.5, y - 1.5, 12.5, y);
                    "Concrete ledge and treated plate"
                }
                "LEGS" => {
                    s.wood(8.1, -29.9, 9.6, y);
                    s.screw((9.8, -16.), (4., -16.), 0.6);
                    "Treated legs fastened to wall"
                }
                _ => {
                    s.wood(6.5, y, 8., 0.);
                    s.screw((8.2, -4.6), (3., -4.6), 0.6);
                    "Treated ledger cast into wall"
                }
            };
            s.tag(label, (10., y - 0.7));
            s.tag("Dropped floor joists per plan", (34., -5.));
        }
        "CRAWLSPACE TYP. 1/2\"" | "CRAWLSPACE TYP. ¾\"" => {
            crawl(s);
            s.sill(0., 5.5);
            s.floor(0., 44., 1.5, 9.25, false);
            s.wall_base(0., 5.5, 11.5, 38., true);
            s.panel(-0.5, 0., 0., 38.);
            s.batt(1.5, 1.8, 44., 10.);
            if base.contains('¾') {
                s.drain(-12., -35.);
                s.tag("Footing drain", (-11., -35.));
            }
            s.tag("Wall sheathing", (-0.25, 24.));
            s.tag("Insulated floor framing", (30., 6.));
            let scale = base.trim_start_matches("CRAWLSPACE TYP. ");
            s.tag(&format!("Intended plot scale {scale} = 1'-0\""), (4., 30.));
        }
        "GARAGE SLAB TYP." => {
            s.stem(0., 8., 28., (16., 8.));
            s.concrete(&[(8.5, -8.), (60., -8.6), (60., -12.6), (8.5, -12.)]);
            s.gravel(8.5, -16.6, 60., -12.6);
            s.sill(0., 5.5);
            s.earth(-24., 0., -10.);
            s.tag("Garage slab, slope to door", (44., -10.));
            s.tag("Isolation joint", (8.2, -10.));
            s.tag("Stem wall and footing per plan", (6., -20.));
        }
        "SLAB INSIDE STEM" => {
            s.stem(0., 8., 28., (16., 8.));
            s.foam(8., -14., 10., 0.);
            s.slab(10., -4., 60., 0.);
            s.gravel(10., -8., 60., -4.);
            s.sill(0., 5.5);
            s.earth(-24., 0., -8.);
            s.tag("Edge insulation", (9., -9.));
            slab_notes(s, 4.);
        }
        "SLAB ON GRADE" => {
            s.mono_slab(60., 4., 18., 12., 1);
            s.sill(0., 5.5);
            s.foam(-2., -18., 0., 0.);
            s.earth(-26., -2., -8.);
            s.tag("Edge insulation, protect above grade", (-1., -5.));
            slab_notes(s, 4.);
        }
        "SLAB ON GRADE (TEXAS)" => {
            s.mono_slab(72., 5., 30., 12., 1);
            s.concrete(&[(44., -5.), (62., -5.), (58., -30.), (48., -30.)]);
            s.bars(50., 56., -26., 2);
            s.earth(-24., 0., -8.);
            s.tag("Interior grade beam", (54., -18.));
            s.tag("Slab strands or bars per engineer", (30., -2.));
            s.tag("Perimeter grade beam", (9., -22.));
        }
        "SONOTUBE 16\"" | "SONOTUBE 24\"" => {
            let w = if base.contains("16") { 16. } else { 24. };
            let r = w * 0.5;
            s.slab(-r, -42., r, 6.);
            for x in [-r + 3., r - 3.] {
                s.line(HEAVY, (x, -39.), (x, 3.));
            }
            for i in 0..5 {
                let y = -36. + 9. * i as f64;
                s.line(THIN, (-r + 3., y), (r - 3., y));
            }
            s.earth(-r - 24., -r, 0.);
            s.earth(r, r + 24., 0.);
            s.post(-2.75, 5.5, 7., 28.);
            s.rect(METAL, -3., 6., 3., 7.);
            s.dim((-r, 32.), (r, 32.), &format!("{w}\" dia."));
            s.tag("Form tube, depth per frost and soil", (r, -14.));
            s.tag("Reinforcing per plan", (r - 3., -30.));
            s.tag("Post base", (2.5, 6.5));
        }
        "STEPPED 01" | "STEPPED 02" => {
            let count = if base.ends_with('1') { 1 } else { 3 };
            let (run, rise) = if count == 1 { (48., 24.) } else { (28., 12.) };
            let mut top = vec![(0., 0.)];
            let mut low = vec![(0., -8.)];
            for i in 0..=count {
                let (x, y) = ((i + 1) as f64 * run, rise * i as f64);
                if i > 0 {
                    top.push((i as f64 * run, y));
                    low.push((i as f64 * run + 8., y - 8.));
                }
                top.push((x, y));
                low.push((x + if i < count { 8. } else { 0. }, y - 8.));
            }
            let wide = (count + 1) as f64 * run;
            let high = rise * count as f64 + 30.;
            let mut outline = top.clone();
            outline.extend(low.into_iter().rev());
            s.concrete(&outline);
            let mut bar: Vec<P> = top.iter().map(|p| (p.0 + 4., p.1 - 4.)).collect();
            if let Some(end) = bar.last_mut() {
                end.0 -= 8.;
            }
            s.path(HEAVY, &bar);
            s.path(
                CUT,
                &[
                    (0., 0.),
                    (0., high),
                    (wide, high),
                    (wide, rise * count as f64),
                ],
            );
            s.tag("Stem wall, level top", (wide * 0.7, high - 4.));
            s.tag("Step run and rise per code", (run, rise * 0.5));
            s.tag("Lap reinforcing through step", (run * 0.5, -4.));
        }
        "THICKED AT OH DOOR" => {
            s.concrete(&[
                (0., -0.8),
                (14., 0.),
                (64., 0.6),
                (64., -3.4),
                (22., -4.),
                (14., -14.),
                (0., -14.),
            ]);
            s.bars(3., 11., -10., 2);
            s.gravel(22., -7.6, 64., -4.);
            s.rect(THIN, 6., 0.4, 8., 34.);
            s.slab(-36., -5., -0.6, -1.);
            s.break_h(34., 6., 8.);
            s.tag("Overhead door", (7., 22.));
            s.tag("Thickened slab edge", (8., -8.));
            s.tag("Joint at driveway", (-0.3, -3.));
            s.tag("Floor slopes to door", (44., 0.3));
        }
        "TO STEP CONNECTION" => {
            s.stem(0., 8., 34., (16., 8.));
            s.concrete(&[
                (-0.5, -4.),
                (-13., -4.),
                (-13., -11.),
                (-26., -11.),
                (-26., -18.),
                (-38., -18.),
                (-38., -24.),
                (-0.5, -24.),
            ]);
            s.line(HEAVY, (5., -14.), (-20., -14.));
            s.gravel(-38., -28., -0.5, -24.);
            s.tag("Concrete steps", (-10., -8.));
            s.tag("Dowel into foundation per plan", (-4., -14.));
            s.tag("Stem wall", (5., -24.));
        }
        "HEATED BASEMENT (NEW)" => {
            s.stem(0., 8., 72., (18., 8.));
            s.foam(-2., -72., 0., -0.);
            s.foam(8.5, -76., 52., -74.);
            s.slab(8.5, -74., 52., -70.);
            s.gravel(9., -80., 52., -76.);
            s.sill(0., 5.5);
            s.floor(0., 52., 1.5, 9.25, false);
            s.drain(-12., -76.);
            s.earth(-30., -2., -8.);
            s.tag("Continuous exterior insulation", (-1., -40.));
            s.tag("Basement wall per plan", (6., -30.));
            s.tag("Insulation below slab", (36., -75.));
            s.tag("Footing drain", (-11., -76.));
        }
        "HELICAL PIER" => {
            s.rect(METAL, -0.9, -72., 0.9, 0.);
            s.area(METAL, &[(-0.9, -72.), (0.9, -72.), (0., -77.)]);
            for (y, r) in [(-44., 6.), (-56., 5.), (-68., 4.)] {
                s.curve(
                    CUT,
                    &[
                        (-r, y - 1.5),
                        (-r * 0.4, y - 1.),
                        (r * 0.4, y + 1.),
                        (r, y + 1.5),
                    ],
                );
                s.line(CUT, (-r, y - 1.5), (r, y + 1.5));
            }
            s.slab(-14., 0., 14., 18.);
            s.rect(METAL, -4., 0., 4., 0.75);
            s.earth(-34., -1., -2.);
            s.earth(1., 34., -2.);
            s.tag("Pier cap in concrete", (3., 0.4));
            s.tag("Steel shaft, depth by torque and engineer", (0.8, -30.));
            s.tag("Helical plate", (4., -56.));
        }
        "HVAC TUNNEL" => {
            s.slab(0., -4., 88., 0.);
            s.slab(20., -40., 26., -4.);
            s.slab(62., -40., 68., -4.);
            s.slab(20., -46., 68., -40.);
            s.circle(CUT, (36., -18.), 8.);
            s.rect(CUT, 47., -26., 59., -14.);
            s.tag("Slab over tunnel per engineer", (76., -2.));
            s.tag("Supply duct", (42., -14.));
            s.tag("Return duct", (58., -22.));
            s.tag("Tunnel wall", (65., -34.));
        }
        "INTERIOR CRAWLSPACE ACCESS" => {
            s.floor(0., 88., 0., 9.25, true);
            s.rect(MASK, 30., -1., 58., 12.);
            for x in [28.5, 58.] {
                s.wood(x, 0., x + 1.5, 9.25);
            }
            s.panel(30.2, 9.25, 57.8, 10.);
            s.foam(31., 4., 57., 9.2);
            s.earth(0., 88., -20.);
            s.dim((30., 16.), (58., 16.), "____ clear");
            s.tag("Insulated, gasketed hatch", (54., 9.6));
            s.tag("Opening framed all around", (58.8, 5.));
            s.tag("Clearance below per code", (70., -14.));
        }
        "FND COMMON" => {
            crawl(s);
            s.sill(0., 5.5);
            s.floor(0., 44., 1.5, 9.25, true);
            s.wall_base(0., 5.5, 11.5, 34., false);
            s.tag("Floor and wall framing per plan", (4., 20.));
        }
        "FND GRADE BEAMW/PIER" => {
            s.slab(0., -20., 12., 0.);
            s.slab(-2., -64., 14., -20.);
            for x in [2., 10.] {
                s.line(HEAVY, (x, -61.), (x, -4.));
            }
            s.bars(3., 9., -16., 2);
            s.bars(3., 9., -4., 2);
            s.slab(12., -4., 56., 0.);
            s.gravel(14.5, -8., 56., -4.);
            s.earth(-24., 0., -5.);
            s.tag("Grade beam per engineer", (10., -11.));
            s.tag("Drilled pier, depth per soil report", (12., -46.));
            s.tag("Slab on grade", (40., -2.));
        }
        "FND W/RETENTION/RAISED FLOOR" => {
            s.stem(0., 8., 48., (34., 10.));
            s.earth(-34., 0., -4.);
            s.earth(8., 48., -42.);
            s.drain(-9., -42.);
            s.line(HEAVY, (-0.3, -48.), (-0.3, -4.));
            s.sill(0., 5.5);
            s.floor(0., 48., 1.5, 9.25, false);
            s.tag("Retained soil", (-20., -5.));
            s.tag("Waterproofing and drain", (-0.3, -30.));
            s.tag("Retaining wall per engineer", (6., -24.));
            s.tag("Raised floor", (34., 6.));
        }
        "FND-RaisedToSlabOnFill" => {
            s.stem(0., 8., 34., (16., 8.));
            s.sill(0., 5.5);
            s.floor(-44., 5.5, 1.5, 9.25, false);
            s.slab(8.5, -2., 56., 2.);
            s.gravel(8.5, -8., 56., -2.);
            s.earth(8.5, 56., -9.);
            s.earth(-44., 0., -26.);
            s.tag("Raised floor", (-26., 6.));
            s.tag("Slab on compacted fill", (42., 0.));
            s.tag("Shared stem wall", (6., -20.));
        }
        "block_25" => {
            s.slab(0., 0., 24., 12.);
            s.bars(4., 20., 4., 3);
            s.path(
                DASHED,
                &[(3., 3.), (21., 3.), (21., 9.), (3., 9.), (3., 3.)],
            );
            s.tag("Reinforced footing section", (18., 7.));
        }
        "WSW FND" => {
            s.slab(-12., -24., 36., 0.);
            for x in [2., 22.] {
                s.line(HEAVY, (x, -18.), (x, 4.));
                s.rect(METAL, x - 1.5, -18.5, x + 1.5, -18.);
            }
            s.rect(METAL, 0., 0., 24., 40.);
            s.break_h(40., 0., 24.);
            s.bars(-8., 32., -20., 5);
            s.earth(-34., -12., -6.);
            maker(s, "Prefabricated shear panel", (18., 26.));
            s.tag("Anchors set by template, per maker", (22., -12.));
            s.tag("Footing per engineer", (30., -14.));
        }
        _ => return false,
    }
    true
}

fn decks(s: &mut Sketch, name: &str) -> bool {
    match name.trim_start_matches("MM DETAIL ") {
        "D8-DECK DETAIL" | "DECK 01" => {
            let steps = name.starts_with("D8");
            s.slab(-6., -36., 6., 2.);
            s.earth(-30., -6., 0.);
            s.earth(6., 84., 0.);
            s.post(-2.75, 5.5, 3., 30.);
            s.rect(CUT, -14., 30., 14., 39.25);
            s.rect(CUT, -18., 39.25, 84., 46.5);
            deck_boards(s, -19., 84., 46.5);
            if steps {
                s.wood(84., 39.25, 85.5, 46.5);
                s.rect(CUT, 85.5, 30., 91., 90.);
                s.tag("House wall and ledger", (86., 60.));
            } else {
                guard(s, -18., 47.5);
                s.tag("Guard per code", (-16.5, 70.));
            }
            s.tag("Deck boards", (50., 47.));
            s.tag("Joists per plan", (54., 43.));
            s.tag("Beam per plan", (12., 34.));
            s.tag("Post, base and footing per plan", (2., 16.));
        }
        "DECK LEDGER" | "DECK TO HOUSE 1/2" => {
            let flush = name == "DECK LEDGER";
            s.floor(0., 40., 0., 9.25, false);
            s.wood(0., -1.5, 5.5, 0.);
            s.wall_base(0., 5.5, 10., 36., true);
            s.panel(-0.5, -6., 0., 36.);
            let y = if flush { 1.5 } else { 0. };
            let gap = if flush { 0. } else { 0.5 };
            s.wood(-2. - gap, y, -0.5 - gap, y + 7.25);
            s.rect(CUT, -46., y, -2.1 - gap, y + 7.25);
            deck_boards(s, -46., -2. - gap, y + 7.25);
            for t in [2., 5.] {
                s.screw((-2.3 - gap, y + t), (3., y + t), 0.7);
            }
            s.path(
                HEAVY,
                &[
                    (-0.6, y + 14.),
                    (-0.6, y + 7.6),
                    (-2.4 - gap, y + 7.4),
                    (-2.4 - gap, y + 6.4),
                ],
            );
            if !flush {
                s.tag("Drainage spacers", (-0.75, 3.));
            }
            s.tag("Ledger flashing, lap to drain", (-0.6, y + 12.));
            s.tag("Ledger fasteners per plan", (2., y + 2.));
            s.tag("Joist hanger and tension tie per plan", (-4., y + 3.));
            s.tag("House floor framing", (28., 5.));
        }
        "FRM-DECK-RAIL" | "RAILING AT DECK" | "DECK POSTS AT RIM" => {
            s.rect(CUT, 1.5, 0., 48., 9.25);
            s.wood(0., 0., 1.5, 9.25);
            deck_boards(s, -1., 48., 9.25);
            match name {
                "FRM-DECK-RAIL" => {
                    s.wood(1.5, 0., 3., 9.25);
                    s.post(3., 3.5, 0., 50.);
                    s.tag("Post inside rim with blocking", (4., 30.));
                }
                "RAILING AT DECK" => {
                    guard(s, 0., 10.25);
                    s.tag("Guard bolted to framing", (1.5, 36.));
                }
                _ => {
                    s.post(-3.5, 3.5, 0., 50.);
                    s.tag("Post outside rim", (-2., 30.));
                }
            }
            for y in [2.5, 6.8] {
                s.screw((-4., y), (8., y), 0.7);
            }
            s.dim((-10., 10.25), (-10., 50.), "____");
            s.tag("Bolts and tension tie per plan", (7., 2.5));
            s.tag("Deck joists", (36., 4.));
        }
        "FRM-KNEE BRACE" | "KneeBrace" => {
            let pair = name == "FRM-KNEE BRACE";
            s.post(-2.75, 5.5, -60., 0.);
            s.rect(CUT, -44., 0., 44., 9.25);
            s.member(CUT, (2.75, -26.), (26., 0.), 3.5);
            if pair {
                s.member(CUT, (-2.75, -26.), (-26., 0.), 3.5);
            } else {
                s.circle(METAL, (4.5, -23.), 0.8);
                s.circle(METAL, (23.5, 4.), 0.8);
            }
            s.break_h(-60., -2.75, 2.75);
            s.tag("Beam per plan", (38., 5.));
            s.tag("Knee brace, bolts per plan", (15., -12.));
            s.tag("Post per plan", (2., -44.));
        }
        "POST AND PIER AT DECK" => {
            s.concrete(&[
                (-6., 4.),
                (6., 4.),
                (6., -24.),
                (12., -32.),
                (-12., -32.),
                (-6., -24.),
            ]);
            s.post(-2.75, 5.5, 5., 40.);
            s.rect(METAL, -3., 4., 3., 5.);
            s.earth(-30., -6., 0.);
            s.earth(6., 30., 0.);
            s.rect(CUT, -30., 40., 30., 49.25);
            s.tag("Drop beam", (24., 44.));
            s.tag("Post cap and base per plan", (2.8, 38.));
            s.tag("Flared pier, below frost", (9., -29.));
        }
        "RAFTER ROOF AT DECK" | "TRUSS ROOF AT DECK" => {
            let truss = name.starts_with("TRUSS");
            s.wood(0., -9.25, 3.5, 0.);
            s.post(0., 3.5, -44., -9.25);
            let top = if truss {
                s.heel(1. / 3., 5., 16., 60.)
            } else {
                s.rafter(1. / 3., 7.25, 16., 60.)
            };
            s.roofing(1. / 3., top, 16., 60.);
            s.break_h(-44., 0., 3.5);
            s.path(HEAVY, &[(3.6, 3.), (3.6, -6.)]);
            s.tag(
                if truss { "Roof truss" } else { "Rafter" },
                (30., 10. + top * 0.5),
            );
            s.tag("Uplift connector per plan", (3.6, -4.));
            s.tag("Porch beam", (2., -7.));
            s.tag("Post per plan", (3., -30.));
        }
        _ => return false,
    }
    true
}

fn deck_boards(s: &mut Sketch, x0: f64, x1: f64, y: f64) {
    let count = ((x1 - x0) / 5.7).floor() as i32;
    let step = (x1 - x0) / count.max(1) as f64;
    for i in 0..count {
        let x = x0 + step * i as f64;
        s.rect(THIN, x, y, x + step - 0.2, y + 1.);
    }
}

fn guard(s: &mut Sketch, x: f64, y: f64) {
    s.post(x, 3.5, y, y + 37.);
    s.rect(CUT, x - 1., y + 37., x + 4.5, y + 38.5);
    s.rect(THIN, x + 1., y + 3., x + 2.5, y + 6.);
    s.rect(THIN, x + 1., y + 33.5, x + 2.5, y + 37.);
}

fn roofs(s: &mut Sketch, name: &str) -> bool {
    let base = name
        .trim_start_matches("MM DETAIL ")
        .trim_start_matches("ROOF ");
    let third = 1. / 3.;
    match base {
        "BLIND PLATE DETAIL" => {
            s.slope(CUT, [-10., 60.], 0.5, 0., 8.);
            s.slope(THIN, [-10., 60.], 0.5, 8., 0.6);
            s.slope(CUT, [16., 34.], 0.5, 8.6, 1.7);
            s.slope(CUT, [22., 60.], 0.25, 18.5, 7.5);
            s.tag("Existing or main roof framing", (4., 6.));
            s.tag("Flat plate fastened through sheathing", (20., 19.5));
            s.tag("Overbuilt rafter", (52., 34.));
        }
        "CALIFORNIA FRAME" => {
            s.rect(CUT, 0., 0., 192., 120.);
            for i in 1..12 {
                let x = 16. * i as f64;
                s.line(LIGHT, (x, 0.), (x, 120.));
            }
            s.area(
                Pen { weight: 2., ..MASK },
                &[(36., 0.), (96., 84.), (156., 0.)],
            );
            s.line(CUT, (96., 0.), (96., 84.));
            for i in 1..4 {
                let (y, half) = (18. * i as f64, 60. - 12.86 * i as f64);
                s.line(THIN, (96. - half, y), (96. + half, y));
            }
            s.tag("Main roof framing below", (176., 90.));
            s.tag("Valley plates over sheathing", (130., 36.));
            s.tag("Overbuilt ridge", (96., 60.));
            s.tag("Overbuilt jack rafters", (112., 36.));
        }
        "California Frame" => {
            s.slope(CUT, [0., 120.], 0.4, 0., 6.);
            s.slope(THIN, [0., 120.], 0.4, 6., 0.6);
            s.rect(CUT, 10., 50., 104., 55.5);
            for i in 0..4 {
                let x = 20. + 18. * i as f64;
                s.rect(THIN, x, 0.4 * x + 8., x + 1.5, 50.);
            }
            s.slope(CUT, [98., 114.], 0.4, 6.6, 1.5);
            s.tag("Overbuilt ridge, level", (70., 53.));
            s.tag("Posts to framing below", (39., 38.));
            s.tag("Main roof sheathing continues", (90., 42.3));
        }
        "ENERGY HEEL"
        | "ENERGY HEEL AT WALL"
        | "TYP ENERGY HEEL TRUSS"
        | "Raised Heel Roof Truss Detail"
        | "PLYWOOD TO ENERGY HEEL TRUSS" => {
            let (heel, tail) = match base {
                "ENERGY HEEL" => (14., 18.),
                "ENERGY HEEL AT WALL" => (12., 12.),
                "TYP ENERGY HEEL TRUSS" => (15., 24.),
                "PLYWOOD TO ENERGY HEEL TRUSS" => (16., 12.),
                _ => (18., 20.),
            };
            s.eave_wall(5.5);
            let top = s.heel(third, heel, tail, 56.);
            s.roofing(third, top, tail, 56.);
            attic(s, 5., 54., heel - 7.);
            match base {
                "PLYWOOD TO ENERGY HEEL TRUSS" => {
                    s.panel(-0.5, 0., 0., heel - 3.);
                    s.nails(-0.25, 1., -0.25, heel - 4., 5);
                    s.tag("Wall panel continues over truss heel", (-0.25, heel * 0.6));
                }
                "ENERGY HEEL AT WALL" => {
                    s.block(-1.5, 0., 0., heel - 5.);
                    s.tag("Blocking between heels", (-0.8, 4.));
                }
                "TYP ENERGY HEEL TRUSS" => {
                    s.path(HEAVY, &[(3.8, 3.), (3.8, -5.)]);
                    s.tag("Uplift connector per plan", (3.8, -4.));
                }
                "ENERGY HEEL" => {
                    s.dim((-6., 0.), (-6., heel), "Heel ____");
                }
                _ => {
                    s.path(
                        DASHED,
                        &[(-2., heel - 5.), (0.5, heel + 1.), (30., heel + 6.)],
                    );
                    s.tag("Baffle", (0.5, heel + 1.));
                }
            }
            eave_notes(s, third, top, "Raised heel truss per plan");
        }
        "EXISTING ROOF CUT BACK" => {
            s.wall_top(0., 5.5, -30., 0., false);
            s.slope(CUT, [0., 60.], third, 0., 7.6);
            s.slope(DASHED, [-20., 0.], third, 0., 7.6);
            s.line(HEAVY, (0., -2.), (0., 10.));
            s.rect(CUT, -40., -6., -1.6, 1.25);
            s.wood(-1.5, -6., 0., 1.25);
            s.tag("Existing roof remains", (40., 17.));
            s.tag("Existing overhang removed", (-14., 0.));
            s.tag("Cut line at wall", (0., 9.));
            s.tag("New framing and ledger per plan", (-20., -2.));
        }
        "Gable End Connection" => {
            gable(s, 34.);
            s.path(HEAVY, &[(3.7, 5.), (3.7, 0.1), (6., 0.1)]);
            s.wood(4., 0., 27.5, 1.5);
            s.tag("Framing angle, spacing per plan", (3.7, 4.));
            s.tag("Flat blocking", (20., 0.8));
        }
        "LAYOUT. SKYLIGHT WELL" => {
            s.slope(CUT, [0., 40.], third, 40., 8.);
            s.slope(CUT, [72., 116.], third, 40., 8.);
            s.member(CUT, (40., 62.), (72., 72.7), 3.);
            s.rect(CUT, 0., 0., 28., 5.5);
            s.rect(CUT, 84., 0., 116., 5.5);
            s.line(CUT, (28., 0.), (40., 53.));
            s.line(CUT, (84., 0.), (72., 64.));
            s.batt(4., 6., 26., 14.);
            s.tag("Skylight and curb", (60., 69.));
            s.tag("Insulated well walls, splay per plan", (81., 16.));
            s.tag("Headers at roof and ceiling", (92., 4.));
            s.dim((28., -6.), (84., -6.), "Well opening ____");
        }
        "R-FRM-EAV-TRUSS-4-12" => {
            s.eave_wall(3.5);
            let top = s.heel(third, 4.5, 24., 56.);
            s.roofing(third, top, 24., 56.);
            s.rect(THIN, -24., -4.5, -0.5, -4.);
            s.area(THIN, &[(32., 32.), (44., 32.), (44., 36.)]);
            s.mid("12", (38., 30.), 1.8);
            s.mid("4", (46., 34.), 1.8);
            s.tag("Boxed soffit", (-12., -4.2));
            eave_notes(s, third, top, "Roof truss, 4:12 pitch");
        }
        "R-FRM-SCISSORS-ENERGY" => {
            s.truss(288., 0.5, 14., 0.2, 18.);
            s.tag("Scissor truss, raised heel", (190., 62.));
            s.tag("Sloped bottom chord", (240., 9.));
            s.tag("Webs and bearing per truss maker", (144., 60.));
        }
        "R-FRM-VALLEY" | "VALLEY" => {
            s.rect(DASHED, 0., 0., 160., 160.);
            s.line(HEAVY, (0., 0.), (160., 160.));
            for i in 1..10 {
                let t = 16. * i as f64;
                s.line(THIN, (t, t), (t, 160.));
                s.line(THIN, (t, t), (160., t));
            }
            s.tag("Valley member per plan", (130., 130.));
            s.tag("Valley jack rafters", (150., 64.));
        }
        "Rabs Parapet Detail O/ Floor Truss" => {
            s.wall_top(0., 5.5, -24., 0., true);
            s.rect(CUT, 0., 0., 60., 3.5);
            s.rect(CUT, 0., 14.5, 60., 18.);
            for i in 0..3 {
                let x = 4. + 18. * i as f64;
                s.member(THIN, (x, 3.5), (x + 9., 14.5), 1.5);
                s.member(THIN, (x + 9., 14.5), (x + 18., 3.5), 1.5);
            }
            s.panel(0., 18., 60., 18.75);
            s.stud_wall(0., 5.5, 18.75, 46., false);
            s.area(THIN, &[(5.5, 18.75), (60., 18.75), (60., 20.), (5.5, 23.)]);
            s.path(
                HEAVY,
                &[(60., 20.4), (8., 23.2), (5.8, 26.), (5.8, 46.2), (0., 46.6)],
            );
            s.area(CUT, &[(-1., 46.6), (6.8, 46.), (6.8, 47.2), (-1., 47.8)]);
            s.tag("Metal coping", (5., 46.8));
            s.tag("Parapet framing and bracing per plan", (3., 34.));
            s.tag("Roof membrane, turn up parapet", (30., 21.8));
            s.tag("Tapered insulation", (22., 20.4));
            s.tag("Floor truss used as roof framing", (50., 16.));
        }
        "Rafter To Plate" => {
            s.wall_top(0., 5.5, -24., 0., false);
            let top = s.rafter(0.5, 7.25, 14., 44.);
            s.path(HEAVY, &[(3.6, 4.), (3.6, -4.)]);
            holes(s, &[(3.6, 3.), (3.6, 1.5), (3.6, -1.), (3.6, -3.)]);
            s.tag("Rafter", (26., 26. * 0.5 + top - 4.));
            s.tag("Seat cut bears on plate", (2., 0.));
            s.tag("Connector per plan", (3.6, -2.));
            s.tag("Double top plate", (5., -1.5));
        }
        "TRUSS ON HANGERS" => {
            s.rect(CUT, 0., 0., 3.5, 22.);
            s.path(HEAVY, &[(3.6, 9.), (3.6, -0.2), (9., -0.2), (9., 2.)]);
            s.rect(CUT, 4., 0., 60., 3.5);
            s.rect(CUT, 4., 18.5, 60., 22.);
            s.rect(CUT, 4., 3.5, 7.5, 18.5);
            s.member(THIN, (8., 17.), (32., 4.5), 3.5);
            s.break_v(60., 0., 22.);
            s.tag("Girder truss or beam", (2., 18.));
            s.tag("Hanger per plan", (8., -0.2));
            s.tag("Supported truss", (46., 20.));
        }
        "TRUSS OVER FLAT ROOF" => {
            s.rect(CUT, -20., -10., 260., -0.75);
            s.panel(-20., -0.75, 260., 0.);
            s.truss(240., 0.25, 6., 0., 12.);
            s.tag("New trusses over existing roof", (180., 20.));
            s.tag("Bearing over supports, verify load path", (238., 1.));
            s.tag("Existing flat roof framing", (214., -6.));
        }
        "TRUSS OVER FLAT ROOF GABLE END" => {
            s.rect(CUT, 0., -10., 72., -0.75);
            s.panel(0., -0.75, 72., 0.);
            s.wood(0., 0., 3.5, 1.5);
            s.rect(CUT, 0., 1.5, 3.5, 38.);
            s.rect(CUT, 24., 0., 25.5, 38.);
            s.rect(CUT, 48., 0., 49.5, 38.);
            s.panel(-10., 38., 72., 38.6);
            s.member(THIN, (3., 34.), (26., 3.), 3.5);
            s.tag("Gable truss anchored to existing framing", (2., 12.));
            s.tag("Diagonal bracing per truss maker", (14., 19.));
            s.tag("Existing flat roof", (60., -5.));
        }
        "TRUSS OVER ROOF" => {
            s.slope(CUT, [0., 144.], 0.25, 0., 8.);
            s.slope(THIN, [0., 144.], 0.25, 8., 0.6);
            s.slope(CUT, [8., 144.], 0.5, 12., 3.9);
            for i in 0..4 {
                let x = 28. + 32. * i as f64;
                s.rect(THIN, x, x * 0.25 + 8.6, x + 3.5, x * 0.5 + 12.);
            }
            s.tag("New truss top chord", (110., 69.));
            s.tag("Web to bearing on existing roof", (94., 45.));
            s.tag("Existing sloped roof", (120., 34.));
        }
        "TRUSS TO RAFTER" | "TRUSS TO RAFTER MTS" => {
            let strap = base.ends_with("MTS");
            s.rect(CUT, 0., 0., 72., 3.5);
            s.slope(CUT, [0., 72.], third, 3.5, 3.8);
            s.slope(CUT, [-30., 24.], third, 7.8, 5.8);
            if strap {
                s.area(METAL, &[(8., 0.4), (9.3, 0.4), (10.8, 16.), (9.5, 16.)]);
                holes(s, &[(8.8, 1.4), (8.9, 2.6), (9.9, 12.5), (10., 14.)]);
                maker(s, "Twist strap", (9.2, 5.));
            } else {
                for x in [4., 10., 16.] {
                    s.screw((x, x * third + 13.8), (x + 1.5, x * third + 5.), 0.6);
                }
                s.tag("Fasteners per plan", (10.6, 14.));
            }
            s.tag("Rafter sistered or bearing on chord", (-20., 4.));
            s.tag("Truss", (50., 21.));
        }
        "BIRDBLOCK 01" => {
            s.eave_wall(5.5);
            let top = s.rafter(third, 7.25, 18., 44.);
            s.roofing(third, top, 18., 44.);
            s.block(0., 0.2, 1.5, 5.6);
            s.circle(MASK, (0.8, 4.), 0.7);
            s.rect(CUT, 60., 0., 104., 7.25);
            s.rect(THIN, 60., 0., 61.5, 7.25);
            s.rect(THIN, 102.5, 0., 104., 7.25);
            for x in [72., 82., 92.] {
                s.circle(THIN, (x, 4.6), 1.);
                s.hatch(&polygon((x, 4.6), 1., 12, 0.), 45., 0.4);
            }
            s.tag("Vent holes with corrosion-resistant screen", (92., 4.6));
            s.tag("Block between rafters", (98., 2.));
            eave_notes(s, third, top, "Rafter");
        }
        "FIRE-RATED EAVE 01" | "FIRE-RATED EAVE 02" => {
            s.eave_wall(5.5);
            let top = s.heel(third, 9., 16., 50.);
            s.roofing(third, top, 16., 50.);
            if base.ends_with('1') {
                s.rect(CUT, -17., -0.8, -0.5, 0.);
                s.tag("Rated soffit layer, continuous to wall", (-10., -0.4));
            } else {
                s.panel(-0.5, 0., 0., 7.);
                s.block(0., 0.1, 1.5, 7.);
                s.slope(CUT, [-16., 0.], third, top - 4.6, 0.7);
                s.tag("Blocking and rated wall carried to deck", (0.8, 4.));
                s.tag("Rated layer below overhang", (-10., top - 7.6));
            }
            s.tag("Use a listed assembly for the required rating", (5.8, -14.));
            eave_notes(s, third, top, "Truss or rafter");
        }
        "GABLE END STANDARD CEILING" | "GABLE END STD CLG" => {
            gable(s, 36.);
            s.rect(THIN, 6., -0.5, 44., 0.);
            s.batt(4., 1.5, 44., 11.);
            for x in [24., 40.] {
                s.wood(x, 0., x + 1.5, 3.5);
            }
            if base.ends_with("CLG") {
                s.block(3.6, 0., 5.5, 3.5);
                s.member(THIN, (3.5, 32.), (40., 4.), 3.5);
                s.tag("Gable brace per plan", (24., 16.));
            }
            s.tag("Ceiling insulation", (34., 7.));
            s.tag("Ceiling board on backing", (30., -0.25));
        }
        "GIRDER 01" => {
            for i in 0..3 {
                let x = 1.5 * i as f64;
                s.wood(x, 0., x + 1.5, 5.5);
                s.wood(x, 26., x + 1.5, 29.5);
                s.rect(THIN, x, 5.5, x + 1.5, 26.);
            }
            for y in [2.7, 27.8] {
                s.screw((-0.4, y), (4.2, y), 0.7);
            }
            s.rect(CUT, 4.8, 0., 40., 3.5);
            s.path(HEAVY, &[(4.6, 9.), (4.6, -0.2), (9., -0.2)]);
            s.break_v(40., 0., 3.5);
            s.tag("Plies joined per truss maker", (4., 27.8));
            s.tag("Hanger per plan", (8., -0.2));
            s.tag("Supported truss", (30., 2.));
        }
        "BRACED RAFTER IRC+" => {
            s.slope(CUT, [0., 144.], 0.5, 6., 8.1);
            s.rect(CUT, 0., 0., 168., 5.5);
            s.wood(144., 74., 145.5, 86.);
            s.member(CUT, (94., 5.5), (78., 45.), 3.5);
            s.slope(CUT, [73., 80.], 0.5, 2.4, 3.6);
            s.wall_top(92., 3.5, -24., 0., false);
            s.wall_top(0., 5.5, -24., 0., false);
            s.tag("Rafter", (112., 66.));
            s.tag("Purlin", (77., 42.6));
            s.tag(
                "Brace to bearing wall, angle and spacing per code",
                (88., 20.),
            );
            s.tag("Ceiling joist", (150., 3.));
        }
        "GABLE END BRACE 01" | "GABLE END BRACE 02" | "GABLE END BRACE 03" => {
            gable(s, 48.);
            for x in [24., 40.] {
                s.wood(x, 0., x + 1.5, 3.5);
                s.wood(x, 44., x + 1.5, 47.5);
            }
            if base.ends_with('1') {
                s.member(CUT, (3.5, 44.), (40., 5.), 3.5);
                s.tag("Diagonal brace to ceiling framing", (24., 22.));
            } else if base.ends_with('2') {
                s.member(CUT, (3.5, 4.), (40., 43.), 3.5);
                s.tag("Diagonal brace to roof framing", (28., 30.));
            } else {
                s.rect(CUT, 3.5, 3.5, 44., 5.);
                s.rect(CUT, 3.5, 24., 44., 25.5);
                s.member(CUT, (40., 6.), (12., 24.), 3.5);
                s.tag("Horizontal braces and diagonal", (36., 24.8));
            }
            s.tag("Blocking at brace ends, spacing per plan", (32., 1.8));
        }
        "PITCHES" => {
            for rise in 1..=12 {
                let y = 72. * rise as f64 / 12.;
                s.line(THIN, (0., 0.), (72., y));
                s.note(&format!("{rise}:12"), (75., y + 1.6), 2.8, c"");
            }
            s.line(CUT, (0., 0.), (72., 0.));
            s.line(CUT, (72., 0.), (72., 72.));
            s.mid("RUN 12", (36., -5.), 4.);
        }
        "RAFTER AT WALL EDGE (PARALLEL)" => {
            s.eave_wall(5.5);
            for i in 0..4 {
                let x = 0. + 14. * i as f64;
                s.wood(x, 0., x + 1.5, 9.25);
            }
            s.panel(-12., 9.25, 48., 9.75);
            s.block(1.5, 5.75, 14., 9.25);
            s.batt(1.5, 0., 14., 5.5);
            s.tag("Roof sheathing", (34., 9.5));
            s.tag("Rafter over wall", (0.8, 4.));
            s.tag("Lookout blocking", (9., 7.5));
            s.tag("Double top plate", (4., -1.5));
        }
        "RAFTER AT WALL EDGE (PERPENDICULAR)" => {
            s.eave_wall(5.5);
            let top = s.rafter(third, 9.25, 16., 48.);
            s.roofing(third, top, 16., 48.);
            s.block(0., 0.1, 1.5, 6.);
            eave_notes(s, third, top, "Rafter per plan");
            s.tag("Blocking, leave required vent path", (0.8, 3.));
        }
        "TRUSS AT WALL EDGE (PERPENDICULAR)" | "TRUSS AT WALL TYP" | "TRUSS TYP AT WALL" => {
            let (heel, tail, wall) = match base {
                "TRUSS AT WALL TYP" => (7., 24., 5.5),
                "TRUSS TYP AT WALL" => (5., 18., 3.5),
                _ => (9.5, 6., 5.5),
            };
            s.eave_wall(wall);
            let top = s.heel(third, heel, tail, 52.);
            s.roofing(third, top, tail, 52.);
            attic(s, 14., 50., 6.);
            s.path(HEAVY, &[(3.2, 3.), (3.2, -4.)]);
            eave_notes(s, third, top, "Truss per plan");
            s.tag("Uplift connector per plan", (3.2, -3.4));
        }
        "SLOPED SIDING FLASHING 1 OF 2" => {
            s.slope(CUT, [0., 72.], 0.5, 0., 0.6);
            for i in 0..5 {
                let y = 12. + 7. * i as f64;
                s.area(
                    THIN,
                    &[
                        (2. * y - 20., y),
                        (72., y),
                        (72., y + 7.),
                        (2. * y - 6., y + 7.),
                    ],
                );
            }
            for i in 0..5 {
                let x = 6. + 12. * i as f64;
                s.area(
                    THIN,
                    &[
                        (x, 0.5 * x + 0.6),
                        (x + 9., 0.5 * x + 5.1),
                        (x + 9., 0.5 * x + 9.1),
                        (x, 0.5 * x + 4.6),
                    ],
                );
            }
            s.tag("Siding held above roof", (68., 44.));
            s.tag("Step flashing, one per course", (58., 32.));
            s.tag("Roof surface", (66., 33.4));
        }
        "SLOPED SIDING FLASHING 2 OF 2" => {
            s.wall_base(0., 5.5, 0., 34., false);
            s.panel(-0.5, 0., 0., 34.);
            s.rect(CUT, -1.25, 3., -0.6, 34.);
            s.panel(-36., -0.6, 0., 0.);
            s.path(HEAVY, &[(-0.55, 8.), (-0.55, 0.3), (-5., 0.3)]);
            s.path(DASHED, &[(-0.7, 28.), (-0.7, 5.)]);
            s.tag("Weather barrier laps flashing", (-0.7, 16.));
            s.tag("Step flashing", (-3., 0.3));
            s.tag("Siding clearance per maker", (-1., 3.2));
            s.tag("Roof sheathing", (-20., -0.3));
        }
        "TRUSS COMPONENTS TYP" => {
            s.truss(288., third, 6., 0., 18.);
            s.tag("Top chord", (220., 28.));
            s.tag("Bottom chord", (240., 0.));
            s.tag("Web", (168., 24.));
            s.tag("Ridge plate", (146., 54.));
            s.tag("Heel and bearing", (288., 3.));
            s.dim((0., -10.), (288., -10.), "SPAN ____");
        }
        _ => return false,
    }
    true
}

fn walls(s: &mut Sketch, name: &str) -> bool {
    use M::*;
    let base = name
        .trim_start_matches("MM DETAIL ")
        .trim_start_matches("WALL ");
    match base {
        "Outlet Rough in at Bar Top" => {
            s.wall_top(0., 3.5, 0., 42., false);
            s.rect(CUT, -6., 42., 9.5, 43.5);
            s.rect(CUT, 3.5, 34.5, 28., 36.);
            s.rect(CUT, 3.5, 4., 27., 34.5);
            s.rect(THIN, 1., 37., 3.5, 41.);
            s.dim((34., 0.), (34., 39.), "____");
            s.tag("Raised bar top", (8., 42.8));
            s.tag("Outlet box, confirm size and clearance", (3., 39.));
            s.tag("Counter", (24., 35.2));
        }
        "BWB, WSW Portal Frame"
        | "WSW/PORTAL FRAME"
        | "PORTAL FRAME"
        | "PORTAL FRAMED AT GARAGE" => {
            let (leg, open) = match base {
                "PORTAL FRAME" => (24., 96.),
                "PORTAL FRAMED AT GARAGE" => (22., 192.),
                "WSW/PORTAL FRAME" => (18., 192.),
                _ => (20., 120.),
            };
            let w = leg * 2. + open;
            s.frame(w, 97., Some([leg, open, 0., 84.]), 9.25);
            if base.contains("WSW") {
                for x in [0., w - leg] {
                    s.rect(METAL, x, 0., x + leg, 84.);
                    s.rect(THIN, x + 3., 6., x + leg - 3., 78.);
                }
                maker(s, "Prefabricated shear panel", (w - 4., 50.));
            } else {
                s.sheathed(0., 0., leg, 97.);
                s.sheathed(w - leg, 0., w, 97.);
                s.tag("Sheathed leg, width per code", (w - 6., 40.));
                for x in [leg - 2., w - leg + 2.] {
                    s.rect(METAL, x - 0.6, 72., x + 0.6, 95.);
                }
                s.tag("Header strap per plan", (w - leg + 2., 76.));
            }
            s.slab(-6., -16., w + 6., 0.);
            for x in [3., leg - 3., w - leg + 3., w - 3.] {
                s.line(HEAVY, (x, -10.), (x, 4.));
            }
            s.tag("Header extends over both legs", (w * 0.6, 88.));
            s.tag("Hold-downs and anchors per plan", (w - 3., -6.));
        }
        "BWP Between Floors" => {
            rim_joint(s, false, 9.25);
            s.rect(METAL, 0., -16., 0.15, 26.);
            s.nails(-0.8, -4., -0.8, 13., 8);
            s.tag("Strap or tie across floor per plan", (0.1, 20.));
            s.tag("Panel edge fastening at both plates", (-0.8, 11.));
        }
        "BWP, WSW to Foundation" => {
            s.stem(0., 8., 30., (16., 8.));
            s.sill(0., 5.5);
            s.wall_base(0., 5.5, 1.5, 40., false);
            s.panel(-0.5, 0., 0., 40.);
            s.rect(METAL, 5.5, 3., 7., 18.);
            s.line(HEAVY, (6.4, -20.), (6.4, 6.));
            s.tag("Hold-down per plan", (6.5, 14.));
            s.tag("Panel fastened to sill", (-0.25, 6.));
            s.tag("Anchor embedment per plan", (6.4, -16.));
        }
        "BWP-Nailing" => {
            s.frame(48., 97., None, 0.);
            s.sheathed(0., 0., 48., 97.);
            s.nails(16., 8., 16., 90., 7);
            s.nails(32., 8., 32., 90., 7);
            s.tag("Edge nailing ____ o.c.", (47., 60.));
            s.tag("Field nailing ____ o.c.", (32., 36.));
            s.tag("Block all panel edges where required", (24., 96.));
        }
        "INTERIOR WALL BRACING" => {
            s.frame(96., 97., None, 0.);
            s.sheathed(24., 1.5, 72., 95.5);
            s.rect(DASHED, 0., 97., 96., 106.25);
            s.dim((24., -8.), (72., -8.), "Braced length ____");
            s.tag("Blocking or framing above braced wall", (84., 102.));
            s.tag("Braced panel, method per code", (68., 50.));
            s.tag("Support below per plan", (90., 0.8));
        }
        "FIREWALL ASSY" => {
            assembly(
                s,
                &[
                    (Board, 0.625, "Rated board, layers per listing"),
                    B4,
                    (Board, 0.625, "Rated board, layers per listing"),
                    (Gap, 1., "Air space"),
                    (Board, 0.625, "Rated board, layers per listing"),
                    S4,
                    (Board, 0.625, "Use a listed assembly, no. ____"),
                ],
            );
        }
        "SHEAR TRANSFER AT RIM"
        | "SHEAR TRANSFER (JOISTS PARALLEL)"
        | "SHEAR TRANSFER (JOISTS PERPENDICULAR)"
        | "SHEAR TRANSFER BY FLOORS" => {
            let parallel = base.contains("PARALLEL");
            let deep = if base.ends_with("RIM") { 11.25 } else { 9.25 };
            rim_joint(s, parallel, deep);
            s.path(HEAVY, &[(5.6, -0.1), (1.6, -0.1), (1.6, 3.6)]);
            s.tag("Framing angle, spacing per plan", (1.6, 3.));
            match base {
                "SHEAR TRANSFER BY FLOORS" => {
                    s.arrow(HEAVY, (-9., 34.), (-9., 14.), 3.);
                    s.arrow(HEAVY, (-9., 7.), (-9., -18.), 3.);
                    s.tag("Load path, floor to floor", (-9., 0.));
                }
                "SHEAR TRANSFER AT RIM" => {
                    s.screw((3., 13.6), (0.8, 6.), 0.6);
                    s.tag("Plate fasteners into rim", (3., 13.4));
                }
                _ if parallel => {
                    s.block(1.5, 0., 12., deep);
                    s.tag("Blocking to first joist", (8., 5.));
                }
                _ => {
                    s.block(1.5, 0., 5.5, deep);
                    s.tag("Blocking between joists", (4., 5.));
                }
            }
        }
        "EXT. TYP." => assembly(s, &[LAP, SHEATH, S6, GYP]),
        "INT. TYP." => assembly(s, &[GYP, S4, GYP]),
        "BEARING FRAME WALL TO BLOCK WALL ATTACHMENT" => {
            for i in 0..3 {
                let y = 16. * i as f64;
                s.rect(CUT, 0., y, 7.625, y + 15.625);
                s.rect(THIN, 1.25, y + 1.25, 6.375, y + 7.2);
                s.rect(THIN, 1.25, y + 8.4, 6.375, y + 14.4);
            }
            s.wood(7.7, 20., 9.2, 23.5);
            s.rect(CUT, 9.2, 20., 48., 23.5);
            s.wood(24., 20., 25.5, 23.5);
            s.screw((9.6, 21.8), (4.4, 21.8), 0.8);
            s.rect(THIN, 9.2, 19.5, 48., 20.);
            s.rect(THIN, 9.2, 23.5, 48., 24.);
            s.tag("End stud, separate from block as required", (8.4, 23.));
            s.tag("Anchor per plan into solid grout", (6., 21.8));
            s.tag("Frame wall", (40., 22.));
            s.tag("Block wall", (6., 40.));
        }
        "BEARING WALL - DOOR OPENING DETAIL" => {
            s.frame(84., 97., Some([22., 38., 0., 82.5]), 9.25);
            s.dim((22., -8.), (60., -8.), "Rough opening ____");
            s.tag("Header per plan", (50., 87.));
            s.tag("King and trimmer studs per plan", (62., 50.));
            s.tag("Bearing wall top plates", (76., 95.));
        }
        "GARAGE DOOR JAM DETAIL" => {
            s.cmu(0., 0., 7.625);
            s.wood(7.7, 0.5, 9.2, 7.25);
            s.screw((9.4, 4.), (3., 4.), 0.7);
            s.rect(THIN, 9.2, 5.8, 12., 6.6);
            s.rect(CUT, 10.4, 7.8, 40., 9.8);
            s.rect(METAL, 9.4, 10.2, 11.4, 11.6);
            s.tag("Treated jamb, anchor per plan", (8.5, 2.));
            s.tag("Door stop and weather seal", (11., 6.2));
            s.tag("Garage door", (32., 8.8));
            s.tag("Track per door maker", (11., 10.8));
        }
        "TYP CMU BLOCK WALL" => {
            cmu_wall(s, 9);
            s.slab(-6., -12., 14., 0.);
            s.bars(-2., 10., -8., 2);
            s.rect(CUT, 0., 72., 7.625, 80.);
            s.bars(2., 5.6, 75., 2);
            s.wood(1., 80., 6.5, 81.5);
            s.tag("Tie beam per plan", (6., 77.));
            s.tag("Grouted cell and vertical bar per plan", (3.8, 44.));
            s.tag("Treated top plate and anchor", (5., 80.8));
            s.tag("Footing per plan", (12., -5.));
        }
        "TYPICAL DOOR AND WINDOW OPENING IN CMU" => {
            for j in 0..13 {
                let y = 8. * j as f64;
                for (x0, x1, on) in [
                    (0., 32., true),
                    (68., 100., true),
                    (140., 172., true),
                    (32., 68., j >= 10),
                    (100., 140., !(4..10).contains(&j)),
                ] {
                    if on {
                        s.rect(THIN, x0, y, x1, y + 8.);
                    }
                }
            }
            s.rect(HEAVY, 32., 0., 68., 80.);
            s.rect(HEAVY, 100., 32., 140., 80.);
            for x in [28., 72., 96., 144.] {
                s.line(DASHED, (x, 0.), (x, 104.));
            }
            s.rect(CUT, 24., 80., 148., 88.);
            s.tag("Lintel, bearing per plan", (146., 84.));
            s.tag("Grouted jamb cells per plan", (144., 50.));
            s.tag("Precast or formed sill", (120., 30.));
        }
        "CS-WSP INSIDE-OUTSIDE CORNERS" => {
            for (x, inside) in [(0., false), (72., true)] {
                s.rect(CUT, x, 0., x + 40., 5.5);
                s.rect(CUT, x, 5.5, x + 5.5, 40.);
                s.wood(x, 0., x + 1.5, 5.5);
                s.wood(x + 5.5, 0., x + 7., 5.5);
                s.wood(x, 5.5, x + 5.5, 7.);
                if inside {
                    s.panel(x + 5.5, 5.5, x + 40., 6.);
                    s.panel(x + 5.5, 6., x + 6., 40.);
                } else {
                    s.panel(x - 0.5, -0.5, x + 40., 0.);
                    s.panel(x - 0.5, 0., x, 40.);
                }
                s.mid(
                    if inside { "INSIDE" } else { "OUTSIDE" },
                    (x + 20., -6.),
                    3.,
                );
            }
            s.tag("Continuous structural panel", (104., 5.8));
            s.tag("Corner studs, fasten per schedule", (78.2, 2.));
        }
        "FRAMING FOR FUTURE ACCESS" => {
            s.frame(96., 97., None, 0.);
            s.rect(DASHED, 32.75, 1.5, 63.25, 82.5);
            s.block(16., 82.5, 80., 91.75);
            s.tag("Header installed for future opening", (74., 87.));
            s.tag("Removable infill studs", (56., 40.));
            s.tag("Keep wiring and pipes out of this bay", (62., 66.));
        }
        "GABLE WALL NO LOAD HEADER" => {
            s.frame(96., 97., Some([30., 36., 36., 82.]), 1.5);
            s.path(CUT, &[(-10., 97.), (48., 126.), (106., 97.)]);
            s.tag("Flat header at nonbearing gable", (60., 82.8));
            s.tag("Cripple studs", (56., 88.));
            s.tag("Verify that no roof load is carried", (74., 112.));
        }
        "GARAGE HEADER (PLAN)" => {
            s.rect(CUT, 0., 0., 28., 5.5);
            s.rect(CUT, 220., 0., 248., 5.5);
            for x in [0., 23.5, 25., 26.5, 220., 221.5, 223., 246.5] {
                s.wood(x, 0., x + 1.5, 5.5);
            }
            s.rect(DASHED, 24., 1., 224., 4.5);
            s.line(CENTER, (16., 2.75), (232., 2.75));
            s.dim((28., -12.), (220., -12.), "Opening ____");
            s.tag("Header above, size per plan", (150., 2.75));
            s.tag("Trimmer studs per plan", (222., 4.));
        }
        "SHEAR WALL AT WINDOW" => {
            s.frame(144., 97., Some([48., 48., 36., 82.]), 9.25);
            s.sheathed(0., 0., 45., 97.);
            s.sheathed(99., 0., 144., 97.);
            for y in [34.5, 83.] {
                s.rect(METAL, 24., y, 120., y + 1.4);
            }
            s.tag("Strap and blocking around opening per plan", (112., 83.7));
            s.tag("Sheathed shear segment", (136., 40.));
            s.tag("Hold-down at wall end", (142., 4.));
        }
        "SHEARWALL OFFSET" => {
            s.wall_top(0., 5.5, -28., 0., false);
            s.floor(-26., 40., 0., 9.25, false);
            s.wall_base(-26., 5.5, 10., 40., false);
            s.wood(4., 0., 5.5, 9.25);
            s.arrow(HEAVY, (-31., 36.), (-31., 14.), 3.);
            s.arrow(HEAVY, (8., 13.), (2., 1.), 3.);
            s.dim((-26., -8.), (0., -8.), "Offset ____");
            s.tag("Upper shear wall", (-24., 26.));
            s.tag("Blocking at lower shear wall", (4.8, 5.));
            s.tag("Offset needs an engineered load path", (20., 9.6));
        }
        "TYP DOOR FRAMING" => {
            s.frame(80., 97., Some([20., 38., 0., 82.5]), 5.5);
            s.dim((20., -8.), (58., -8.), "R.O. width ____");
            s.dim((-8., 0.), (-8., 82.5), "R.O. height ____");
            s.tag("Header per schedule", (50., 85.));
            s.tag("Trimmer stud", (58.7, 40.));
            s.tag("King stud", (60.2, 60.));
            s.tag("Plate removed at opening", (40., 0.8));
        }
        "TYP WINDOW FRAMING" => {
            s.frame(96., 97., Some([24., 48., 36., 82.5]), 7.25);
            s.dim((24., 30.), (72., 30.), "R.O. width ____");
            s.tag("Header per schedule", (64., 86.));
            s.tag("King and trimmer studs", (74., 60.));
            s.tag("Rough sill", (66., 35.2));
            s.tag("Cripple studs", (64.8, 12.));
        }
        "BASEMENT HEATED (NEW)" => {
            assembly(
                s,
                &[
                    (Foam, 2., "Continuous exterior insulation"),
                    (Concrete, 8., "Waterproofed basement wall per plan"),
                    (Gap, 0.5, "Air space"),
                    S4,
                    GYP,
                ],
            );
        }
        "BASEMENT HEATED (REMODEL)" => {
            assembly(
                s,
                &[
                    (Concrete, 8., "Existing wall, correct leaks first"),
                    (Foam, 2., "Foam board sealed to wall"),
                    S4,
                    GYP,
                ],
            );
        }
        "PARTY SEPARATION" => {
            assembly(
                s,
                &[
                    (Board, 0.625, "Rated board per listing"),
                    S4,
                    (Gap, 1., "Continuous gap between units"),
                    S4,
                    (Board, 0.625, "Verify fire and sound ratings"),
                ],
            );
        }
        "RAINSCREEN" => assembly(s, &[LAP, STRIP, SHEATH, S4, GYP]),
        "TYP (RAINSCREEN)" => assembly(s, &[LAP, STRIP, SHEATH, S6, GYP]),
        "RIPPED 2X4 UNDER I-JOIST AT WALL" => {
            s.wall_top(0., 5.5, -26., 0., true);
            s.wood(0., 0., 1.5, 11.875);
            s.ijoist(12., 0., 11.875, 2.3);
            s.ijoist(28., 0., 11.875, 2.3);
            s.wood(1.5, 0., 3., 2.5);
            s.rect(THIN, 5.5, -0.5, 40., 0.);
            s.panel(0., 11.875, 40., 12.625);
            s.tag("Ripped 2x4 backing for ceiling edge", (2.2, 1.2));
            s.tag("Rim board", (0.8, 8.));
            s.tag("I-joists parallel to wall", (12.1, 7.));
            s.tag("Ceiling board", (34., -0.2));
        }
        "TYP. FRAMING" => {
            s.frame(144., 97., None, 0.);
            s.dim((16., -8.), (32., -8.), "16\" o.c.");
            s.tag("Double top plate, lap splices", (130., 95.));
            s.tag("Studs, size and spacing per plan", (128.8, 50.));
            s.tag("Bottom plate", (136., 0.8));
        }
        // Letters are assigned here. The public index only gives the names.
        "TYPE A" => assembly(s, &[GYP, B4, GYP]),
        "TYPE B" => assembly(s, &[GYP, B6, GYP]),
        "TYPE C" => assembly(s, &[LAP, SHEATH, S4, GYP]),
        "TYPE D" => assembly(
            s,
            &[LAP, SHEATH, S6, (Board, 0.625, "Wall board, type per plan")],
        ),
        "TYPE E" => assembly(
            s,
            &[LAP, STRIP, (Foam, 1., "Exterior foam"), SHEATH, S6, GYP],
        ),
        "TYPE F" => assembly(s, &[GYP, S4, (Gap, 1., "Gap"), B4, GYP]),
        "TYPE G" => assembly(
            s,
            &[
                (Concrete, 8., "Concrete wall"),
                (Foam, 1., "Foam"),
                STRIP,
                GYP,
            ],
        ),
        "TYPES, ALL 01" => {
            s.table(
                "WALL TYPES",
                "TYPE|FRAMING|FACES|USE",
                &[
                    "A|2x4, open cavity|Board both sides|Interior",
                    "B|2x6, open cavity|Board both sides|Plumbing",
                    "C|2x4, insulated|Siding / board|Exterior",
                    "D|2x6, insulated|Siding / board|Exterior",
                    "E|2x6, foam outside|Rainscreen / board|Exterior",
                    "F|Double 2x4|Board both sides|Sound",
                    "G|Furring on concrete|Board one side|Basement",
                ],
            );
        }
        "ZIP-R R6 3/4\" SCALE" => {
            assembly(
                s,
                &[
                    LAP,
                    (Panel, 0.4375, "Taped panel face"),
                    (Foam, 1., "Bonded foam, labeled R-6. Confirm with maker"),
                    S6,
                    GYP,
                ],
            );
        }
        "WINDOWS MEET EGRESS" | "WINDOWS MEETING EGRESS" | "WINDOWS THAT MEET EGRESS" => {
            s.rect(CUT, 0., 0., 36., 60.);
            match base {
                "WINDOWS MEET EGRESS" => {
                    s.rect(THIN, 2., 2., 34., 58.);
                    s.path(DASHED, &[(2., 58.), (34., 30.), (2., 2.)]);
                    s.hatch(&corners(4., 4., 32., 56.), 45., 5.);
                    s.tag("Casement, clear opening past open sash", (30., 44.));
                }
                "WINDOWS MEETING EGRESS" => {
                    s.rect(THIN, 2., 2., 34., 31.);
                    s.rect(THIN, 2., 29., 34., 58.);
                    s.hatch(&corners(3., 3., 33., 28.), 45., 5.);
                    s.arrow(CUT, (18., 8.), (18., 24.), 4.);
                    s.tag("Hung sash, clear opening below raised sash", (30., 20.));
                }
                _ => {
                    s.rect(THIN, 2., 2., 19., 58.);
                    s.rect(THIN, 17., 2., 34., 58.);
                    s.hatch(&corners(3., 3., 16., 57.), 45., 5.);
                    s.arrow(CUT, (5., 30.), (14., 30.), 4.);
                    s.tag("Sliding sash, clear opening at one side", (14., 46.));
                }
            }
            s.line(HEAVY, (-14., -30.), (50., -30.));
            s.dim((-8., 0.), (-8., 60.), "Clear H ____");
            s.dim((0., 66.), (36., 66.), "Clear W ____");
            s.dim((-8., -30.), (-8., 0.), "Sill ____");
            s.tag("Net area, sq ft = W x H / 144 (inches)", (33., 10.));
            s.tag("Check minimums in the adopted code", (36., 0.));
        }
        _ => return false,
    }
    true
}

fn lumber(s: &mut Sketch, name: &str) -> bool {
    let base = name.trim_start_matches("MM DETAIL ");
    if let Some(series) = base.strip_prefix("I-JOIST TJI ") {
        // The web and depth stay the same, so the flanges can be compared.
        let flange = match series {
            "110" => 1.75,
            "210" => 2.0625,
            "230" => 2.3125,
            "360" => 2.3125,
            _ => 3.5,
        };
        let web = if series == "560" { 0.4375 } else { 0.375 };
        let h = if series == "360" { 14. } else { 11.875 };
        let f = flange * 0.5;
        s.wood(-f, 0., f, 1.375);
        s.wood(-f, h - 1.375, f, h);
        s.panel(-web * 0.5, 1.375, web * 0.5, h - 1.375);
        s.dim((-f, -1.2), (f, -1.2), &format!("{flange}\""));
        s.dim((-f - 1., 0.), (-f - 1., h), &format!("{h}\""));
        s.tag(&format!("TJI {series} style I-joist"), (0., h * 0.5));
        s.tag("Approximate size, confirm with maker", (f * 0.8, 0.6));
        return true;
    }
    if let Some(size) = base
        .strip_prefix("PT 2X")
        .and_then(|v| v.strip_suffix(" PLATE"))
    {
        let w = match size {
            "4" => 3.5,
            "6" => 5.5,
            "8" => 7.25,
            "10" => 9.25,
            _ => 11.25,
        };
        s.wood(0., 0., w, 1.5);
        s.hatch(&corners(0., 0., w, 1.5), 45., 0.5);
        s.dim((0., -1.), (w, -1.), &format!("{w}\""));
        s.tag(&format!("Treated 2x{size} plate"), (w - 0.4, 0.8));
        return true;
    }
    match base {
        "FLOOR JOISTS 3 INCH OFFSET" => {
            s.rect(CUT, 0., 40., 96., 43.5);
            for i in 0..5 {
                let x = 8. + 18. * i as f64;
                s.rect(THIN, x, 0., x + 1.5, 45.);
                s.rect(THIN, x + 3., 38., x + 4.5, 84.);
            }
            s.dim((8., -6.), (11., -6.), "3\"");
            s.tag("Bearing wall or beam", (92., 42.));
            s.tag("Offset joists, lap per plan", (83.7, 70.));
        }
        "I-JOIST BY SIZE" => {
            for (i, h) in [9.5, 11.875, 14., 16.].into_iter().enumerate() {
                let x = 9. * i as f64;
                s.ijoist(x, 0., h, 2.3);
                s.mid(&format!("{h}\""), (x, -2.), 1.2);
            }
            s.tag("Common depths, confirm with maker", (27.1, 8.));
        }
        "I-JOIST CANTILEVER" => {
            s.wall_top(0., 5.5, -24., 0., false);
            s.ijoist_side(-24., 60., 0., 11.875);
            s.wood(-25.25, 0., -24., 11.875);
            s.panel(-26., 11.875, 60., 12.625);
            s.rect(DASHED, -24., 1.4, 24., 10.5);
            s.block(0., 0., 1.5, 11.875);
            s.break_v(60., 0., 11.875);
            s.dim((-24., -6.), (0., -6.), "____");
            s.tag("I-joist, cantilever per maker", (46., 6.));
            s.tag("Web reinforcement if required", (18., 5.));
            s.tag("Blocking over support", (0.8, 8.));
        }
        "I-JOIST RAFTER 02" | "I-JOIST RAFTER AT WALL" => {
            let hung = base.ends_with("02");
            let k = 0.25;
            s.wall_top(0., 5.5, -26., 0., true);
            if hung {
                s.wood(0., 0., 3.5, 11.875);
                s.slope(CUT, [3.8, 56.], k, 0., 12.2);
                s.slope(THIN, [3.8, 56.], k, 1.4, 9.4);
                s.path(HEAVY, &[(3.7, 11.), (3.7, 0.8), (8., 1.9)]);
                s.tag("Sloped hanger per maker", (6., 1.4));
                s.tag("Beam or header", (1.6, 7.));
            } else {
                s.area(CUT, &[(0., 0.), (5.5, 0.), (5.5, 1.4)]);
                s.slope(CUT, [-16., 56.], k, 0., 12.2);
                s.slope(THIN, [-16., 56.], k, 1.4, 9.4);
                s.rect(DASHED, 0., 2.6, 5.5, 11.);
                s.tag("Beveled plate or variable seat", (4.4, 0.5));
                s.tag("Bearing stiffeners per maker", (4., 8.));
            }
            s.panel(-0.5, -26., 0., 0.);
            s.tag("I-joist rafter", (40., 17.));
        }
        "JOIST HOLES AND NOTCHING" => {
            s.rect(CUT, 0., 0., 144., 9.25);
            s.line(DASHED, (48., -4.), (48., 13.));
            s.line(DASHED, (96., -4.), (96., 13.));
            s.circle(MASK, (66., 4.6), 1.5);
            s.rect(MASK, 20., 7.8, 24., 9.25);
            s.rect(CUT, -3., -5., 3.5, 0.);
            s.rect(CUT, 140.5, -5., 147., 0.);
            for (x, t) in [
                (24., "END THIRD"),
                (72., "MIDDLE THIRD"),
                (120., "END THIRD"),
            ] {
                s.mid(t, (x, 16.), 3.);
            }
            s.tag("Hole diameter and edge distance per code", (67., 4.6));
            s.tag("Notch depth and length per code", (24., 8.4));
            s.tag("Engineered joists follow maker chart", (130., 4.));
        }
        "JOIST LAYOUT AT TOILET" => {
            for x in [0., 16., 40., 56.] {
                s.rect(CUT, x, 0., x + 1.5, 72.);
            }
            for y in [24., 48.] {
                s.rect(CUT, 17.5, y, 40., y + 1.5);
            }
            s.circle(CUT, (28.75, 36.), 2.);
            s.circle(DASHED, (28.75, 36.), 3.5);
            s.curve(
                LIGHT,
                &[
                    (21., 34.),
                    (22., 50.),
                    (28.75, 57.),
                    (35.5, 50.),
                    (36.5, 34.),
                ],
            );
            s.rect(LIGHT, 19., 26., 38.5, 34.);
            s.tag("Joist moved clear of drain", (41., 60.));
            s.tag("Blocking around flange", (36., 48.8));
            s.tag("Toilet drain, confirm rough-in", (30.6, 36.));
        }
        _ => return false,
    }
    true
}

fn stairs(s: &mut Sketch, name: &str) -> bool {
    match name.trim_start_matches("MM DETAIL ") {
        "Handrail" => {
            s.arc(CUT, (0., 0.), 1., 0., 180.);
            s.path(
                CUT,
                &[
                    (-1., 0.),
                    (-0.75, -0.5),
                    (-0.75, -1.1),
                    (0.75, -1.1),
                    (0.75, -0.5),
                    (1., 0.),
                ],
            );
            s.tag("Graspable profile, verify with code", (0.6, 0.4));
        }
        "STAIRCASE TYP." => {
            s.stairs(8, 7.5, 10.);
            guard(s, 70., 60.);
            s.path(CUT, &[(0., 41.), (71., 94.)]);
            s.slab(-12., -4., 30., 0.);
            s.wood(80., 50., 81.5, 59.25);
            s.rect(CUT, 81.5, 50., 110., 59.25);
            s.tag("Handrail height per code", (50., 78.));
            s.tag("Stringer per plan", (50., 34.));
            s.tag("Header and hanger", (80.8, 54.));
        }
        "Framing Square" => {
            s.area(
                CUT,
                &[
                    (0., 0.),
                    (24., 0.),
                    (24., 2.),
                    (1.5, 2.),
                    (1.5, 16.),
                    (0., 16.),
                ],
            );
            for i in 1..24 {
                s.line(
                    THIN,
                    (i as f64, 0.),
                    (i as f64, if i % 6 == 0 { 1. } else { 0.5 }),
                );
            }
            for i in 1..16 {
                s.line(
                    THIN,
                    (0., i as f64),
                    (if i % 6 == 0 { 0.9 } else { 0.4 }, i as f64),
                );
            }
            for i in [6, 12, 18] {
                s.mid(&format!("{i}"), (i as f64, 1.4), 0.7);
            }
            s.mid("BODY 24\" x 2\"", (12., -1.5), 1.);
            s.mid("TONGUE 16\" x 1 1/2\"", (8., 10.), 1.);
        }
        "STAIR CODE" => {
            s.stairs(4, 7.5, 10.);
            s.dim((-5., 7.5), (-5., 15.), "Riser ____");
            s.dim((20., 36.), (30., 36.), "Tread ____");
            s.line(DASHED, (0., 88.), (40., 118.));
            s.dim((-16., 7.5), (-16., 80.), "Headroom ____");
            s.path(CUT, &[(0., 42.), (40., 72.)]);
            s.tag("Handrail height ____", (34., 67.));
            s.tag("Nosing ____", (29., 30.));
            s.tag("Enter limits from the adopted code", (36., 26.));
        }
        "STAIR ORTHO" => {
            // Oblique view of a straight run, with depth up to the right.
            let (dx, dy) = (22., 13.);
            for i in 0..6 {
                let (x, y) = (10. * i as f64, 7.5 * i as f64);
                s.area(
                    THIN,
                    &[
                        (x, y),
                        (x, y + 7.5),
                        (x + dx, y + 7.5 + dy),
                        (x + dx, y + dy),
                    ],
                );
                s.area(
                    THIN,
                    &[
                        (x, y + 7.5),
                        (x + 10., y + 7.5),
                        (x + 10. + dx, y + 7.5 + dy),
                        (x + dx, y + 7.5 + dy),
                    ],
                );
            }
            let mut side = vec![(0., 0.)];
            for i in 0..6 {
                side.push((10. * i as f64, 7.5 * (i + 1) as f64));
                side.push((10. * (i + 1) as f64, 7.5 * (i + 1) as f64));
            }
            side.push((60., 34.));
            side.push((14., 0.));
            s.area(CUT, &side);
            s.tag("Tread", (52., 50.));
            s.tag("Riser", (62., 52.));
            s.tag("Stringer", (50., 34.));
        }
        "STAIRS WINDER" => {
            for i in 0..4 {
                let y = -10. * i as f64;
                s.rect(THIN, 0., y - 10., 36., y);
                let x = 36. + 10. * i as f64;
                s.rect(THIN, x, 0., x + 10., 36.);
            }
            s.rect(CUT, 0., 0., 36., 36.);
            let post = (36., 0.);
            for end in [(0., 20.8), (15.2, 36.)] {
                s.line(THIN, post, end);
            }
            s.path(
                CENTER,
                &[(18., -38.), (18., 0.), (23., 13.), (36., 18.), (70., 18.)],
            );
            s.arrow(THIN, (66., 18.), (74., 18.), 4.);
            s.tag("Tread at walk line per code", (24., 14.));
            s.tag("Narrow end per code", (35., 1.));
            s.tag("UP", (72., 18.));
        }
        "1900 LINTEL EXT CROWN" => {
            s.rect(CUT, 0., 0., 1., 9.);
            s.area(
                CUT,
                &[
                    (1., 5.),
                    (1.6, 5.),
                    (1.8, 5.6),
                    (2.6, 6.4),
                    (3.6, 7.),
                    (4.2, 8.2),
                    (4.2, 9.),
                    (1., 9.),
                ],
            );
            s.area(
                CUT,
                &[(1., 0.), (1.8, 0.), (1.8, 0.8), (1.4, 1.4), (1., 1.4)],
            );
            s.path(HEAVY, &[(-0.2, 11.), (-0.2, 9.1), (4.4, 9.), (4.4, 8.6)]);
            s.tag("Crown", (3.6, 8.));
            s.tag("Flat lintel board", (0.8, 3.5));
            s.tag("Bed mold", (1.6, 0.4));
            s.tag("Cap flashing", (2.6, 9.05));
        }
        "PLAN W/H STRAPPING 1 INCH" => {
            s.circle(CUT, (0., 0.), 11.);
            s.line(CUT, (-34., 14.), (34., 14.));
            s.rect(THIN, -34., 14., 34., 19.5);
            for x in [-24., 24.] {
                s.wood(x - 0.75, 14., x + 0.75, 19.5);
            }
            s.arc(HEAVY, (0., 0.), 11.5, 180., 360.);
            for k in [-1., 1.] {
                s.line(HEAVY, (11.5 * k, 0.), (24. * k, 14.));
            }
            s.mid("WH", (0., 0.), 5.);
            s.tag("Strap at levels required by code", (11., -3.));
            s.tag("Anchor into stud", (24., 14.));
        }
        "PLUMBING LINE DIAGRAM" => {
            s.line(HEAVY, (0., 0.), (150., 0.));
            for (x, t) in [(24., "WC"), (60., "LAV"), (96., "TUB"), (132., "SHR")] {
                s.line(CUT, (x, 0.), (x, 30.));
                s.line(DASHED, (x, 30.), (x, 66.));
                s.circle(MASK, (x, 30.), 6.);
                s.mid(t, (x, 30.), 3.6);
            }
            s.line(DASHED, (24., 66.), (150., 66.));
            s.line(DASHED, (150., 0.), (150., 92.));
            s.circle(CUT, (0., 0.), 3.);
            s.tag("Vent through roof", (150., 84.));
            s.tag("Drain, size ____ slope ____", (112., 0.));
            s.tag("Fixture trap and trap arm", (132., 24.));
        }
        "PLUMBING RISER" => {
            s.line(HEAVY, (0., -20.), (0., 200.));
            for (y, t) in [(20., "FIRST FLOOR"), (110., "SECOND FLOOR")] {
                s.line(LIGHT, (-60., y - 12.), (110., y - 12.));
                s.note(t, (-58., y - 2.), 5., c"");
                s.line(CUT, (0., y), (90., y + 4.));
                for x in [36., 88.] {
                    s.line(CUT, (x, y + 4.), (x, y + 24.));
                    s.circle(THIN, (x, y + 28.), 4.);
                }
                s.path(DASHED, &[(88., y + 30.), (88., y + 48.), (0., y + 48.)]);
            }
            s.tag("Vent through roof, size ____", (0., 194.));
            s.tag("Branch drain, size ____", (70., 113.));
            s.tag("Stack to building drain, size ____", (0., -12.));
        }
        "200 A ELEC RISER (ABOVE GROUND)"
        | "200 A ELEC RISER (UNDERGROUND)"
        | "FL 200 A ELEC RISER" => {
            let below = name.contains("UNDER");
            s.rect(CUT, 0., 48., 12., 72.);
            s.circle(CUT, (6., 63.), 4.5);
            s.mid("M", (6., 63.), 4.);
            s.rect(CUT, 40., 42., 56., 76.);
            s.mid("200 A", (48., 62.), 3.6);
            s.mid("PANEL", (48., 55.), 3.);
            s.line(HEAVY, (12., 56.), (40., 56.));
            s.earth(-24., 84., 0.);
            if below {
                s.path(HEAVY, &[(6., 48.), (6., -24.), (-24., -24.)]);
                s.tag(
                    "Service lateral in conduit, depth per utility",
                    (-10., -24.),
                );
            } else {
                s.line(HEAVY, (6., 72.), (6., 132.));
                s.arc(CUT, (3., 132.), 3., 0., 180.);
                s.curve(DASHED, &[(0., 130.), (-14., 126.), (-34., 134.)]);
                s.tag("Weatherhead, clearance per utility", (4., 134.));
            }
            if name.starts_with("FL") {
                s.rect(CUT, 20., 50., 32., 70.);
                s.mid("DISC", (26., 60.), 3.);
                s.tag("Outdoor disconnect if required", (30., 68.));
            }
            s.path(CUT, &[(48., 42.), (48., -30.)]);
            s.line(CUT, (72., 2.), (72., -30.));
            s.line(THIN, (48., -4.), (72., -4.));
            s.tag("Grounding electrodes per code", (72., -18.));
            s.tag("Main panel, 200 A. Conductors ____", (54., 48.));
        }
        "Rabs Laundry Hookup Detail" => {
            s.rect(CUT, 0., 0., 27., 38.);
            s.rect(CUT, 30., 0., 57., 38.);
            s.circle(THIN, (13.5, 18.), 8.);
            s.circle(THIN, (43.5, 18.), 8.);
            s.rect(CUT, 8., 44., 20., 53.);
            s.circle(CUT, (10.5, 50.), 1.);
            s.circle(CUT, (17.5, 50.), 1.);
            s.circle(CUT, (14., 47.), 1.2);
            s.circle(CUT, (43.5, 8.), 2.);
            s.rect(CUT, 48., 44., 52., 48.);
            s.line(HEAVY, (-6., 0.), (64., 0.));
            s.tag("Washer box: hot, cold and drain", (18., 48.));
            s.tag("Dryer outlet or gas, per appliance", (51., 46.));
            s.tag("Dryer duct, length per maker", (45., 8.));
            s.dim((-10., 0.), (-10., 44.), "____");
        }
        "013-Bathtub Standards" => {
            s.rect(CUT, 0., 0., 60., 30.);
            s.curve(
                THIN,
                &[
                    (4., 5.),
                    (3., 15.),
                    (4., 25.),
                    (30., 27.),
                    (54., 25.),
                    (57., 15.),
                    (54., 5.),
                    (30., 3.),
                    (4., 5.),
                ],
            );
            s.circle(THIN, (9., 15.), 1.5);
            s.rect(DASHED, 0., -30., 60., 0.);
            s.dim((0., 36.), (60., 36.), "60\" nominal");
            s.dim((-6., 0.), (-6., 30.), "30\" nominal");
            s.tag("Clear floor space per code", (54., -16.));
            s.tag("Confirm tub size and drain end", (10., 15.));
        }
        "014-Shower Standards" => {
            s.rect(CUT, 0., 0., 36., 36.);
            s.line(LIGHT, (0., 0.), (36., 36.));
            s.line(LIGHT, (0., 36.), (36., 0.));
            s.circle(MASK, (18., 18.), 2.);
            s.rect(THIN, 0., -4., 36., 0.);
            s.arc(DASHED, (4., -2.), 26., 270., 360.);
            s.dim((0., 42.), (36., 42.), "36\" drawn, min ____");
            s.tag("Drain, slope floor per code", (19., 18.));
            s.tag("Curb and door swing outward", (30., -2.));
        }
        "015-Bath Fixture Standards" => {
            s.rect(CUT, 0., 0., 96., 4.);
            s.rect(THIN, 8., -8., 28., 0.);
            s.curve(
                THIN,
                &[
                    (10., -8.),
                    (11., -22.),
                    (18., -28.),
                    (25., -22.),
                    (26., -8.),
                ],
            );
            s.rect(THIN, 46., -21., 82., 0.);
            s.curve(
                THIN,
                &[
                    (56., -10.),
                    (64., -5.),
                    (72., -10.),
                    (64., -16.),
                    (56., -10.),
                ],
            );
            s.dim((0., 10.), (18., 10.), "____");
            s.dim((18., 18.), (64., 18.), "____");
            s.dim((18., -56.), (18., -28.), "____");
            s.tag("Toilet centerline to wall", (18., -14.));
            s.tag("Lavatory, spacing per code", (76., -12.));
        }
        "Linen Standards" => {
            s.rect(CUT, 0., 0., 30., 90.);
            for i in 1..6 {
                let y = 15. * i as f64;
                s.rect(THIN, 0., y, 30., y + 0.75);
            }
            s.rect(CUT, 48., 0., 68., 90.);
            s.dim((48., 95.), (68., 95.), "Depth ____");
            s.dim((-5., 15.), (-5., 30.), "____");
            s.tag("Side section", (64., 50.));
            s.tag("Adjustable shelves", (27., 60.4));
        }
        _ => return false,
    }
    true
}

/// Tables that a user fills in. Only plain arithmetic is filled in here.
fn tables(s: &mut Sketch, name: &str) -> bool {
    const ENTER: &str = "Enter values from the adopted code or the engineer";
    let blank = |first: &[&str], columns: usize| -> Vec<String> {
        first
            .iter()
            .map(|v| format!("{v}{}", "|".repeat(columns - 1)))
            .collect()
    };
    match name {
        "Door Schedule With Type Only" => {
            s.table(
                "DOOR SCHEDULE",
                "TYPE|DESCRIPTION|QTY",
                &blank(&["A", "B", "C", "D", "E", "F"], 3),
            );
        }
        "Rabs Door Selector Schedules" => {
            for (i, t) in ["SWING", "PAIR", "POCKET", "BIFOLD"]
                .into_iter()
                .enumerate()
            {
                let x = 60. * i as f64;
                s.rect(CUT, x, 12., x + 32., 92.);
                match i {
                    0 => s.path(DASHED, &[(x + 32., 92.), (x, 52.), (x + 32., 12.)]),
                    1 => s.line(CUT, (x + 16., 12.), (x + 16., 92.)),
                    2 => s.rect(DASHED, x - 14., 12., x, 92.),
                    _ => {
                        for k in 1..4 {
                            s.line(THIN, (x + 8. * k as f64, 12.), (x + 8. * k as f64, 92.));
                        }
                    }
                }
                s.mid(t, (x + 16., 100.), 5.);
            }
            s.table(
                "DOOR SELECTOR",
                "MARK|STYLE|WIDTH|HEIGHT|CORE|HARDWARE",
                &blank(&["1", "2", "3", "4"], 6),
            );
        }
        "Extended Lot Analysis" => s.table(
            "EXTENDED LOT ANALYSIS",
            "ITEM|EXISTING SF|PROPOSED SF|TOTAL SF|PERCENT OF LOT",
            &blank(
                &[
                    "Lot area",
                    "House footprint",
                    "Garage",
                    "Covered porches",
                    "Decks and patios",
                    "Driveway",
                    "Walks",
                    "Pool",
                    "Accessory buildings",
                    "Open space",
                ],
                5,
            ),
        ),
        "Lot Analysis Breakdown Block" => s.table(
            "LOT ANALYSIS",
            "ITEM|AREA SF|PERCENT OF LOT",
            &blank(&["Lot area", "Building coverage", "Paving", "Landscape"], 3),
        ),
        "New Construction Lot Analysis" => s.table(
            "NEW CONSTRUCTION LOT ANALYSIS",
            "ITEM|ALLOWED|PROPOSED|COMPLIES",
            &blank(
                &[
                    "Lot area",
                    "Building coverage",
                    "Impervious cover",
                    "Floor area",
                    "Building height",
                    "Front setback",
                    "Side setbacks",
                    "Rear setback",
                ],
                4,
            ),
        ),
        "2 Percet Impervious" => s.table(
            "IMPERVIOUS COVER",
            "SURFACE|AREA SF|NOTES",
            &[
                "Roofs||",
                "Driveway||",
                "Walks and patios||",
                "Other||",
                "Total impervious (A)||",
                "Lot area (B)||",
                "Impervious share||100 x A / B",
            ],
        ),
        "BWP SCHEDULE" => s.table(
            "BRACED WALL PANEL SCHEDULE",
            "MARK|METHOD|MIN LENGTH|PANEL|EDGE NAIL|FIELD NAIL|HOLD-DOWN",
            &blank(&["BWP-1", "BWP-2", "BWP-3", "BWP-4"], 7),
        ),
        "bwp nail schedule" => s.table(
            "BRACED WALL FASTENING",
            "CONNECTION|FASTENER|SPACING",
            &blank(
                &[
                    "Panel edges",
                    "Panel field",
                    "Bottom plate to rim",
                    "Top plate to framing",
                    "Blocked joints",
                    "Plate splice",
                ],
                3,
            ),
        ),
        "MM SECTION TEXT WALL HEIGHT TABLE" => s.table(
            "WALL HEIGHTS",
            "FLOOR|TOP OF SUBFLOOR|PLATE HEIGHT|CEILING HEIGHT",
            &blank(&["Basement", "Main", "Upper", "Garage"], 4),
        ),
        "MM 2018 IRC TABLE 403 FOOTINGS" => {
            s.table(
                "FOOTING SIZES, 2018 IRC SECTION R403",
                "STORIES AND WALL|SNOW LOAD|SOIL BEARING|WIDTH|THICKNESS",
                &blank(
                    &[
                        "1 story, light frame",
                        "2 story, light frame",
                        "3 story, light frame",
                        "1 story, veneer",
                        "2 story, veneer",
                        "Block or concrete",
                    ],
                    5,
                ),
            );
            s.note(ENTER, (0., 8.), SHEET_SIZE, c"");
        }
        "MM KITSAP DESIGN CRITERIA" | "MM KITSAP DESIGN CRITERIA AND LOADS" => {
            let mut rows = vec![
                "Ground snow load",
                "Wind speed",
                "Wind exposure",
                "Seismic category",
                "Frost depth",
                "Winter design temperature",
                "Flood hazard",
            ];
            if name.ends_with("LOADS") {
                rows.extend([
                    "Roof live load",
                    "Roof dead load",
                    "Floor live load",
                    "Floor dead load",
                    "Deck live load",
                    "Soil bearing",
                ]);
            }
            s.table(
                "KITSAP COUNTY DESIGN CRITERIA",
                "CRITERION|VALUE|SOURCE AND DATE",
                &blank(&rows, 3),
            );
            s.note(
                "Confirm all values with the county before use",
                (0., 8.),
                SHEET_SIZE,
                c"",
            );
        }
        "MM KITSAP SETBACKS" => {
            s.table(
                "KITSAP COUNTY SETBACKS",
                "YARD|REQUIRED|PROPOSED|ZONE",
                &blank(
                    &[
                        "Front",
                        "Side",
                        "Other side",
                        "Rear",
                        "Shoreline or critical area",
                    ],
                    4,
                ),
            );
            s.note(
                "Confirm all values with the county before use",
                (0., 8.),
                SHEET_SIZE,
                c"",
            );
        }
        "MM TABLE 403.4.2 WHOLE HOUSE" => {
            s.table(
                "TABLE 403.4.2 WHOLE HOUSE WORKSHEET",
                "SYSTEM|REQUIRED|PROVIDED|LOCATION",
                &blank(&["Item 1", "Item 2", "Item 3", "Item 4"], 4),
            );
            s.note(ENTER, (0., 8.), SHEET_SIZE, c"");
        }
        "MM WSEC R406.3 ENERGY CREDITS BY SIZE" => {
            s.table(
                "WSEC R406.3 ENERGY CREDITS",
                "DWELLING SIZE|CREDITS REQUIRED|OPTIONS CHOSEN|CREDITS CLAIMED",
                &blank(
                    &[
                        "Small dwelling",
                        "Medium dwelling",
                        "Large dwelling",
                        "Addition",
                    ],
                    4,
                ),
            );
            s.note(ENTER, (0., 8.), SHEET_SIZE, c"");
        }
        "MM TEXT PITCH TO DEGREES" => {
            let rows: Vec<String> = (1..=18)
                .map(|rise| {
                    let t = rise as f64 / 12.;
                    format!("{rise}:12|{:.2}|{:.4}", t.atan().to_degrees(), t.hypot(1.))
                })
                .collect();
            s.table("ROOF PITCH TO DEGREES", "PITCH|DEGREES|SLOPE FACTOR", &rows);
        }
        "MM TEXT PLAN SCALES" | "MM TEXT SCALES" => {
            let mut rows = vec![
                ("1/8\"", 96),
                ("3/16\"", 64),
                ("1/4\"", 48),
                ("3/8\"", 32),
                ("1/2\"", 24),
            ];
            if name == "MM TEXT SCALES" {
                rows.extend([
                    ("3/4\"", 16),
                    ("1\"", 12),
                    ("1 1/2\"", 8),
                    ("3\"", 4),
                    ("6\"", 2),
                    ("12\"", 1),
                ]);
            }
            let rows: Vec<String> = rows
                .into_iter()
                .map(|(scale, ratio)| format!("{scale} = 1'-0\"|1:{ratio}|{}\"", ratio as f64 / 8.))
                .collect();
            let title = if name == "MM TEXT SCALES" {
                "DRAWING SCALES"
            } else {
                "PLAN SCALES"
            };
            s.table(title, "SCALE|RATIO|SIZE FOR 1/8\" TEXT", &rows);
        }
        "ALLOWED FIXTURE FLOW RATES" => {
            s.table(
                "FIXTURE FLOW RATES",
                "FIXTURE|MAXIMUM ALLOWED|SPECIFIED",
                &blank(
                    &[
                        "Toilet",
                        "Shower head",
                        "Lavatory faucet",
                        "Kitchen faucet",
                        "Tub filler",
                        "Hose bibb",
                    ],
                    3,
                ),
            );
            s.note(ENTER, (0., 8.), SHEET_SIZE, c"");
        }
        "Toal Allowed Wattage" => s.table(
            "TOTAL ALLOWED WATTAGE",
            "ROOM|FIXTURES|WATTS EACH|TOTAL WATTS|ALLOWED",
            &blank(
                &["Kitchen", "Baths", "Halls", "Bedrooms", "Exterior", "Total"],
                5,
            ),
        ),
        "MM Abbreviations" => s.table(
            "ABBREVIATIONS",
            "ABBR.|MEANING|ABBR.|MEANING",
            &[
                "A.F.F.|Above finish floor|MAX.|Maximum",
                "BM.|Beam|MIN.|Minimum",
                "CLG.|Ceiling|N.T.S.|Not to scale",
                "CMU|Concrete masonry unit|O.C.|On center",
                "CONC.|Concrete|O.H.|Overhead",
                "DN.|Down|P.T.|Preservative treated",
                "EQ.|Equal|R.O.|Rough opening",
                "EXT.|Exterior|SHTG.|Sheathing",
                "F.F.|Finish floor|T.O.|Top of",
                "FDN.|Foundation|TYP.|Typical",
                "FTG.|Footing|U.N.O.|Unless noted otherwise",
                "INT.|Interior|W/|With",
            ],
        ),
        _ => return false,
    }
    true
}

/// Note sheets and title block parts. The wording is original and general.
fn sheets(s: &mut Sketch, name: &str) -> bool {
    match name {
        "BWP SPEC" => s.sheet(
            "BRACED WALL PANEL NOTES",
            &[
                "Bracing method: ________  Design source: ________",
                "Panel type and thickness: ________",
                "Edge and field fastening: ________ / ________",
                "Block horizontal panel joints where the method requires it.",
                "Carry bracing loads to the foundation through each floor.",
                "Do not cut braced panels without approval.",
            ],
        ),
        "FLOOR FRAMING ELECTRICAL NOTES" => s.sheet(
            "FLOOR FRAMING: ELECTRICAL COORDINATION",
            &[
                "Coordinate recessed lights with joist layout before framing.",
                "Do not notch or bore beams without written approval.",
                "Follow the joist maker's hole chart for engineered joists.",
                "Protect cables near framing edges as the code requires.",
                "Seal penetrations through rated and air barrier assemblies.",
            ],
        ),
        "FRM NOTES" => s.sheet(
            "FRAMING NOTES",
            &[
                "Verify dimensions on site before cutting material.",
                "Lumber species and grade: ________",
                "Stud spacing: ____ o.c.  Joist spacing: ____ o.c.",
                "Use treated lumber where wood bears on concrete.",
                "Install connectors with the fasteners their maker lists.",
            ],
        ),
        "FRM-Notes" => s.sheet(
            "GENERAL FRAMING PLAN NOTES",
            &[
                "Align framing with loads above. Block solid under posts.",
                "Beam and header sizes: see schedule on sheet ____",
                "Truss drawings to be reviewed before fabrication.",
                "Brace walls and trusses until sheathing is complete.",
                "Report conflicts between plans and site conditions.",
                "Roof sheathing: ________  Fastening: ________",
            ],
        ),
        "FRM-FLR-PLN-NOTES" => s.sheet(
            "FLOOR FRAMING PLAN NOTES",
            &[
                "Joist type and spacing: ________ at ____ o.c.",
                "Subfloor: ________, glued and fastened: ________",
                "Double joists below parallel partitions where shown.",
                "Block joists at bearing points and below braced walls.",
                "Keep joists clear of toilet and tub drains.",
            ],
        ),
        "AIR SEALING REQUIREMENTS TEMPLATE TEXT 2018" => s.sheet(
            "AIR SEALING CHECKLIST, 2018 CODE CYCLE",
            &[
                "[  ] Continuous air barrier shown on sections",
                "[  ] Sill plates, rim joists and top plates sealed",
                "[  ] Window and door frames sealed to framing",
                "[  ] Duct, pipe and wire penetrations sealed",
                "[  ] Recessed fixtures sealed to ceiling board",
                "[  ] Attic and crawl hatches insulated and gasketed",
                "[  ] Blower door target ____  Result ____  Date ____",
            ],
        ),
        "MM TEXT GENERAL FRAMING NOTES" => s.sheet(
            "GENERAL FRAMING",
            &[
                "Framing follows the adopted code and these drawings.",
                "Studs, exterior: ________  Studs, interior: ________",
                "Headers not listed: ask before framing the opening.",
                "Lap top plates at corners and intersections.",
                "Provide backing for cabinets, rails and grab bars.",
                "Fire block concealed spaces as the code requires.",
            ],
        ),
        "MM TEXT GENERAL: CARPENTRY" => s.sheet(
            "GENERAL: CARPENTRY",
            &[
                "Store lumber off the ground and keep it dry.",
                "Set work plumb, level and square before fastening.",
                "Exterior trim: ________  Interior trim: ________",
                "Prime cut ends of exterior trim before installation.",
                "Field verify openings before ordering millwork.",
            ],
        ),
        "MM TEXT NOTE DOOR AND WINDOW" => s.sheet(
            "DOOR AND WINDOW NOTES",
            &[
                "Verify rough openings with the unit maker.",
                "Sizes on plans are: [  ] unit  [  ] rough opening",
                "Maximum U-factor ____  Maximum SHGC ____",
                "Verify egress units in all sleeping rooms.",
                "Use safety glazing at locations the code lists.",
                "Flash sills, then jambs, then heads to drain.",
            ],
        ),
        "MM TEXT NOTE FOUNDATION" => s.sheet(
            "FOUNDATION NOTES",
            &[
                "Concrete strength: ____ psi  Soil bearing: ____ psf",
                "Bear footings on undisturbed soil or tested fill.",
                "Footing depth below grade: ____",
                "Reinforcing: ________  Laps and cover: ________",
                "Anchor bolts: ________ at ____ o.c.",
                "Slope finish grade away from the foundation.",
            ],
        ),
        "FND-Notes" => s.sheet(
            "FOUNDATION PLAN NOTES",
            &[
                "Verify layout, corners and elevations before the pour.",
                "Set anchors and hold-downs with templates.",
                "Place sleeves for utilities before the pour.",
                "Crawl vent area required ____  Provided ____",
                "Vapor retarder: ________, lap and tape joints.",
                "Slab control joints: see plan or ____ on center.",
            ],
        ),
        "MM WSEC CODE COMPLIANCE REQ" => s.sheet(
            "WSEC COMPLIANCE SUMMARY",
            &[
                "Code edition: ____  Compliance path: ________",
                "Insulation: roof ____  wall ____  floor ____  slab ____",
                "Windows U-factor ____  Doors ____  Skylights ____",
                "Air leakage target: ____  Tested: ____",
                "Heating system: ________  Water heating: ________",
                "Energy credits required ____  Claimed ____",
            ],
        ),
        "ATTIC ACCESS - NOTE BOX" => {
            s.rect(DASHED, 0., 14., 30., 36.);
            s.mid("ATTIC", (15., 25.), 4.5);
            s.sheet(
                "ATTIC ACCESS",
                &[
                    "Rough opening: ____ x ____  Headroom above: ____",
                    "Insulate and gasket the hatch.",
                    "Keep a clear path to any equipment.",
                ],
            );
        }
        "CAL-GREEN-PLAN" => s.sheet(
            "CALGREEN CHECKLIST",
            &[
                "[  ] Storm water and drainage plan",
                "[  ] Water-saving fixtures, see fixture table",
                "[  ] Irrigation controller: ________",
                "[  ] Construction waste diversion plan",
                "[  ] Low emitting paints, adhesives and flooring",
                "[  ] Bath fans and humidity control",
                "[  ] EV charging provision: ________",
                "Edition and local amendments: ________",
            ],
        ),
        "T-24" => s.sheet(
            "TITLE 24 ENERGY NOTES",
            &[
                "Climate zone: ____  Method: ________",
                "Certificate of compliance is on sheet ____",
                "Field verification required: ________",
                "Insulation: roof ____  wall ____  floor ____",
                "Solar and battery provision: ________",
                "Lighting controls are shown on the electrical plan.",
            ],
        ),
        "ELECT-NOTES-K" => s.sheet(
            "KITCHEN ELECTRICAL NOTES",
            &[
                "Countertop receptacle spacing per code: ____",
                "Provide GFCI and AFCI protection where required.",
                "Dedicated circuits: ________________",
                "Range: ____ A  Oven: ____ A  Hood: ____ CFM",
                "Verify appliance locations before rough-in.",
                "Under-cabinet lighting: ________",
            ],
        ),
        "SUN-Def" => s.sheet(
            "SUNROOM DEFINITION WORKSHEET",
            &[
                "Glazed area ____ sf  Wall and roof area ____ sf",
                "Glazed share = 100 x glazed area / total area",
                "Thermally isolated: [  ] yes  [  ] no",
                "Heated or cooled: [  ] yes  [  ] no",
                "Compare with the definition in the adopted code.",
            ],
        ),
        "MECH-Notes" => s.sheet(
            "MECHANICAL NOTES",
            &[
                "Size equipment by load calculation, dated ____",
                "Heating ____ BTU/h  Cooling ____ BTU/h",
                "Duct insulation and sealing: ________",
                "Exhaust fans discharge outdoors.",
                "Provide combustion air for fuel-burning appliances.",
                "Whole house ventilation rate: ____ CFM",
            ],
        ),
        "PLUMB-NOTES-LAY" => s.sheet(
            "PLUMBING LAYOUT NOTES",
            &[
                "Supply material: ________  Drain material: ________",
                "Verify sewer or septic invert before layout.",
                "Drain slopes and vent sizes follow the adopted code.",
                "Provide cleanouts and accessible shutoff valves.",
                "Water heater: ________  Pressure control: ________",
                "Test supply and drains before covering.",
            ],
        ),
        "SiteNotes" => s.sheet(
            "SITE NOTES",
            &[
                "Verify property lines and setbacks with a survey.",
                "Call for utility locates before digging.",
                "Protect trees and adjoining property.",
                "Install erosion control before clearing.",
                "Slope finish grade away from buildings.",
                "Benchmark: ________  Elevation: ________",
            ],
        ),
        "Daylighting Controls" => s.sheet(
            "DAYLIGHTING CONTROLS",
            &[
                "Daylit zone: ________  Area: ____ sf",
                "Control type: [  ] switched  [  ] dimmed",
                "Sensor location: ________",
                "Target light level: ____ fc",
                "Fixtures controlled: ________",
            ],
        ),
        "1.Material Instructions For Fireplace" => s.sheet(
            "FIREPLACE MATERIALS",
            &[
                "Place the fireplace, then open its specification.",
                "Choose a surround, hearth, firebox and mantel material.",
                "Use the material painter to change one part.",
                "Check clearances to combustibles with the maker.",
                "Listed unit: ________  Model: ________",
            ],
        ),
        "Layout Site Info" => s.sheet(
            "SITE INFORMATION",
            &[
                "Address: ________________________",
                "Parcel: ____________  Zone: ________",
                "Lot area: ________ sf  Occupancy: ________",
                "Owner: ________________________",
                "Jurisdiction: ________________  Code: ________",
            ],
        ),
        "Spec Page-Legacy" => s.sheet(
            "SPECIFICATIONS",
            &[
                "General: ________________________________________",
                "Site work: ______________________________________",
                "Concrete: _______________________________________",
                "Carpentry: ______________________________________",
                "Roofing and siding: _____________________________",
                "Doors and windows: ______________________________",
                "Finishes: _______________________________________",
                "Plumbing: _______________________________________",
                "Mechanical: _____________________________________",
                "Electrical: _____________________________________",
            ],
        ),
        "Approval-1" => {
            s.rect(CUT, 0., 0., 150., 64.);
            s.line(THIN, (0., 48.), (150., 48.));
            s.mid("CLIENT APPROVAL", (75., 56.), 7.);
            for (y, t) in [(34., "SIGNATURE"), (12., "NAME")] {
                s.line(THIN, (8., y), (96., y));
                s.note(t, (8., y - 1.5), 3.5, c"");
                s.line(THIN, (106., y), (142., y));
                s.note("DATE", (106., y - 1.5), 3.5, c"");
            }
        }
        "Rabbitt Design Business Card" => {
            // Card size at a scale that suits the other plan lettering.
            s.rect(CUT, 0., 0., 105., 60.);
            s.rect(THIN, 6., 32., 30., 54.);
            s.mid("LOGO", (18., 43.), 5.);
            s.note("COMPANY NAME", (36., 52.), 6., c"")
                .set_flag(c"bold", true);
            s.note("Name, title", (36., 42.), 4.5, c"");
            s.note(
                "Phone: ________\nEmail: ________\nWeb: ________",
                (6., 25.),
                4.5,
                c"",
            );
        }
        _ => return false,
    }
    true
}

// Placement.

#[derive(Debug, PartialEq)]
enum InstallError {
    Unsuitable,
    Full,
    Unknown,
}

fn sketch(row: Row) -> Option<Sketch> {
    let mut s = Sketch::new();
    if !draw(&mut s, row.name) {
        return None;
    }
    s.finish(&row.label());
    Some(s)
}

/// The definition of this row in the plan, and whether it had to be added.
/// An existing one is kept as the user left it. Checks precede all edits.
fn install(mut drawing: PlanEdit<'_>, row: Row) -> Result<(CString, bool), InstallError> {
    let plan = drawing.view();
    let defs = plan.field(c"cadBlockDefs");
    if plan.kind() != OBJECT || (plan.has(c"cadBlockDefs") && defs.kind() != ARRAY) {
        return Err(InstallError::Unsuitable);
    }
    let key = owned_text(&row.id());
    if let Some(def) = defs.children().find(|def| def.is(DETAIL_KEY, &key)) {
        return Ok((def.id().to_owned(), false));
    }
    if defs.count() as usize >= MAX_DEFINITIONS {
        return Err(InstallError::Full);
    }
    let content = sketch(row).ok_or(InstallError::Unknown)?;
    let label = row.label();
    let mut name = owned_text(&label);
    let mut copy = 2;
    while defs.children().any(|def| def.is(c"name", &name)) {
        name = owned_text(&format!("{label} {copy}"));
        copy += 1;
    }
    let mut def = drawing.append_entity(c"cadBlockDefs", None);
    def.set_text(c"name", &name);
    def.set_flag(DETAIL, true);
    def.set_text(DETAIL_KEY, &key);
    def.replace(c"shapes", content.shapes);
    def.replace(c"texts", content.texts);
    Ok((def.view().id().to_owned(), true))
}

/// Add the block to the plan if it is new, then start the Insert CAD Block
/// tool with it. False means that the row is not a CAD block.
///
/// # Safety
/// Run on the editor thread with a live drawing. No borrow of the drawing
/// may span this call, which edits the plan and changes the tool.
pub(crate) unsafe fn activate(row: Row) -> bool {
    if row.kind != "CAD Block" {
        return false;
    }
    if visiting_specs() || !on_editor_thread() {
        return true;
    }
    // SAFETY: the edit ends before anything can dispatch messages.
    let result = install(unsafe { PlanEdit::from_raw(plan()) }, row);
    let key = match result {
        Ok((key, added)) => {
            if added {
                app().action.set(fixed_text(c"Add CAD block"));
                // SAFETY: no borrow of the drawing is held.
                unsafe { changed(true) };
            }
            key
        }
        Err(error) => {
            let message = match error {
                InstallError::Full => wide_ptr!(
                    "The plan has too many CAD blocks and details. Delete unused ones first."
                ),
                _ => wide_ptr!("This plan cannot store the CAD block. Nothing was added."),
            };
            // SAFETY: the message is static and terminated.
            unsafe { notice(message) };
            return true;
        }
    };
    // SAFETY: only the drawing that is open now is read.
    let current = unsafe { PlanRef::from_raw(plan()) };
    if current.field(c"cadBlockDefs").find_id(&key).is_null() {
        return true;
    }
    let mut options = json::Owned::empty_object();
    options.edit().set_text(c"def", &key);
    // SAFETY: the options are detached from the drawing.
    unsafe { begin_variant(LINE_TOOL, CAD_INSERT_BLOCK, Some(options)) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::rows;
    use std::collections::{HashMap, HashSet};

    fn blocks() -> impl Iterator<Item = Row> {
        rows().filter(|row| row.kind == "CAD Block")
    }

    #[test]
    fn every_row_has_a_small_valid_drawing() {
        assert_eq!(blocks().count(), 358);
        for row in blocks() {
            let s = sketch(row).unwrap_or_else(|| panic!("no drawing: {}", row.name));
            let (shapes, texts) = (s.shapes.view(), s.texts.view());
            assert!(
                (1..=400).contains(&shapes.count()),
                "{} {}",
                row.name,
                shapes.count()
            );
            assert!(texts.count() <= 80, "{} {}", row.name, texts.count());
            for shape in shapes.children() {
                let pts = shape.field(c"pts");
                let expected = match shape.text(c"kind").to_bytes() {
                    b"line" => 2..=2,
                    b"arc" => 3..=3,
                    b"circle" => 1..=1,
                    b"polyline" | b"spline" => 2..=200,
                    other => panic!("{}: {other:?}", row.name),
                };
                assert!(expected.contains(&pts.count()), "{}", row.name);
                let points: Vec<V> = pts.children().map(|p| p.xy()).collect();
                assert!(
                    points
                        .iter()
                        .all(|p| p.x.abs() < 1000. && p.y.abs() < 1000.),
                    "{}",
                    row.name
                );
                // Normalization removes smaller shapes when a plan opens.
                if shape.is(c"kind", c"circle") {
                    assert!(shape.num(c"r") > 0.05, "{}", row.name);
                } else {
                    assert!(
                        points.iter().any(|&p| dist(p, points[0]) > 0.05),
                        "{}",
                        row.name
                    );
                }
            }
            for note in texts.children() {
                let value = note.text(c"text").to_str().unwrap();
                assert!(
                    !value.is_empty() && !value.contains('\u{2014}'),
                    "{}",
                    row.name
                );
                assert!(note.num(c"size") > 0.05, "{}", row.name);
            }
        }
    }

    #[test]
    fn different_names_have_different_drawings() {
        let mut seen = HashMap::new();
        let mut duplicates = Vec::new();
        for row in blocks() {
            // Leave out the title, which would hide a repeated drawing.
            let mut s = Sketch::new();
            assert!(draw(&mut s, row.name));
            let mut stamp = s.texts.view().stamp(s.shapes.view().stamp(0));
            for (value, _) in &s.labels {
                stamp = owned_text(value).as_bytes().iter().fold(stamp, |h, &b| {
                    h.wrapping_mul(1_099_511_628_211) ^ u64::from(b)
                });
            }
            if let Some(name) = seen.insert(stamp, row.name) {
                if name != row.name {
                    duplicates.push((name, row.name));
                }
            }
        }
        assert!(duplicates.is_empty(), "Repeated drawings: {duplicates:?}");
    }

    #[test]
    fn a_block_is_added_once_and_keeps_its_edits() {
        let mut plan = json::Owned::from_bytes(br#"{"levels":[{"id":"floor"}]}"#).unwrap();
        let row = blocks().next().unwrap();
        let (key, added) = install(plan.edit(), row).unwrap();
        assert!(added && !key.is_empty());
        plan.edit()
            .into_field(c"cadBlockDefs")
            .at(0)
            .set_text(c"name", c"Mine");
        let stamp = plan.view().stamp(0);
        assert_eq!(install(plan.edit(), row), Ok((key, false)));
        assert_eq!(plan.view().stamp(0), stamp);
        assert!(plan.view().field(c"cadBlockDefs").at(0).flag(DETAIL));
    }

    #[test]
    fn repeated_names_stay_apart_and_unsuitable_plans_are_unchanged() {
        let mut plan = json::Owned::from_bytes(br#"{"levels":[{"id":"floor"}]}"#).unwrap();
        for row in blocks() {
            assert!(install(plan.edit(), row).unwrap().1);
        }
        let defs = plan.view().field(c"cadBlockDefs");
        let names: HashSet<_> = defs.children().map(|def| def.text(c"name")).collect();
        let ids: HashSet<_> = defs.children().map(|def| def.id()).collect();
        assert_eq!(names.len(), 358);
        assert_eq!(ids.len(), 358);
        let mut bad = json::Owned::from_bytes(br#"{"cadBlockDefs":{}}"#).unwrap();
        let stamp = bad.view().stamp(0);
        let row = blocks().next().unwrap();
        assert_eq!(install(bad.edit(), row), Err(InstallError::Unsuitable));
        assert_eq!(bad.view().stamp(0), stamp);
    }

    #[test]
    fn other_kinds_are_left_to_their_own_tools() {
        let row = rows().find(|row| row.kind != "CAD Block").unwrap();
        // SAFETY: the kind is checked before the editor is used.
        assert!(!unsafe { activate(row) });
    }
}
