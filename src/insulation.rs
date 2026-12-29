//! Wall Insulation Calculator.
//!
//! Heat flow through a flat, above-grade wall area. The engine works in SI
//! (RSI in m2.K/W, conductivity in W/(m.K)) with thicknesses in inches, the
//! length unit of every plan. Framed layers combine framing and cavity by
//! area. The dialog never judges code compliance.
use crate::*;
use std::ffi::{CStr, CString};

/// 1 m2.K/W in h.ft2.F/Btu.
pub(crate) const R_PER_RSI: f64 = 5.678263;
const METRE: f64 = 0.0254;
const LAYER_LIMIT: usize = 24;
const FRAMED_LIMIT: usize = 6;
const NAME_LIMIT: usize = 80;
const SAVED_LIMIT: i32 = 64;
const SAVED_BYTES: usize = 256 * 1024;
const WOOD_K: f64 = 0.1176;
const STEEL_K: f64 = 62.;
/// Web of a common 18 gauge stud, in inches.
const STEEL_WEB: f64 = 0.046;
const STILL_AIR: f64 = 0.18;
const FILM_OUT: &str = "Outside air film";
const FILM_IN: &str = "Inside air film";
const SAVED: &CStr = c"insulationAssemblies";
const RESULT: &CStr = c"insulation";
const DISCLAIMER: &str =
    "This is a calculation aid. It is not a code compliance finding.";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn c_text(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}
fn clean_name(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(NAME_LIMIT)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    Unknown,
    /// Resistance of the whole layer.
    Rsi(f64),
    /// Conductivity, multiplied out over the layer thickness.
    K(f64),
}

impl Value {
    fn rsi(self, inches: f64) -> Option<f64> {
        let r = match self {
            Self::Unknown => return None,
            Self::Rsi(r) => r,
            Self::K(k) => inches * METRE / k,
        };
        (r.is_finite() && r >= 0.).then_some(r)
    }
    fn valid(self) -> bool {
        match self {
            Self::Unknown => true,
            Self::Rsi(r) => (0. ..=200.).contains(&r),
            Self::K(k) => (0.001..=1000.).contains(&k),
        }
    }
}

/// A published typical value. The value is generic, never a product rating.
struct Material {
    name: &'static str,
    inches: f64,
    value: Value,
    insulation: bool,
}

const fn matter(name: &'static str, inches: f64, value: Value) -> Material {
    Material { name, inches, value, insulation: false }
}
const fn insul(name: &'static str, inches: f64, value: Value) -> Material {
    Material { name, inches, value, insulation: true }
}
/// Batts are rated for the whole piece at its installed depth.
const fn batt(name: &'static str, inches: f64, r: f64) -> Material {
    insul(name, inches, Value::Rsi(r / R_PER_RSI))
}

static MATERIALS: &[Material] = &[
    matter(FILM_OUT, 0., Value::Rsi(0.03)),
    matter(FILM_IN, 0., Value::Rsi(0.12)),
    matter("Still air space, 3/8 in", 0.375, Value::Rsi(0.15)),
    matter("Still air space, 1/2 in", 0.5, Value::Rsi(0.16)),
    matter("Still air space, 3/4 in or more", 0.75, Value::Rsi(STILL_AIR)),
    matter("Vinyl or metal siding", 0.5, Value::Rsi(0.11)),
    matter("Wood siding", 0.5, Value::K(0.12)),
    matter("Fiber-cement siding", 0.3125, Value::K(0.30)),
    matter("Stucco", 0.875, Value::K(0.72)),
    matter("Brick veneer", 3.625, Value::K(0.9)),
    matter("Stone veneer", 1.5, Value::K(2.3)),
    matter("Ceramic tile", 0.375, Value::K(1.3)),
    matter("House wrap", 0., Value::Rsi(0.)),
    matter("Building paper", 0., Value::Rsi(0.011)),
    matter("Polyethylene film", 0., Value::Rsi(0.)),
    matter("OSB sheathing", 0.4375, Value::K(0.102)),
    matter("Plywood sheathing", 0.5, Value::K(0.115)),
    matter("Wood fiberboard sheathing", 0.5, Value::K(0.055)),
    matter("Gypsum sheathing", 0.5, Value::K(0.159)),
    matter("Drywall", 0.5, Value::K(0.164)),
    matter("Solid softwood", 1.5, Value::K(WOOD_K)),
    matter("Glass", 0.25, Value::K(1.)),
    matter("Concrete, normal weight", 8., Value::K(2.3)),
    matter("Hollow concrete block, 8 in, normal weight", 7.625, Value::Rsi(0.20)),
    batt("Batt R-12", 3.5, 12.),
    batt("Batt R-13", 3.5, 13.),
    batt("Batt R-14", 3.5, 14.),
    batt("Batt R-15", 3.5, 15.),
    batt("Batt R-19 (R-20 compressed)", 5.5, 19.),
    batt("Batt R-21", 5.5, 21.),
    batt("Batt R-22", 5.5, 22.),
    batt("Batt R-24", 5.5, 24.),
    batt("Batt R-28", 7.25, 28.),
    insul("Cellulose", 3.5, Value::K(0.040)),
    insul("Spray foam, open cell", 3.5, Value::K(0.0385)),
    insul("Spray foam, closed cell (aged)", 2., Value::K(0.0278)),
    insul("EPS foam board, type 1", 1., Value::K(0.0385)),
    insul("EPS foam board, type 2", 1., Value::K(0.0357)),
    insul("XPS foam board", 1., Value::K(0.0286)),
    insul("Polyiso foam board (aged)", 1., Value::K(0.0260)),
    insul("Mineral wool board", 1.5, Value::K(0.0361)),
    insul("Glass fiber board", 1., Value::K(0.0336)),
];

fn material(name: &str) -> &'static Material {
    MATERIALS
        .iter()
        .find(|m| m.name == name)
        .expect("material table")
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Framing {
    k: f64,
    /// Share of this layer's area, if it differs from the wall setting.
    share: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Layer {
    name: String,
    inches: f64,
    /// The cavity fill in a framed layer.
    value: Value,
    insulation: bool,
    framing: Option<Framing>,
}

fn solid_at(name: &str, inches: f64) -> Layer {
    let m = material(name);
    Layer {
        name: m.name.into(),
        inches,
        value: m.value,
        insulation: m.insulation,
        framing: None,
    }
}
fn solid(name: &str) -> Layer {
    solid_at(name, material(name).inches)
}
fn framed(label: &str, fill: &str, inches: f64) -> Layer {
    Layer {
        name: format!("{label}, {fill}"),
        inches,
        framing: Some(Framing { k: WOOD_K, share: None }),
        ..solid_at(fill, inches)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Style {
    Typical,
    Advanced,
    Interior,
    Steel,
}

const STYLES: [(Style, &CStr, &str); 4] = [
    (Style::Typical, c"typical", "Typical wood framing"),
    (Style::Advanced, c"advanced", "Advanced wood framing"),
    (Style::Interior, c"interior", "Wood framing inside concrete"),
    (Style::Steel, c"steel", "Steel studs"),
];
const SPACINGS: [f64; 4] = [12., 16., 19.2, 24.];

impl Style {
    fn index(self) -> usize {
        STYLES.iter().position(|s| s.0 == self).unwrap_or(0)
    }
    /// Typical share of the wall area taken by studs, plates, lintels and
    /// blocking. Spacings between the tabulated ones are interpolated.
    fn share(self, spacing: f64) -> f64 {
        let table = match self {
            Self::Typical => [0.245, 0.23, 0.215, 0.20],
            Self::Advanced => [0.205, 0.19, 0.175, 0.16],
            Self::Interior => [0.175, 0.16, 0.145, 0.13],
            Self::Steel => return STEEL_WEB / spacing.clamp(6., 48.),
        };
        let x = spacing.clamp(SPACINGS[0], SPACINGS[3]);
        let i = SPACINGS[1..3].iter().filter(|&&s| x > s).count();
        let t = (x - SPACINGS[i]) / (SPACINGS[i + 1] - SPACINGS[i]);
        table[i] + (table[i + 1] - table[i]) * t
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Assembly {
    name: String,
    style: Style,
    spacing: f64,
    share: Option<f64>,
    target: Option<f64>,
    layers: Vec<Layer>,
}

#[derive(Clone, Debug, PartialEq)]
struct Totals {
    /// Each listed layer, with framing and cavity already combined.
    layers: Vec<f64>,
    nominal: f64,
    continuous: f64,
    cavity: f64,
    isothermal: f64,
    parallel: f64,
    /// Not available for metal framing in more than one layer.
    effective: Option<f64>,
    weights: Option<(f64, f64)>,
}

#[derive(Debug, PartialEq)]
enum Problem {
    /// Layers whose thermal value has not been entered.
    Missing(Vec<usize>),
    Invalid(String),
}

fn blend(share: f64, framing: f64, cavity: f64) -> f64 {
    if share <= 0. {
        cavity
    } else if share >= 1. {
        framing
    } else if framing <= 0. || cavity <= 0. {
        0.
    } else {
        1. / (share / framing + (1. - share) / cavity)
    }
}

impl Assembly {
    fn share(&self) -> f64 {
        self.share.unwrap_or_else(|| self.style.share(self.spacing))
    }

    fn layer_share(&self, framing: Framing) -> f64 {
        framing.share.unwrap_or_else(|| self.share())
    }

    fn set_style(&mut self, style: Style) {
        let (from, to) = match (self.style == Style::Steel, style == Style::Steel) {
            (false, true) => (WOOD_K, STEEL_K),
            (true, false) => (STEEL_K, WOOD_K),
            _ => (0., 0.),
        };
        for framing in self.layers.iter_mut().filter_map(|l| l.framing.as_mut()) {
            if framing.k == from {
                framing.k = to;
            }
        }
        self.style = style;
    }

    fn check(&self) -> Result<(), String> {
        let bad = |text: &str| Err(text.to_owned());
        if self.layers.is_empty() {
            return bad("Add at least one layer.");
        }
        if self.layers.len() > LAYER_LIMIT {
            return bad("Use up to 24 layers.");
        }
        if self.layers.iter().filter(|l| l.framing.is_some()).count() > FRAMED_LIMIT {
            return bad("Use up to 6 framed layers.");
        }
        if !self.spacing.is_finite() || !(1. ..=240.).contains(&self.spacing) {
            return bad("Check the framing spacing.");
        }
        let share = |s: Option<f64>| s.is_none_or(|s| (0. ..=1.).contains(&s));
        if !share(self.share) {
            return bad("Enter a framing percentage from 0 to 100.");
        }
        for l in &self.layers {
            if !(0. ..=120.).contains(&l.inches) || !l.value.valid() {
                return Err(format!("Check the thickness and value of {}.", l.name));
            }
            let Some(f) = l.framing else { continue };
            if l.inches <= 0. {
                return Err(format!("Enter a thickness for {}.", l.name));
            }
            if !Value::K(f.k).valid() || !share(f.share) {
                return Err(format!("Check the framing of {}.", l.name));
            }
            let metal = f.k >= 5.;
            if metal != (self.style == Style::Steel) {
                return Err(format!(
                    "{} has {} framing. Choose the matching framing type above.",
                    l.name,
                    if metal { "metal" } else { "wood" }
                ));
            }
        }
        Ok(())
    }

    fn calculate(&self) -> Result<Totals, Problem> {
        self.check().map_err(Problem::Invalid)?;
        let mut missing = Vec::new();
        let mut rows = Vec::new();
        let (mut nominal, mut continuous, mut cavity) = (0., 0., 0.);
        let mut paths = vec![(1., 0.)];
        for (i, l) in self.layers.iter().enumerate() {
            let share = l.framing.map_or(0., |f| self.layer_share(f));
            let fill = match l.value.rsi(l.inches) {
                Some(r) => r,
                // Solid framing needs no cavity value.
                None if share >= 1. => 0.,
                None => {
                    missing.push(i);
                    continue;
                }
            };
            if l.insulation && share < 1. {
                nominal += fill;
            }
            let Some(f) = l.framing else {
                continuous += fill;
                cavity += fill;
                rows.push(fill);
                continue;
            };
            let stud = l.inches * METRE / f.k;
            cavity += if share < 1. { fill } else { stud };
            rows.push(blend(share, stud, fill));
            paths = paths
                .into_iter()
                .flat_map(|(area, r)| [(area * share, r + stud), (area * (1. - share), r + fill)])
                .filter(|p| p.0 > 0.)
                .collect();
        }
        if !missing.is_empty() {
            return Err(Problem::Missing(missing));
        }
        let isothermal: f64 = rows.iter().sum();
        let parallel = 1. / paths.iter().map(|(a, r)| a / (r + continuous)).sum::<f64>();
        if !(isothermal > 0. && isothermal.is_finite() && parallel > 0. && parallel.is_finite()) {
            return Err(Problem::Invalid(
                "The layers add up to no thermal resistance.".into(),
            ));
        }
        let count = self.layers.iter().filter(|l| l.framing.is_some()).count();
        let weights = (self.style == Style::Steel && count == 1).then(|| self.steel_weights());
        Ok(Totals {
            layers: rows,
            nominal,
            continuous,
            cavity,
            isothermal,
            parallel,
            effective: match (count, weights) {
                (0, _) => Some(isothermal),
                (_, Some((p, i))) => Some(p * parallel + i * isothermal),
                _ if self.style == Style::Steel => None,
                _ => Some(isothermal),
            },
            weights,
        })
    }

    /// Published parallel path and isothermal weights for steel studs.
    fn steel_weights(&self) -> (f64, f64) {
        let outside = self
            .layers
            .iter()
            .take_while(|l| l.framing.is_none())
            .any(|l| l.insulation && l.value.rsi(l.inches).is_some_and(|r| r > 0.));
        if self.spacing * 25.4 >= 500. {
            (0.5, 0.5)
        } else if outside {
            (0.4, 0.6)
        } else {
            (0.33, 0.67)
        }
    }
}

fn wall(name: &str, spacing: f64, middle: Vec<Layer>) -> Assembly {
    let mut layers = vec![solid(FILM_OUT), solid("Vinyl or metal siding"), solid("House wrap")];
    layers.extend(middle);
    layers.extend([solid("Polyethylene film"), solid("Drywall"), solid(FILM_IN)]);
    Assembly {
        name: name.into(),
        style: Style::Typical,
        spacing,
        share: None,
        target: None,
        layers,
    }
}

fn presets() -> Vec<Assembly> {
    let osb = || solid("OSB sheathing");
    let stud = |name, spacing, label, fill, depth| {
        wall(name, spacing, vec![osb(), framed(label, fill, depth)])
    };
    let outside = |name, spacing, fill, board, inches| {
        wall(
            name,
            spacing,
            vec![solid_at(board, inches), osb(), framed("2x6 studs", fill, 5.5)],
        )
    };
    let cellulose = "Cellulose";
    let mut all = vec![
        stud("2x4 wall, R-12, 16 in", 16., "2x4 studs", "Batt R-12", 3.5),
        stud("2x4 wall, R-14, 16 in", 16., "2x4 studs", "Batt R-14", 3.5),
        stud("2x6 wall, R-19, 16 in", 16., "2x6 studs", "Batt R-19 (R-20 compressed)", 5.5),
        stud("2x6 wall, R-22, 16 in", 16., "2x6 studs", "Batt R-22", 5.5),
        stud("2x6 wall, R-24, 16 in", 16., "2x6 studs", "Batt R-24", 5.5),
        stud("2x6 wall, R-22, 24 in", 24., "2x6 studs", "Batt R-22", 5.5),
        stud("2x6 wall, R-24, 24 in", 24., "2x6 studs", "Batt R-24", 5.5),
        stud("2x8 wall, R-28, 16 in", 16., "2x8 studs", "Batt R-28", 7.25),
    ];
    let mut advanced = stud("2x6 advanced framing, R-24, 24 in", 24., "2x6 studs", "Batt R-24", 5.5);
    advanced.style = Style::Advanced;
    all.push(advanced);
    all.extend([
        outside("2x6 wall, R-22 + 1 in EPS", 16., "Batt R-22", "EPS foam board, type 2", 1.),
        outside("2x6 wall, R-22 + 1 in XPS", 16., "Batt R-22", "XPS foam board", 1.),
        outside("2x6 wall, R-22 + 1 1/2 in mineral wool", 16., "Batt R-22", "Mineral wool board", 1.5),
        outside("2x6 wall, R-24 + 2 in polyiso, 24 in", 24., "Batt R-24", "Polyiso foam board (aged)", 2.),
        wall(
            "Double 2x4 stud wall, 12 in cellulose",
            16.,
            vec![
                osb(),
                framed("Outer 2x4 studs", cellulose, 3.5),
                solid_at(cellulose, 5.),
                framed("Inner 2x4 studs", cellulose, 3.5),
            ],
        ),
    ]);
    // Both rows of studs cross the middle 1 1/2 in of a 2x6 plate.
    let mut both = framed("Both stud rows", cellulose, 1.5);
    both.framing = Some(Framing {
        k: WOOD_K,
        share: Some(Style::Typical.share(16.) + 1.5 / 16.),
    });
    all.push(wall(
        "Staggered 2x4 studs on 2x6 plates",
        16.,
        vec![
            osb(),
            framed("Outer stud row", cellulose, 2.),
            both,
            framed("Inner stud row", cellulose, 2.),
        ],
    ));
    let mut steel = wall(
        "Steel studs, R-13 + 2 in mineral wool",
        16.,
        vec![
            solid_at("Mineral wool board", 2.),
            solid("Gypsum sheathing"),
            framed("3 1/2 in steel studs", "Batt R-13", 3.5),
        ],
    );
    steel.set_style(Style::Steel);
    all.push(steel);
    let eps = "EPS foam board, type 2";
    all.push(wall(
        "ICF, 6 in concrete, 2 1/2 in foam each side",
        16.,
        vec![
            solid_at(eps, 2.5),
            solid_at("Concrete, normal weight", 6.),
            solid_at(eps, 2.5),
        ],
    ));
    let mut core = framed("SIP splines and core", eps, 5.5);
    core.framing = Some(Framing { k: WOOD_K, share: Some(0.1) });
    all.push(wall("SIP, 6 1/2 in panel", 24., vec![osb(), core, osb()]));
    for (name, base) in [
        ("8 in concrete, 2x4 framing inside", solid("Concrete, normal weight")),
        (
            "8 in hollow block, 2x4 framing inside",
            solid("Hollow concrete block, 8 in, normal weight"),
        ),
    ] {
        let mut a = wall(
            name,
            24.,
            vec![base, solid("Still air space, 1/2 in"), framed("2x4 studs", "Batt R-14", 3.5)],
        );
        a.layers.drain(1..3);
        a.style = Style::Interior;
        all.push(a);
    }
    all
}

// Plan storage

impl Assembly {
    fn write(&self) -> json::Owned {
        let mut out = json::Owned::empty_object();
        let mut e = out.edit();
        e.set_text(c"name", &c_text(&self.name));
        e.set_text(c"framing", STYLES[self.style.index()].1);
        e.set_number(c"spacing", self.spacing);
        if let Some(x) = self.share {
            e.set_number(c"share", x);
        }
        if let Some(x) = self.target {
            e.set_number(c"target", x);
        }
        let mut rows = e.ensure_array(c"layers");
        for l in &self.layers {
            let mut row = rows.append_object();
            row.set_text(c"name", &c_text(&l.name));
            row.set_number(c"thickness", l.inches);
            match l.value {
                Value::Unknown => {}
                Value::Rsi(r) => row.set_number(c"rsi", r),
                Value::K(k) => row.set_number(c"k", k),
            }
            if l.insulation {
                row.set_flag(c"insulation", true);
            }
            if let Some(f) = l.framing {
                row.set_number(c"frameK", f.k);
                if let Some(x) = f.share {
                    row.set_number(c"share", x);
                }
            }
        }
        out
    }

    /// Files can be edited by hand. Refuse anything the engine would refuse.
    fn read(row: PlanRef<'_>) -> Option<Self> {
        let optional = |r: PlanRef<'_>, key: &CStr| r.has(key).then(|| r.number(key, f64::NAN));
        let rows = row.field(c"layers");
        if rows.kind() != ARRAY || rows.count() as usize > LAYER_LIMIT {
            return None;
        }
        let layers = rows
            .children()
            .map(|r| Layer {
                name: clean_name(&r.text(c"name").to_string_lossy()),
                inches: r.number(c"thickness", f64::NAN),
                value: if let Some(rsi) = optional(r, c"rsi") {
                    Value::Rsi(rsi)
                } else if let Some(k) = optional(r, c"k") {
                    Value::K(k)
                } else {
                    Value::Unknown
                },
                insulation: r.flag(c"insulation"),
                framing: optional(r, c"frameK").map(|k| Framing {
                    k,
                    share: optional(r, c"share"),
                }),
            })
            .collect();
        let out = Self {
            name: clean_name(&row.text(c"name").to_string_lossy()),
            style: STYLES
                .iter()
                .find(|s| row.is(c"framing", s.1))
                .map_or(Style::Typical, |s| s.0),
            spacing: row.number(c"spacing", 16.),
            share: optional(row, c"share"),
            target: optional(row, c"target").filter(|t| *t > 0. && *t <= 200.),
            layers,
        };
        out.check().is_ok().then_some(out)
    }
}

fn saved_rows(plan: PlanRef<'_>) -> PlanRef<'_> {
    plan.settings().field(SAVED)
}

fn same_name(a: &CStr, b: &str) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_lowercase()
}

fn saved_index(plan: PlanRef<'_>, name: &str) -> Option<i32> {
    saved_rows(plan)
        .children()
        .position(|r| same_name(r.text(c"name"), name))
        .map(|i| i as i32)
}

fn save_assembly(mut plan: PlanEdit<'_>, a: &Assembly) -> Result<(), &'static str> {
    if a.name.is_empty() {
        return Err("Enter a name for this assembly.");
    }
    if a.check().is_err() {
        return Err("Fix the message shown here first, then save.");
    }
    let old = saved_index(plan.view(), &a.name);
    let mut rows = saved_rows(plan.view())
        .duplicate()
        .filter(|r| r.view().kind() == ARRAY)
        .unwrap_or_else(json::Owned::empty_array);
    if old.is_none() && rows.view().count() >= SAVED_LIMIT {
        return Err("A plan can keep 64 assemblies. Delete one first.");
    }
    let row = a.write();
    if let Some(i) = old {
        rows.edit().exchange(i, row);
    } else {
        rows.edit().append_owned(row);
    }
    if rows.view().encode_bounded(SAVED_BYTES).is_none() {
        return Err("Saved assemblies are limited to 256 KB. Delete one first.");
    }
    plan.ensure_object(c"settings").replace(SAVED, rows);
    Ok(())
}

/// Changes when any layer that affects the result changes.
pub(crate) fn type_signature(kind: PlanRef<'_>) -> CString {
    let mut text = kind.text(c"use").to_string_lossy().into_owned();
    for l in kind.field(c"layers").children() {
        text += &format!(
            "|{}/{}/{}/{}/{}/{}/{}",
            l.text(c"name").to_string_lossy(),
            l.text(c"material").to_string_lossy(),
            l.num(c"thickness"),
            l.text(c"role").to_string_lossy(),
            l.text(c"stud").to_string_lossy(),
            l.num(c"spacing"),
            l.flag(c"insulation")
        );
        if l.has(c"r") {
            text += &format!("/{}", l.num(c"r"));
        }
    }
    let hash = text.bytes().fold(14695981039346656037u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(1099511628211)
    });
    c_text(&format!("{hash:016x}"))
}

fn attach_result(kind: &mut PlanEdit<'_>, a: &Assembly, rsi: f64, date: &str) {
    let signature = type_signature(kind.view());
    let mut row = a.write();
    let mut e = row.edit();
    e.set_number(c"effective", rsi);
    e.set_text(c"date", &c_text(date));
    e.set_text(c"layerCheck", &signature);
    kind.replace(RESULT, row);
}

/// One line for the wall inspector. Empty when the wall type has no result.
pub(crate) fn attached_summary(kind: PlanRef<'_>) -> Option<CString> {
    let row = kind.field(RESULT);
    let rsi = row.num(c"effective");
    if !(rsi > 0. && rsi <= 5000.) {
        return None;
    }
    let old = row.text(c"layerCheck") != type_signature(kind).as_c_str();
    Some(c_text(&format!(
        "Effective R-{:.1} (RSI {rsi:.2}), {}{}",
        rsi * R_PER_RSI,
        row.text(c"date").to_string_lossy(),
        if old { ". Layers changed since then." } else { "" }
    )))
}

/// An R-value written in a layer name, such as "R-21" or "R22".
fn labelled_r(name: &str) -> Option<f64> {
    let b = name.as_bytes();
    for i in 0..b.len() {
        if !matches!(b[i], b'R' | b'r') || (i > 0 && b[i - 1].is_ascii_alphanumeric()) {
            continue;
        }
        let rest = name[i + 1..].trim_start_matches(['-', ' ']);
        let end = rest
            .bytes()
            .take_while(|c| c.is_ascii_digit() || *c == b'.')
            .count();
        if let Ok(r) = rest[..end].parse::<f64>() {
            if (0.5..=100.).contains(&r) {
                return Some(r);
            }
        }
    }
    None
}

/// The generic material behind a plan layer, or None if the plan does not
/// say. A finish such as "lap siding" shows the look, not the substance.
fn known_material(name: &str, id: &str) -> Option<&'static Material> {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let found = if has(&["xps", "extruded"]) {
        "XPS foam board"
    } else if has(&["mineral wool", "rock wool"]) {
        "Mineral wool board"
    } else if has(&["cellulose"]) {
        "Cellulose"
    } else if has(&["insul", "foam", "batt ", "eps", "polyiso"]) {
        return None;
    } else if has(&["vinyl", "metal siding", "steel siding"]) || id.starts_with("siding-vinyl") {
        "Vinyl or metal siding"
    } else if has(&["fiber cement", "fiber-cement", "fibre cement", "fibre-cement"])
        || id.starts_with("siding-fiber-cement")
    {
        "Fiber-cement siding"
    } else if has(&["cedar", "wood siding"]) || id == "siding-shake-cedar" {
        "Wood siding"
    } else if has(&["cement board", "backer board", "block", "cmu"]) {
        return None;
    } else if has(&["house wrap", "housewrap"]) || id == "house-wrap" {
        "House wrap"
    } else {
        match id {
            "drywall" => "Drywall",
            "osb" => "OSB sheathing",
            "plywood" => "Plywood sheathing",
            _ if id.starts_with("lumber-") => "Solid softwood",
            _ if id.starts_with("stucco") => "Stucco",
            _ if id.starts_with("brick") => "Brick veneer",
            _ if id.starts_with("stone") => "Stone veneer",
            _ if id.starts_with("concrete") => "Concrete, normal weight",
            _ if id.starts_with("tile") || id.starts_with("ceramic") => "Ceramic tile",
            _ if id.starts_with("glass") => "Glass",
            _ => return None,
        }
    };
    Some(material(found))
}

fn still_air(inches: f64) -> Value {
    match inches {
        x if x >= 0.75 => Value::Rsi(STILL_AIR),
        x if x >= 0.5 => Value::Rsi(0.16),
        x if x >= 0.375 => Value::Rsi(0.15),
        _ => Value::Unknown,
    }
}

/// The R-value a plan layer states, in its own field or else in its name.
fn stated_r(layer: PlanRef<'_>, name: &str) -> Option<Value> {
    Some(layer.num(c"r"))
        .filter(|r| *r > 0. && *r <= 200.)
        .or_else(|| labelled_r(name))
        .map(|r| Value::Rsi(r / R_PER_RSI))
}

/// Nominal R of one plan layer, without framing or air films. None if the
/// plan does not say enough.
pub(crate) fn nominal_r(layer: PlanRef<'_>) -> Option<f64> {
    let name = layer.text(c"name").to_string_lossy();
    let inches = layer.num(c"thickness");
    let value = stated_r(layer, &name).or_else(|| match layer.text(c"role").to_bytes() {
        b"framing" if layer.flag(c"insulation") => None,
        b"framing" | b"air" => Some(still_air(inches)),
        _ => known_material(&name, &layer.text(c"material").to_string_lossy()).map(|m| m.value),
    })?;
    value.rsi(inches).map(|rsi| rsi * R_PER_RSI)
}

/// Wall types list their layers from the outside in.
fn from_wall_type(kind: PlanRef<'_>) -> Result<Assembly, &'static str> {
    let rows = kind.field(c"layers");
    if rows.count() == 0 {
        return Err("This wall type has no layers.");
    }
    if rows.count() as usize > LAYER_LIMIT - 2 {
        return Err("This wall type has more than 22 layers.");
    }
    let mut out = Assembly {
        name: clean_name(&kind.text(c"name").to_string_lossy()),
        style: Style::Typical,
        spacing: 16.,
        share: None,
        target: None,
        layers: vec![solid(if kind.is(c"use", c"interior") { FILM_IN } else { FILM_OUT })],
    };
    let mut steel = false;
    let mut first = true;
    let mut masonry = false;
    for row in rows.children() {
        let name = clean_name(&row.text(c"name").to_string_lossy());
        let id = row.text(c"material").to_string_lossy();
        let inches = row.num(c"thickness");
        let rated = stated_r(row, &name);
        let mut layer = Layer {
            name: if name.is_empty() { "Layer".into() } else { name },
            inches,
            value: Value::Unknown,
            insulation: false,
            framing: None,
        };
        match row.text(c"role").to_bytes() {
            b"framing" => {
                if first {
                    let spacing = row.num(c"spacing");
                    if (1. ..=240.).contains(&spacing) {
                        out.spacing = spacing;
                    }
                    if masonry {
                        out.style = Style::Interior;
                    }
                    first = false;
                }
                let label = layer.name.to_lowercase();
                steel |= label.contains("steel") || label.contains("metal") || id.starts_with("metal");
                layer.framing = Some(Framing { k: WOOD_K, share: None });
                layer.insulation = row.flag(c"insulation") || rated.is_some();
                layer.value = rated.unwrap_or(if layer.insulation {
                    Value::Unknown
                } else {
                    still_air(inches)
                });
            }
            b"air" => layer.value = still_air(inches),
            _ => {
                let found = known_material(&layer.name, &id);
                let label = layer.name.to_lowercase();
                layer.insulation = rated.is_some()
                    || found.is_some_and(|m| m.insulation)
                    || ["insul", "foam"].iter().any(|w| label.contains(w))
                    || matches!(&*id, "insulation" | "rigid-foam");
                layer.value = rated.or(found.map(|m| m.value)).unwrap_or(Value::Unknown);
                masonry |= first && (id.starts_with("concrete") || id.starts_with("block"));
            }
        }
        out.layers.push(layer);
    }
    out.layers.push(solid(FILM_IN));
    if steel {
        out.set_style(Style::Steel);
    }
    match out.check() {
        Ok(()) => Ok(out),
        Err(_) => Err("This wall type has a layer that cannot be calculated. Check its thicknesses."),
    }
}

// Units and text

fn trim_number(x: f64, places: usize) -> String {
    let s = format!("{x:.places$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        &s
    };
    if s == "-0" { "0".into() } else { s.into() }
}

fn thickness_text(inches: f64, metric: bool) -> String {
    if metric {
        format!("{} mm", trim_number(inches * 25.4, 1))
    } else if ((inches * 16.).round() / 16. - inches).abs() < 1e-6 {
        measurement_text(inches, INCHES, 16, -1).into_owned()
    } else {
        format!("{}\"", trim_number(inches, 3))
    }
}

/// Convert a conductivity to and from the way each system states it. R per
/// inch is the reciprocal, so the same function works in both directions.
fn conductivity(x: f64, metric: bool) -> f64 {
    if metric { x } else { METRE * R_PER_RSI / x }
}

fn resistance(rsi: f64, metric: bool) -> f64 {
    if metric { rsi } else { rsi * R_PER_RSI }
}
fn to_rsi(x: f64, metric: bool) -> f64 {
    if metric { x } else { x / R_PER_RSI }
}

fn number(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches('%').trim_end();
    let s = s.strip_prefix(['R', 'r']).map_or(s, |s| s.trim_start_matches('-'));
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn thickness(s: &str, metric: bool) -> Option<f64> {
    length_inches(s.trim().as_bytes(), if metric { MM } else { INCHES })
        .filter(|x| (0. ..=120.).contains(x))
}

fn spacing_text(x: f64) -> String {
    format!("{} in ({:.0} mm)", trim_number(x, 2), x * 25.4)
}

fn percent(x: f64) -> String {
    trim_number(x * 100., 2)
}

fn difference(rsi: f64, target: f64, metric: bool) -> String {
    let d = resistance(rsi - target, metric);
    let unit = if metric { "RSI " } else { "R-" };
    let places = if metric { 2 } else { 1 };
    let amount = trim_number(d.abs(), places);
    if amount == "0" {
        "Same as your target.".into()
    } else {
        format!("{unit}{amount} {} your target.", if d > 0. { "above" } else { "below" })
    }
}

fn today() -> String {
    let mut t = _SYSTEMTIME::default();
    // SAFETY: the call only fills in this structure.
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

impl Assembly {
    fn framing_line(&self) -> String {
        if self.layers.iter().all(|l| l.framing.is_none()) {
            return "Framing: none".into();
        }
        format!(
            "Framing: {}, {}, {} percent of the area{}",
            STYLES[self.style.index()].2.to_lowercase(),
            spacing_text(self.spacing),
            percent(self.share()),
            if self.share.is_some() { " (entered)" } else { " (typical)" }
        )
    }

    fn kind_text(&self, layer: &Layer) -> String {
        match layer.framing {
            Some(f) => format!("Framed, {}%", percent(self.layer_share(f))),
            None if layer.insulation => "Insulation".into(),
            None => "Continuous".into(),
        }
    }

    /// Each total with its label. The effective value is always last.
    fn totals(&self, t: &Totals) -> Vec<(&'static str, Option<f64>)> {
        vec![
            ("Nominal insulation", Some(t.nominal)),
            ("Continuous layers", Some(t.continuous)),
            ("Center of cavity", Some(t.cavity)),
            ("Isothermal planes", Some(t.isothermal)),
            ("Parallel path", Some(t.parallel)),
            ("Effective", t.effective),
        ]
    }

    fn assumptions(&self, t: &Totals) -> Vec<String> {
        let mut out = vec![
            "Steady heat flow through a flat wall area above grade. Windows, doors, corners, floor edges, fasteners, soil and air leakage are not included.".to_owned(),
            "Isothermal planes: framing and cavity are combined by area in each framed layer, then the continuous layers are added. Parallel path: each path is followed through the whole wall, then combined by area.".into(),
        ];
        out.push(match t.weights {
            Some((p, i)) => format!(
                "Effective value for steel studs: {} percent parallel path plus {} percent isothermal planes. Web area is steel thickness over stud spacing. This is an approximation, so use tested or modelled values for final design.",
                percent(p),
                percent(i)
            ),
            None => "Effective value: the isothermal planes result, the method used in Canadian housing codes for wood framing.".into(),
        });
        out.push("Framing percentages are typical published values that include studs, plates and lintels. Enter the actual share if you know it.".into());
        out.push("Sources: typical material values from national building code tables and engineering handbooks. Use tested product values where you have them, and long-term (aged) values for foam.".into());
        out.push("Air spaces count as still and enclosed. A vented space insulates less.".into());
        out.push(DISCLAIMER.into());
        out
    }

    fn text(&self, t: &Totals, metric: bool, date: &str) -> String {
        let mut out = format!(
            "WALL INSULATION: {}\nDate: {date}\n{}\n\nLayer\tType\tThickness\tRSI\tR\n",
            self.name,
            self.framing_line()
        );
        for (l, rsi) in self.layers.iter().zip(&t.layers) {
            out += &format!(
                "{}\t{}\t{}\t{rsi:.3}\t{:.2}\n",
                l.name,
                self.kind_text(l),
                thickness_text(l.inches, metric),
                rsi * R_PER_RSI
            );
        }
        out += "\nTotals\tRSI\tR\tU W/(m\u{b2}\u{b7}K)\tU Btu/(h\u{b7}ft\u{b2}\u{b7}\u{b0}F)\n";
        for (name, value) in self.totals(t) {
            out += &match value {
                Some(x) => format!("{name}\t{}\n", total_cells(x).join("\t")),
                None => format!("{name}\tNot available\n"),
            };
        }
        if let Some((target, rsi)) = self.target.zip(t.effective) {
            out += &format!(
                "\nTarget entered: R-{:.1} (RSI {target:.2}). {}\n",
                target * R_PER_RSI,
                difference(rsi, target, metric)
            );
        }
        out += "\nNotes\n";
        for line in self.assumptions(t) {
            out += &format!("- {line}\n");
        }
        out
    }

    fn note(&self, t: &Totals, rsi: f64, date: &str) -> String {
        format!(
            "WALL INSULATION: {}\nEffective R-{:.1} (RSI {rsi:.2}), U {:.3} W/(m\u{b2}\u{b7}K)\nNominal insulation R-{:.1} (RSI {:.2})\n{}\nCalculated {date}. Calculation aid only,\nnot a code compliance finding.",
            self.name,
            rsi * R_PER_RSI,
            1. / rsi,
            t.nominal * R_PER_RSI,
            t.nominal,
            self.framing_line()
        )
    }

    /// The printed and PDF summary, as a private set of layout sheets.
    fn sheets(&self, t: &Totals, metric: bool, date: &str) -> json::Owned {
        let mut page = Pages::new(&self.name, metric);
        page.paragraph(&format!("Wall insulation: {}", self.name), 15., true);
        page.paragraph(&format!("Date: {date}"), 9., false);
        page.paragraph(&self.framing_line(), 9., false);
        page.gap(0.12);
        page.row(["Layer", "Type", "Thickness", "RSI", "R"], true);
        for (l, rsi) in self.layers.iter().zip(&t.layers) {
            page.row(
                [
                    &l.name,
                    &self.kind_text(l),
                    &thickness_text(l.inches, metric),
                    &format!("{rsi:.3}"),
                    &format!("{:.2}", rsi * R_PER_RSI),
                ],
                false,
            );
        }
        page.gap(0.12);
        page.row(["Totals", "RSI", "R", "U W/(m\u{b2}\u{b7}K)", "U Btu/(h\u{b7}ft\u{b2}\u{b7}\u{b0}F)"], true);
        for (name, value) in self.totals(t) {
            let last = name == "Effective";
            match value.map(total_cells) {
                Some([a, b, c, d]) => page.row([name, &a, &b, &c, &d], last),
                None => page.row([name, "Not available", "", "", ""], last),
            }
        }
        if let Some((target, rsi)) = self.target.zip(t.effective) {
            page.paragraph(
                &format!(
                    "Target entered: R-{:.1} (RSI {target:.2}). {}",
                    target * R_PER_RSI,
                    difference(rsi, target, metric)
                ),
                9.,
                false,
            );
        }
        page.gap(0.15);
        for line in self.assumptions(t) {
            page.paragraph(&line, 8., line == DISCLAIMER);
        }
        page.layout
    }
}

fn total_cells(rsi: f64) -> [String; 4] {
    let u = |x: f64| if rsi > 0. { format!("{:.3}", x / rsi) } else { "-".into() };
    [
        format!("{rsi:.2}"),
        format!("{:.1}", rsi * R_PER_RSI),
        u(1.),
        u(1. / R_PER_RSI),
    ]
}

/// Lays text out from the top of a portrait page and adds pages as needed.
struct Pages {
    layout: json::Owned,
    name: CString,
    index: i32,
    y: f64,
    width: f64,
    bottom: f64,
}

const PAGE_MARGIN: f64 = 0.75;

impl Pages {
    fn new(name: &str, metric: bool) -> Self {
        let mut layout = json::Owned::empty_object();
        let mut e = layout.edit();
        let mut d = e.ensure_object(c"defaults");
        d.set_text(c"paper", if metric { c"a4" } else { c"letter" });
        d.set_text(c"orientation", c"portrait");
        d.set_text(c"strip", c"none");
        d.set_flag(c"border", false);
        e.ensure_object(c"titleBlock").set_text(c"project", &c_text(name));
        let mut out = Self {
            layout,
            name: c_text(name),
            index: 0,
            y: PAGE_MARGIN,
            width: 0.,
            bottom: 0.,
        };
        out.add_page();
        out
    }

    fn add_page(&mut self) {
        self.index = append_page(&mut self.layout.edit(), &self.name).unwrap_or(self.index);
        let view = self.layout.view();
        let frame = frame_of(view, view.field(c"sheets").at(self.index));
        self.y = PAGE_MARGIN;
        self.width = frame.w - 2. * PAGE_MARGIN;
        self.bottom = frame.h - PAGE_MARGIN;
    }

    fn put(&mut self, text: &str, x: f64, w: f64, size: f64, bold: bool, right: bool) -> f64 {
        let mut root = self.layout.edit();
        let mut sheet = root.field(c"sheets").into_at(self.index);
        let mut item = sheet.append_entity(c"items", None);
        item.set_text(c"kind", c"text");
        item.set_text(c"text", &c_text(text));
        for (key, n) in [(c"x", PAGE_MARGIN + x), (c"y", self.y), (c"w", w), (c"h", 0.2), (c"fontSize", size)] {
            item.set_number(key, n);
        }
        item.set_flag(c"bold", bold);
        if right {
            item.set_text(c"align", c"right");
        }
        let view = self.layout.view();
        let sheet = view.field(c"sheets").at(self.index);
        let items = sheet.field(c"items");
        sheet_note_height(view, sheet, items.at(items.count() - 1))
    }

    fn drop_last(&mut self) {
        let mut root = self.layout.edit();
        let mut items = root.field(c"sheets").into_at(self.index).into_field(c"items");
        let last = items.view().count() - 1;
        items.remove(last);
    }

    fn paragraph(&mut self, text: &str, size: f64, bold: bool) {
        let mut height = self.put(text, 0., self.width, size, bold, false);
        if self.y + height > self.bottom && self.y > PAGE_MARGIN {
            self.drop_last();
            self.add_page();
            height = self.put(text, 0., self.width, size, bold, false);
        }
        self.y += height + 0.05;
    }

    fn row(&mut self, cells: [&str; 5], bold: bool) {
        const EDGES: [f64; 6] = [0., 0.4, 0.55, 0.69, 0.82, 1.];
        if self.y + 0.4 > self.bottom {
            self.add_page();
        }
        let mut height = 0f64;
        for (i, cell) in cells.into_iter().enumerate().filter(|c| !c.1.is_empty()) {
            let x = EDGES[i] * self.width;
            let w = (EDGES[i + 1] - EDGES[i]) * self.width - 0.08;
            height = height.max(self.put(cell, x, w, 8.5, bold, i > 1));
        }
        self.y += height + 0.03;
    }

    fn gap(&mut self, h: f64) {
        self.y += h;
    }
}

// Layer dialog

struct LayerForm {
    layer: Layer,
    metric: bool,
    steel: bool,
    /// Text as first shown, so untouched fields keep their exact values.
    shown: [String; 4],
}

fn child(w: DialogWindow<'_>, id: i32) -> String {
    let mut buf = [0; 256];
    String::from_utf16_lossy(w.read_child(id, &mut buf).unwrap_or_default())
        .trim()
        .to_owned()
}
fn put(w: DialogWindow<'_>, id: i32, s: &str) {
    w.child_text(id, &wide(s));
}

impl LayerForm {
    fn value_text(&self) -> String {
        match self.layer.value {
            Value::Unknown => String::new(),
            Value::Rsi(r) => trim_number(resistance(r, self.metric), 4),
            Value::K(k) => trim_number(conductivity(k, self.metric), 4),
        }
    }

    unsafe fn fill(&mut self, w: DialogWindow<'_>) {
        let l = &self.layer;
        put(w, 10, &l.name);
        w.select_combo(12, i32::from(l.framing.is_some()));
        let framing = l.framing.unwrap_or(Framing {
            k: if self.steel { STEEL_K } else { WOOD_K },
            share: None,
        });
        w.select_combo(
            14,
            match l.value {
                Value::Unknown => 0,
                Value::Rsi(_) => 1,
                Value::K(_) => 2,
            },
        );
        w.check(16, l.insulation);
        self.shown = [
            thickness_text(l.inches, self.metric),
            self.value_text(),
            trim_number(conductivity(framing.k, self.metric), 4),
            framing.share.map(percent).unwrap_or_default(),
        ];
        // Keep enough digits to state the low resistance of steel.
        if !self.metric && framing.k >= 5. {
            self.shown[2] = trim_number(conductivity(framing.k, false), 6);
        }
        for (id, s) in [13, 15, 18, 19].into_iter().zip(self.shown.clone()) {
            put(w, id, &s);
        }
        self.enable(w);
    }

    fn enable(&self, w: DialogWindow<'_>) {
        let framed = w.combo_index(12) == Some(1);
        w.enable_child(15, w.combo_index(14) != Some(0));
        w.enable_child(18, framed);
        w.enable_child(19, framed);
        put(w, 21, if framed { "Cavity value" } else { "Insulating value" });
    }

    fn read(&self, w: DialogWindow<'_>) -> Result<Layer, (i32, &'static str)> {
        let name = clean_name(&child(w, 10));
        if name.is_empty() {
            return Err((10, "Enter a name for this layer."));
        }
        let framed = w.combo_index(12) == Some(1);
        let text = child(w, 13);
        let inches = if text == self.shown[0] {
            self.layer.inches
        } else {
            thickness(&text, self.metric)
                .ok_or((13, "Enter a thickness from 0 to 10 feet (3048 mm)."))?
        };
        if framed && inches <= 0. {
            return Err((13, "A framed layer needs a thickness."));
        }
        let mode = w.combo_index(14).unwrap_or(0);
        let text = child(w, 15);
        let same_mode = matches!(
            (mode, self.layer.value),
            (0, Value::Unknown) | (1, Value::Rsi(_)) | (2, Value::K(_))
        );
        let value = if mode == 0 || (same_mode && text == self.shown[1]) {
            if mode == 0 { Value::Unknown } else { self.layer.value }
        } else {
            let x = number(&text).ok_or((15, "Enter an insulating value."))?;
            let value = if mode == 1 {
                Value::Rsi(to_rsi(x, self.metric))
            } else {
                Value::K(conductivity(x, self.metric))
            };
            if !value.valid() {
                return Err((15, "This insulating value is out of range."));
            }
            value
        };
        let framing = if framed {
            let old = self.layer.framing;
            let text = child(w, 18);
            let k = if text == self.shown[2] {
                old.map_or(if self.steel { STEEL_K } else { WOOD_K }, |f| f.k)
            } else {
                number(&text)
                    .map(|x| conductivity(x, self.metric))
                    .filter(|k| Value::K(*k).valid())
                    .ok_or((18, "Enter the value of the framing material."))?
            };
            let text = child(w, 19);
            let share = if text.is_empty() {
                None
            } else if text == self.shown[3] {
                old.and_then(|f| f.share)
            } else {
                Some(
                    number(&text)
                        .map(|x| x / 100.)
                        .filter(|x| (0. ..=1.).contains(x))
                        .ok_or((19, "Enter a percentage from 0 to 100, or leave it blank."))?,
                )
            };
            Some(Framing { k, share })
        } else {
            None
        };
        Ok(Layer {
            name,
            inches,
            value,
            insulation: w.checked(16),
            framing,
        })
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, _: i64) -> i64 {
        if !w.is_live() || !matches!(msg, 272 | 273) {
            return 0;
        }
        if msg == 272 {
            for id in [13, 15, 18, 19] {
                w.edit_limit(id, 40);
            }
            w.edit_limit(10, NAME_LIMIT as u16);
            let names: Vec<_> = std::iter::once(wide("Choose a material to fill in..."))
                .chain(MATERIALS.iter().map(|m| wide(m.name)))
                .collect();
            w.combo(11, names.iter().map(Vec::as_slice), 0);
            w.combo(12, [&wide_str!("Continuous")[..], wide_str!("Framed (studs and cavity)")], 0);
            if self.metric {
                w.combo(14, [&wide_str!("Not known yet")[..], wide_str!("RSI of the layer"), wide_str!("Conductivity, W/(m K)")], 0);
                put(w, 22, "Framing conductivity, W/(m K)");
            } else {
                w.combo(14, [&wide_str!("Not known yet")[..], wide_str!("R-value of the layer"), wide_str!("R-value per inch")], 0);
                put(w, 22, "Framing R-value per inch");
            }
            unsafe {
                w.edit_cue(19, wide_str!("Wall setting"));
                self.fill(w);
            }
            w.focus_edit(10, true);
            return 0;
        }
        match ((wp & 65535) as i32, (wp >> 16) as i32) {
            (2, _) => w.end(false),
            (11, 1) => {
                let Some(m) = w
                    .combo_index(11)
                    .and_then(|i| MATERIALS.get((i as usize).checked_sub(1)?))
                else {
                    return 1;
                };
                let framed = w.combo_index(12) == Some(1);
                let inches = thickness(&child(w, 13), self.metric).filter(|_| framed);
                let old = self.layer.framing;
                self.layer = Layer {
                    name: if framed { format!("Framing, {}", m.name) } else { m.name.into() },
                    inches: inches.unwrap_or(m.inches),
                    value: m.value,
                    insulation: m.insulation,
                    framing: framed.then(|| {
                        old.unwrap_or(Framing {
                            k: if self.steel { STEEL_K } else { WOOD_K },
                            share: None,
                        })
                    }),
                };
                unsafe { self.fill(w) };
            }
            (12 | 14, 1) => self.enable(w),
            (1, _) => match self.read(w) {
                Ok(layer) => {
                    self.layer = layer;
                    w.end(true);
                }
                Err((id, message)) => {
                    put(w, 20, message);
                    w.focus_edit(id, true);
                }
            },
            _ => return 0,
        }
        1
    }
}

// Calculator dialog

struct Calculator {
    assembly: Assembly,
    metric: bool,
    /// The wall type these layers came from.
    source: CString,
    selected: usize,
    edited: bool,
    mark: Option<PropertyMark>,
    presets: Vec<Assembly>,
    spacing: Vec<f64>,
}

const TITLE: &str = "Wall Insulation Calculator";
const STALE: &str = "The plan changed while this window was open. Close it and open it again.";

impl Calculator {
    fn new(plan: PlanRef<'_>, mark: Option<PropertyMark>) -> Self {
        let presets = presets();
        Self {
            assembly: presets[3].clone(),
            metric: plan_units(plan) >= MM,
            source: CString::default(),
            selected: 0,
            edited: false,
            mark,
            presets,
            spacing: vec![],
        }
    }

    fn status(&self, w: DialogWindow<'_>, s: &str) {
        put(w, 30, s);
    }

    /// Read back the fields above the list. Bad text leaves a message.
    fn read_header(&mut self, w: DialogWindow<'_>) -> Result<(), &'static str> {
        self.assembly.name = clean_name(&child(w, 11));
        if self.assembly.share.is_some() {
            let shown = child(w, 15);
            if self.assembly.share.map(percent).as_deref() != Some(&shown) {
                let share = number(&shown)
                    .map(|x| x / 100.)
                    .filter(|x| (0. ..=1.).contains(x))
                    .ok_or("Enter a framing percentage from 0 to 100.")?;
                self.assembly.share = Some(share);
            }
        }
        let text = child(w, 28);
        if text.is_empty() {
            self.assembly.target = None;
        } else if self.target_text() != text {
            self.assembly.target = Some(
                number(&text)
                    .map(|x| to_rsi(x, self.metric))
                    .filter(|x| *x > 0. && *x <= 200.)
                    .ok_or("Enter a target above zero, or leave it blank.")?,
            );
        }
        Ok(())
    }

    fn target_text(&self) -> String {
        self.assembly
            .target
            .map(|t| trim_number(resistance(t, self.metric), 3))
            .unwrap_or_default()
    }

    fn header(&mut self, w: DialogWindow<'_>) {
        put(w, 11, &self.assembly.name);
        w.select_combo(13, self.assembly.style.index() as i32);
        self.spacing = SPACINGS.to_vec();
        let at = self.assembly.spacing;
        if !SPACINGS.iter().any(|s| (s - at).abs() < 1e-6) {
            self.spacing.push(at);
        }
        let names: Vec<_> = self.spacing.iter().map(|&s| wide(&spacing_text(s))).collect();
        let index = self.spacing.iter().position(|s| (s - at).abs() < 1e-6);
        w.combo(14, names.iter().map(Vec::as_slice), index.unwrap_or(0) as i32);
        w.check(16, self.assembly.share.is_some());
        w.enable_child(15, self.assembly.share.is_some());
        put(w, 15, &percent(self.assembly.share()));
        w.select_combo(17, i32::from(self.metric));
        put(w, 28, &self.target_text());
        put(w, 38, if self.metric { "Your target RSI" } else { "Your target R" });
    }

    fn rows(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let a = &self.assembly;
        self.selected = self.selected.min(a.layers.len().saturating_sub(1));
        let Some(refresh) = list.refill() else { return };
        for (i, l) in a.layers.iter().enumerate() {
            let rsi = l.value.rsi(l.inches).map(|fill| match l.framing {
                Some(f) => blend(a.layer_share(f), l.inches * METRE / f.k, fill),
                None => fill,
            });
            let cells = [
                l.name.clone(),
                a.kind_text(l),
                thickness_text(l.inches, self.metric),
                rsi.map_or("Needs a value".into(), |r| format!("{r:.3}")),
                rsi.map_or("Needs a value".into(), |r| format!("{:.2}", r * R_PER_RSI)),
            ]
            .map(|s| wide(&s));
            list.insert([&cells[0], &cells[1], &cells[2], &cells[3], &cells[4]], i as i64);
        }
        std::mem::drop(refresh);
        if !a.layers.is_empty() {
            list.select(self.selected as i32);
        }
        self.totals(w);
    }

    fn totals(&self, w: DialogWindow<'_>) {
        let a = &self.assembly;
        let result = a.calculate();
        let mut columns: [String; 4] = [
            String::new(),
            "RSI".into(),
            "R".into(),
            if self.metric {
                "U W/(m\u{b2}\u{b7}K)".into()
            } else {
                "U Btu/(h\u{b7}ft\u{b2}\u{b7}\u{b0}F)".into()
            },
        ];
        // Each row holds U in both systems after RSI and R.
        let pick = [0, 1, if self.metric { 2 } else { 3 }];
        if let Ok(t) = &result {
            for (name, value) in a.totals(t) {
                let cells = value.map(total_cells);
                columns[0] += &format!("\n{name}");
                for i in 0..3 {
                    columns[i + 1] += "\n";
                    columns[i + 1] += cells.as_ref().map_or("-", |c| &c[pick[i]]);
                }
            }
        }
        for (id, s) in (24..28).zip(&columns) {
            put(w, id, s);
        }
        let effective = result.as_ref().ok().and_then(|t| t.effective);
        put(
            w,
            29,
            &effective
                .zip(a.target)
                .map(|(rsi, target)| difference(rsi, target, self.metric))
                .unwrap_or_default(),
        );
        self.status(
            w,
            &match &result {
                Ok(t) if t.effective.is_none() => {
                    "The steel stud method covers one framed layer. Model this wall with other software.".into()
                }
                Ok(t) if t.weights.is_some() => {
                    "Steel studs: approximate weighted result. Confirm it with tested values.".into()
                }
                Ok(_) => String::new(),
                Err(Problem::Invalid(s)) => s.clone(),
                Err(Problem::Missing(rows)) => format!(
                    "Needs a value: {}. Select it and choose Edit.",
                    rows.iter()
                        .map(|&i| a.layers[i].name.as_str())
                        .collect::<Vec<_>>()
                        .join("; ")
                ),
            },
        );
        for id in [34, 35, 36, 37] {
            w.enable_child(id, result.is_ok());
        }
        w.enable_child(37, effective.is_some());
        w.enable_child(33, effective.is_some());
        let n = a.layers.len();
        w.enable_child(18, n < LAYER_LIMIT);
        w.enable_child(19, n > 0);
        w.enable_child(20, n > 1);
        w.enable_child(21, self.selected > 0);
        w.enable_child(22, self.selected + 1 < n);
    }

    fn load(&mut self, w: DialogWindow<'_>, list: ReportList<'_>, a: Assembly, source: &CStr) {
        let target = self.assembly.target;
        self.assembly = a;
        self.assembly.target = self.assembly.target.or(target);
        self.source = source.to_owned();
        self.edited = false;
        // Start on the first layer that still needs a value.
        self.selected = match self.assembly.calculate() {
            Err(Problem::Missing(rows)) => rows[0],
            _ => 0,
        };
        self.header(w);
        self.rows(w, list);
    }

    /// Publish one undo step, then track the plan from its new state.
    unsafe fn publish(
        &mut self,
        w: DialogWindow<'_>,
        name: &CStr,
        edit: impl FnOnce(PlanEdit<'_>) -> Result<(), &'static str>,
    ) -> bool {
        if !self.mark.as_ref().is_some_and(|m| unsafe { m.current() }) {
            self.status(w, STALE);
            return false;
        }
        // SAFETY: no view of the plan is held. The mark matched just now.
        if let Err(message) = edit(unsafe { PlanEdit::from_raw(plan()) }) {
            self.status(w, message);
            return false;
        }
        app().action.set(fixed_text(name));
        unsafe {
            changed(true);
            self.mark = PropertyMark::capture();
        }
        w.is_live()
    }

    unsafe fn confirm(&self, w: DialogWindow<'_>, text: &str) -> bool {
        let answer = unsafe {
            native_prompt(
                w.handle,
                wide(text).as_mut_ptr(),
                wide(TITLE).as_mut_ptr(),
                4 | 32 | 256,
            )
        };
        answer == 6 && w.is_live()
    }

    unsafe fn save(&mut self, w: DialogWindow<'_>) {
        let a = self.assembly.clone();
        let old = saved_index(unsafe { PlanRef::from_raw(plan()) }, &a.name).is_some();
        if old
            && !a.name.is_empty()
            && !unsafe { self.confirm(w, "Replace the saved assembly with the same name?") }
        {
            return;
        }
        if unsafe { self.publish(w, c"Save Insulation Assembly", |p| save_assembly(p, &a)) } {
            self.edited = false;
            self.status(w, "Saved in this plan.");
        }
    }

    unsafe fn open_saved(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let rows: Vec<_> = saved_rows(unsafe { PlanRef::from_raw(plan()) })
            .children()
            .enumerate()
            .take(SAVED_LIMIT as usize)
            .map(|(i, r)| {
                let hint = match Assembly::read(r).map(|a| a.calculate()) {
                    Some(Ok(Totals { effective: Some(rsi), .. })) => {
                        format!("Effective R-{:.1} (RSI {rsi:.2})", rsi * R_PER_RSI)
                    }
                    Some(_) => "Needs more information.".into(),
                    None => "Cannot be read.".into(),
                };
                ListChoice::new(r.text(c"name"), &c_text(&hint), i as i32, true)
            })
            .collect();
        if rows.is_empty() {
            self.status(w, "This plan has no saved assemblies yet.");
            return;
        }
        let (index, button) = unsafe {
            ChoicePrompt::new(wide_str!("Saved Assemblies"), rows, 0, wide_str!("Open"))
                .show_actions(w.handle, Some([wide_str!("Delete"), wide_str!("Copy")]))
        };
        if index < 0 || !w.is_live() {
            return;
        }
        if !self.mark.as_ref().is_some_and(|m| unsafe { m.current() }) {
            self.status(w, STALE);
            return;
        }
        if button == ChoiceButton::Left {
            if unsafe { self.confirm(w, "Delete this saved assembly from the plan?") }
                && unsafe {
                    self.publish(w, c"Delete Insulation Assembly", |mut p| {
                        let mut settings = p.field(c"settings");
                        settings.field(SAVED).remove(index);
                        if settings.view().field(SAVED).count() == 0 {
                            settings.unset(SAVED);
                        }
                        Ok(())
                    })
                }
            {
                self.status(w, "Deleted from this plan.");
            }
            return;
        }
        let found = Assembly::read(saved_rows(unsafe { PlanRef::from_raw(plan()) }).at(index));
        let Some(mut a) = found else {
            self.status(w, "This assembly cannot be read. Delete it and save it again.");
            return;
        };
        let copy = button == ChoiceButton::Right;
        if copy {
            a.name = clean_name(&format!("{} copy", a.name));
        }
        // The saved target replaces the one on screen, even when blank.
        self.assembly.target = None;
        self.load(w, list, a, c"");
        self.edited = copy;
    }

    unsafe fn from_wall(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let (rows, ids, selected) = {
            let p = unsafe { PlanRef::from_raw(plan()) };
            let wall = p.field(c"walls").resolve_child(app().sel.get());
            let types = p.field(c"wallTypes");
            let mut rows = Vec::new();
            let mut ids: Vec<CString> = Vec::new();
            let mut add = |t: PlanRef<'_>, hint: &str| {
                if !t.is_null() && ids.len() < MAX_WALL_TYPES as usize + 2 {
                    rows.push(ListChoice::new(
                        t.text(c"name"),
                        &c_text(hint),
                        ids.len() as i32,
                        true,
                    ));
                    ids.push(t.id().to_owned());
                }
            };
            add(types.find_id(wall.text(c"typeId")), "Selected wall");
            add(
                types.find_id(wall.field(c"pony").text(c"lowerTypeId")),
                "Selected wall, lower part",
            );
            let selected = !wall.is_null();
            for t in types.children() {
                add(t, "Wall type in this plan");
            }
            (rows, ids, selected)
        };
        if rows.is_empty() {
            self.status(w, "This plan has no wall types.");
            return;
        }
        let index = unsafe {
            ChoicePrompt::new(wide_str!("Use Wall Layers"), rows, 0, wide_str!("Use Layers"))
                .show(w.handle)
        };
        let Some(id) = usize::try_from(index).ok().and_then(|i| ids.get(i)) else {
            return;
        };
        if !w.is_live() {
            return;
        }
        if !self.mark.as_ref().is_some_and(|m| unsafe { m.current() }) {
            self.status(w, STALE);
            return;
        }
        let read = from_wall_type(
            unsafe { PlanRef::from_raw(plan()) }
                .field(c"wallTypes")
                .find_id(id),
        );
        match read {
            Ok(a) => {
                let complete = a.calculate().is_ok();
                self.load(w, list, a, id);
                if complete {
                    self.status(
                        w,
                        if selected {
                            "Layers filled in. Check each value."
                        } else {
                            "Layers filled in. Select a wall first to find its type faster."
                        },
                    );
                }
            }
            Err(message) => self.status(w, message),
        }
    }

    unsafe fn attach(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let Some(rsi) = self.assembly.calculate().ok().and_then(|t| t.effective) else {
            return;
        };
        let (rows, start) = {
            let types = unsafe { PlanRef::from_raw(plan()) }.field(c"wallTypes");
            let rows: Vec<_> = types
                .children()
                .take(MAX_WALL_TYPES as usize)
                .enumerate()
                .map(|(i, t)| {
                    let hint = attached_summary(t).unwrap_or_else(|| c"No result yet".to_owned());
                    ListChoice::new(t.text(c"name"), &hint, i as i32, true)
                })
                .collect();
            (rows, types.id_index(&self.source).unwrap_or(0))
        };
        if rows.is_empty() {
            self.status(w, "This plan has no wall types.");
            return;
        }
        let (index, button) = unsafe {
            ChoicePrompt::new(
                wide_str!("Attach Result to Wall Type"),
                rows,
                start,
                wide_str!("Attach"),
            )
            .show_actions(w.handle, Some([wide_str!("Remove"), wide_str!("Open")]))
        };
        if index < 0 || !w.is_live() {
            return;
        }
        if !self.mark.as_ref().is_some_and(|m| unsafe { m.current() }) {
            self.status(w, STALE);
            return;
        }
        let kind = unsafe { PlanRef::from_raw(plan()) }.field(c"wallTypes").at(index);
        if button != ChoiceButton::Primary && !kind.has(RESULT) {
            self.status(w, "This wall type has no result yet.");
            return;
        }
        match button {
            ChoiceButton::Right => {
                let id = kind.id().to_owned();
                match Assembly::read(kind.field(RESULT)) {
                    Some(a) => self.load(w, list, a, &id),
                    None => self.status(w, "This result cannot be read. Attach a new one."),
                }
            }
            ChoiceButton::Left => {
                if unsafe {
                    self.publish(w, c"Remove Insulation Result", |mut p| {
                        p.field(c"wallTypes").at(index).unset(RESULT);
                        Ok(())
                    })
                } {
                    self.status(w, "Result removed from the wall type.");
                }
            }
            ChoiceButton::Primary => {
                let a = self.assembly.clone();
                if unsafe {
                    self.publish(w, c"Attach Insulation Result", |mut p| {
                        let mut types = p.field(c"wallTypes");
                        attach_result(&mut types.at(index), &a, rsi, &today());
                        Ok(())
                    })
                } {
                    self.status(w, "Attached. The result also shows in the wall's properties.");
                }
            }
        }
    }

    unsafe fn output(&mut self, w: DialogWindow<'_>, id: i32) {
        let Ok(t) = self.assembly.calculate() else { return };
        let a = &self.assembly;
        let date = today();
        if id == 34 {
            let text = c_text(&a.text(&t, self.metric, &date).replace('\n', "\r\n"));
            let ok = unsafe { copy_text(w.handle, text.as_ptr().cast_mut()) };
            self.status(w, if ok { "Copied." } else { "Could not copy the summary." });
            return;
        }
        if id == 37 {
            let Some(rsi) = t.effective else { return };
            if app().view.get() != PLAN_VIEW || !workspace_active().is_null() {
                self.status(w, "Switch to plan view first.");
                return;
            }
            let text = c_text(&a.note(&t, rsi, &date));
            if unsafe {
                self.publish(w, c"Add Insulation Note", |mut p| {
                    let lib = PlanRef::from_raw(scene_library().data);
                    let style = text_style(lib, p.view(), PlanRef::empty()).id().to_owned();
                    let level = p.view().field(c"levels").at(app().level.get()).id().to_owned();
                    let mut note = p.append_entity(c"annotations", Some(&level));
                    if note.view().is_null() {
                        return Err("Could not add the note.");
                    }
                    note.set_text(c"kind", c"text");
                    note.set_text(c"align", c"left");
                    note.set_number(c"size", 6.);
                    if !style.is_empty() {
                        note.set_text(c"style", &style);
                    }
                    note.set_point(c"at", app().center.get());
                    note.set_text(c"text", &text);
                    let row = note.as_mut_ptr();
                    select_one(row);
                    Ok(())
                })
            } {
                self.status(w, "Note added in the middle of the plan.");
            }
            return;
        }
        let layout = a.sheets(&t, self.metric, &date);
        let order: Vec<_> = (0..layout.view().field(c"sheets").count()).collect();
        let style = SheetStyle::default();
        if id == 35 {
            let ok = unsafe { print_sheets(w.handle, layout.view(), &order, false, style) };
            if !ok && w.is_live() {
                self.status(w, "Could not print the summary.");
            }
            return;
        }
        let mut name: String = a
            .name
            .chars()
            .map(|c| if "\\/:*?\"<>|".contains(c) { ' ' } else { c })
            .collect();
        name = name.trim().to_owned();
        if name.is_empty() {
            name = "Wall insulation".into();
        }
        let file: Vec<u16> = format!("{name}.pdf").encode_utf16().collect();
        let Some(path) =
            (unsafe { choose_file(&file, true, "pdf", "PDF documents (*.pdf)\0*.pdf\0") })
        else {
            return;
        };
        let ok = StagedFile::create(&path).is_some_and(|out| {
            out.write_with(|f| unsafe { pdf_pages(f, layout.view(), &order, style) })
        });
        if w.is_live() {
            self.status(w, if ok { "PDF saved." } else { "Could not save the PDF." });
        }
    }

    unsafe fn edit_layer(&mut self, w: DialogWindow<'_>, list: ReportList<'_>, add: bool) {
        let steel = self.assembly.style == Style::Steel;
        let layer = if add {
            Layer {
                name: String::new(),
                inches: 1.,
                value: Value::Unknown,
                insulation: false,
                framing: None,
            }
        } else {
            let Some(l) = self.assembly.layers.get(self.selected) else { return };
            l.clone()
        };
        let form = LayerForm {
            layer,
            metric: self.metric,
            steel,
            shown: Default::default(),
        };
        let (ok, form) = unsafe { run_form(w.handle, 252, form, LayerForm::dispatch) };
        if ok != 1 || !w.is_live() {
            return;
        }
        if add {
            self.selected = (self.selected + 1).min(self.assembly.layers.len());
            self.assembly.layers.insert(self.selected, form.layer);
        } else {
            self.assembly.layers[self.selected] = form.layer;
        }
        self.edited = true;
        self.rows(w, list);
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() || !matches!(msg, 272 | 273 | 78) {
            return 0;
        }
        // SAFETY: a standard list view in resource 251.
        let Some(list) = (unsafe { ReportList::attach(w, 10) }) else {
            return 0;
        };
        if msg == 272 {
            w.edit_limit(11, NAME_LIMIT as u16);
            w.edit_limit(15, 12);
            w.edit_limit(28, 12);
            list.configure();
            list.fixed_columns(
                [
                    wide_str!("Layer (outside to inside)"),
                    wide_str!("Type"),
                    wide_str!("Thickness"),
                    wide_str!("RSI"),
                    wide_str!("R"),
                ],
                [174, 74, 54, 58, 58],
                &[2, 3, 4],
            );
            let names: Vec<_> = std::iter::once(wide("Choose a common wall..."))
                .chain(self.presets.iter().map(|p| wide(&p.name)))
                .collect();
            w.combo(12, names.iter().map(Vec::as_slice), 0);
            let styles = STYLES.map(|s| wide(s.2));
            w.combo(13, styles.iter().map(Vec::as_slice), 0);
            w.combo(17, [&wide_str!("Imperial")[..], wide_str!("Metric")], 0);
            self.header(w);
            self.rows(w, list);
            return 1;
        }
        if msg == 78 {
            if wp != 10 {
                return 0;
            }
            // SAFETY: Windows is dispatching this notification.
            match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => {
                    if let Some(i) = list.selected() {
                        if self.selected != i as usize {
                            self.selected = i as usize;
                            self.totals(w);
                        }
                    }
                }
                Some(ReportEvent::Return | ReportEvent::Click { twice: true, .. }) => unsafe {
                    self.edit_layer(w, list, false)
                },
                _ => return 0,
            }
            return 1;
        }
        let (id, event) = ((wp & 65535) as i32, (wp >> 16) as i32);
        if id == 2 {
            let close = !self.edited
                || unsafe { self.confirm(w, "Close without saving this assembly in the plan?") };
            if close && w.is_live() {
                w.end(false);
            }
            return 1;
        }
        let used = match (id, event) {
            (11 | 15 | 28, 768) => true,
            (12 | 13 | 14 | 17, 1) => true,
            (16 | 18..=23 | 31..=37, 0) => true,
            (1, _) => true,
            _ => false,
        };
        if !used {
            return 0;
        }
        // Loading replaces every field, so unfinished text does not matter.
        let header = self.read_header(w);
        let loads = matches!(id, 12 | 23 | 32);
        if let Err(message) = header {
            if !loads && id != 16 {
                if matches!(id, 15 | 28) {
                    // Half-typed numbers must not leave an old result.
                    for id in [24, 25, 26, 27, 29] {
                        put(w, id, "");
                    }
                    for id in 33..38 {
                        w.enable_child(id, false);
                    }
                }
                self.status(w, message);
                return 1;
            }
        }
        match id {
            11 => self.edited = true,
            15 => {
                self.edited = true;
                self.rows(w, list);
            }
            28 => self.totals(w),
            12 => {
                let choice = w.combo_index(12).unwrap_or(0) as usize;
                let Some(a) = choice.checked_sub(1).and_then(|i| self.presets.get(i)) else {
                    return 1;
                };
                if self.edited
                    && !unsafe { self.confirm(w, "Replace the layers you have edited?") }
                {
                    w.select_combo(12, 0);
                    return 1;
                }
                let a = a.clone();
                self.load(w, list, a, c"");
            }
            13 | 14 | 16 => {
                let a = &mut self.assembly;
                if id == 13 {
                    let i = w.combo_index(13).unwrap_or(0) as usize;
                    a.set_style(STYLES[i.min(3)].0);
                } else if id == 14 {
                    let i = w.combo_index(14).unwrap_or(0) as usize;
                    a.spacing = self.spacing.get(i).copied().unwrap_or(16.);
                } else {
                    a.share = w.checked(16).then(|| a.style.share(a.spacing));
                }
                self.edited = true;
                self.header(w);
                self.rows(w, list);
            }
            17 => {
                self.metric = w.combo_index(17) == Some(1);
                self.header(w);
                self.rows(w, list);
            }
            18 | 19 => unsafe { self.edit_layer(w, list, id == 18) },
            20 => {
                if self.assembly.layers.len() > 1 {
                    self.assembly.layers.remove(self.selected);
                    self.edited = true;
                    self.rows(w, list);
                }
            }
            21 | 22 => {
                let to = if id == 21 {
                    self.selected.checked_sub(1)
                } else {
                    Some(self.selected + 1).filter(|&i| i < self.assembly.layers.len())
                };
                if let Some(to) = to {
                    self.assembly.layers.swap(self.selected, to);
                    self.selected = to;
                    self.edited = true;
                    self.rows(w, list);
                }
            }
            23 | 32 => {
                if self.edited
                    && id == 23
                    && !unsafe { self.confirm(w, "Replace the layers you have edited?") }
                {
                    return 1;
                }
                unsafe {
                    if id == 23 {
                        self.from_wall(w, list);
                    } else {
                        self.open_saved(w, list);
                    }
                }
            }
            31 => unsafe { self.save(w) },
            33 => unsafe { self.attach(w, list) },
            34..=37 => unsafe { self.output(w, id) },
            _ => self.rows(w, list),
        }
        1
    }
}

pub(crate) unsafe fn show() {
    if !on_editor_thread() || visiting_specs() || plan().is_null() {
        return;
    }
    let _guard = EditorGuard::enter();
    // SAFETY: the form owns everything it shows. The mark only compares.
    let state = unsafe { Calculator::new(PlanRef::from_raw(plan()), PropertyMark::capture()) };
    unsafe { run_form(app().main.get(), 251, state, Calculator::dispatch) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, tolerance: f64) {
        assert!((a - b).abs() <= tolerance, "{a} is not {b}");
    }
    fn library() -> json::Owned {
        json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap()
    }
    fn sample_plan() -> json::Owned {
        let library = library();
        library
            .view()
            .field(c"templates")
            .at(0)
            .field(c"plan")
            .duplicate()
            .unwrap()
    }
    fn row(name: &str, inches: f64, value: Value) -> Layer {
        Layer { name: name.into(), inches, value, insulation: false, framing: None }
    }
    /// Continuous RSI 1, then one inch with framing RSI 1 and cavity RSI 3.
    fn simple(share: f64) -> Assembly {
        Assembly {
            name: "Simple".into(),
            style: Style::Typical,
            spacing: 16.,
            share: Some(share),
            target: None,
            layers: vec![
                row("Solid", 0., Value::Rsi(1.)),
                Layer {
                    framing: Some(Framing { k: METRE, share: None }),
                    insulation: true,
                    ..row("Framed", 1., Value::Rsi(3.))
                },
            ],
        }
    }

    #[test]
    fn hand_calculated_walls() {
        // Isothermal: 1 + 1/(0.25/1 + 0.75/3). Parallel: 1/(0.25/2 + 0.75/4).
        let t = simple(0.25).calculate().unwrap();
        near(t.isothermal, 3., 1e-12);
        near(t.parallel, 3.2, 1e-12);
        assert_eq!(t.effective, Some(t.isothermal));
        assert_eq!((t.nominal, t.continuous, t.cavity), (3., 1., 4.));
        // Two framed layers cross at random: four paths.
        let mut a = simple(0.5);
        a.layers.push(a.layers[1].clone());
        let t = a.calculate().unwrap();
        near(t.isothermal, 1. + 1.5 + 1.5, 1e-12);
        near(t.parallel, 1. / (0.25 / 3. + 0.5 / 5. + 0.25 / 7.), 1e-12);
        // 2x6 at 24 in: 0.03 + 0.11 + 0.108946 + 2.667780 + 0.077439 + 0.12.
        let a = presets().into_iter().find(|a| a.name == "2x6 wall, R-22, 24 in").unwrap();
        let t = a.calculate().unwrap();
        near(t.isothermal, 3.114165, 2e-5);
        near(t.nominal * R_PER_RSI, 22., 1e-9);
    }

    #[test]
    fn limits_and_bad_numbers() {
        let t = simple(0.).calculate().unwrap();
        assert_eq!((t.isothermal, t.parallel), (4., 4.));
        let t = simple(1.).calculate().unwrap();
        assert_eq!((t.isothermal, t.parallel, t.nominal), (2., 2., 0.));
        // Solid framing never needs the cavity value, and other shares do.
        let mut a = simple(1.);
        a.layers[1].value = Value::Unknown;
        near(a.calculate().unwrap().isothermal, 2., 1e-12);
        a.share = Some(0.99);
        assert_eq!(a.calculate(), Err(Problem::Missing(vec![1])));
        // An empty cavity still conducts through no resistance at all.
        a.layers[1].value = Value::Rsi(0.);
        near(a.calculate().unwrap().isothermal, 1., 1e-12);
        let invalid = |edit: &dyn Fn(&mut Assembly)| {
            let mut a = simple(0.25);
            edit(&mut a);
            assert!(matches!(a.calculate(), Err(Problem::Invalid(_))));
        };
        for x in [f64::NAN, f64::INFINITY, -0.01, 1.01] {
            invalid(&|a| a.share = Some(x));
            invalid(&|a| a.layers[1].framing.as_mut().unwrap().share = Some(x));
        }
        for x in [f64::NAN, f64::INFINITY, -1.] {
            invalid(&|a| a.layers[0].value = Value::Rsi(x));
            invalid(&|a| a.layers[0].value = Value::K(x));
            invalid(&|a| a.layers[0].inches = x);
            invalid(&|a| a.spacing = x);
        }
        invalid(&|a| a.layers[0].value = Value::K(0.));
        invalid(&|a| a.layers[1].inches = 0.);
        invalid(&|a| a.layers[0].inches = 121.);
        invalid(&|a| a.layers.clear());
        invalid(&|a| a.layers = vec![a.layers[0].clone(); LAYER_LIMIT + 1]);
        invalid(&|a| a.layers = vec![a.layers[1].clone(); FRAMED_LIMIT + 1]);
        invalid(&|a| a.layers = vec![row("Wrap", 0., Value::Rsi(0.))]);
        // Zero thickness is fine for a membrane.
        assert_eq!(Value::K(1.).rsi(0.), Some(0.));
        assert_eq!(number("NaN"), None);
        assert_eq!(number("inf"), None);
    }

    #[test]
    fn steel_studs_use_the_weighted_method() {
        let mut a = simple(0.25);
        a.set_style(Style::Steel);
        // A layer of wood cannot take the steel method, or the reverse.
        assert!(matches!(a.calculate(), Err(Problem::Invalid(_))));
        a.layers[1].framing.as_mut().unwrap().k = STEEL_K;
        let t = a.calculate().unwrap();
        assert_eq!(t.weights, Some((0.33, 0.67)));
        near(t.effective.unwrap(), 0.33 * t.parallel + 0.67 * t.isothermal, 1e-12);
        a.layers[0].insulation = true;
        assert_eq!(a.calculate().unwrap().weights, Some((0.4, 0.6)));
        a.spacing = 24.;
        assert_eq!(a.calculate().unwrap().weights, Some((0.5, 0.5)));
        a.layers.push(a.layers[1].clone());
        assert_eq!(a.calculate().unwrap().effective, None);
        a.style = Style::Typical;
        assert!(matches!(a.calculate(), Err(Problem::Invalid(_))));
        // Changing the framing type swaps the usual material both ways.
        let mut b = presets().remove(0);
        let wood = b.clone();
        b.set_style(Style::Steel);
        assert_ne!(b, wood);
        b.set_style(Style::Typical);
        assert_eq!(b, wood);
    }

    #[test]
    fn framing_shares_follow_the_spacing() {
        for (style, want) in [
            (Style::Typical, [0.245, 0.23, 0.215, 0.20]),
            (Style::Advanced, [0.205, 0.19, 0.175, 0.16]),
            (Style::Interior, [0.175, 0.16, 0.145, 0.13]),
        ] {
            for (x, want) in SPACINGS.into_iter().zip(want) {
                near(style.share(x), want, 1e-12);
            }
        }
        near(Style::Typical.share(14.), 0.2375, 1e-12);
        assert_eq!(Style::Typical.share(8.), 0.245);
        assert_eq!(Style::Typical.share(48.), 0.20);
        near(Style::Steel.share(16.), 0.002875, 1e-12);
    }

    #[test]
    fn presets_are_complete_and_ordered() {
        let all = presets();
        assert!(all.len() >= 18);
        let mut names: Vec<_> = all.iter().map(|a| a.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
        for a in &all {
            let t = a.calculate().unwrap_or_else(|e| panic!("{}: {e:?}", a.name));
            let e = t.effective.unwrap();
            assert!(e > 0.5 && e < 12., "{} {e}", a.name);
            assert!(t.parallel >= t.isothermal - 1e-12);
            assert!(t.cavity >= t.parallel - 1e-12);
            assert_eq!(a.layers[0].name, FILM_OUT);
            assert_eq!(a.layers.last().unwrap().name, FILM_IN);
            let copy = Assembly::read(a.write().view()).unwrap();
            assert_eq!(&copy, a);
        }
        for m in MATERIALS {
            assert!(m.value.valid() && m.value.rsi(m.inches).is_some());
        }
    }

    #[test]
    fn units_convert_both_ways() {
        near(resistance(1., false), 5.678263, 1e-12);
        near(to_rsi(resistance(3.5, false), false), 3.5, 1e-12);
        // R per inch and conductivity are reciprocal: R-5 per inch.
        near(conductivity(5., false), 0.0288456, 1e-6);
        near(conductivity(conductivity(5., false), false), 5., 1e-12);
        assert_eq!(conductivity(0.04, true), 0.04);
        near(Value::K(conductivity(5., false)).rsi(2.).unwrap() * R_PER_RSI, 10., 1e-9);
        assert_eq!(number(" R-22 "), Some(22.));
        assert_eq!(number("23 %"), Some(23.));
        near(thickness("140", true).unwrap(), 5.511811, 1e-6);
        assert_eq!(thickness("5 1/2", false), Some(5.5));
        assert_eq!(thickness("-1", false), None);
        assert_eq!(thickness_text(5.5, true), "139.7 mm");
        assert_eq!(spacing_text(19.2), "19.2 in (488 mm)");
        assert_eq!(difference(3., 3., true), "Same as your target.");
        assert_eq!(difference(3.5, 3., true), "RSI 0.5 above your target.");
        assert_eq!(difference(2., 3., false), "R-5.7 below your target.");
        // U in both systems comes from the same resistance.
        assert_eq!(total_cells(2.), ["2.00", "11.4", "0.500", "0.088"]);
    }

    #[test]
    fn wall_types_fill_in_without_guessing() {
        let plan = sample_plan();
        let types = plan.view().field(c"wallTypes");
        let a = from_wall_type(types.find_id(c"siding-6")).unwrap();
        // The siding material and the batt are not stated in the plan.
        assert_eq!(a.calculate(), Err(Problem::Missing(vec![1, 3])));
        assert_eq!((a.layers.len(), a.spacing, a.style), (6, 16., Style::Typical));
        let a = from_wall_type(types.find_id(c"interior-4")).unwrap();
        let t = a.calculate().unwrap();
        assert_eq!(a.layers[0].name, FILM_IN);
        assert_eq!(t.nominal, 0.);
        for kind in types.children() {
            let a = from_wall_type(kind).unwrap();
            for (l, row) in a.layers[1..].iter().zip(kind.field(c"layers").children()) {
                assert_eq!(l.inches, row.num(c"thickness"));
            }
        }
        let read = |layers: &str| {
            let text = format!(r#"{{"name":"T","layers":[{layers}]}}"#);
            let kind = json::Owned::from_bytes(text.as_bytes()).unwrap();
            from_wall_type(kind.view())
        };
        let a = read(
            r#"{"name":"Concrete","thickness":8,"material":"concrete"},
               {"name":"XPS","thickness":1,"material":"rigid-foam"},
               {"name":"Mystery foam","thickness":1,"material":"rigid-foam"},
               {"name":"2x4 studs, R-14","thickness":3.5,"material":"lumber-spf","role":"framing","spacing":24}"#,
        )
        .unwrap();
        assert_eq!((a.style, a.spacing), (Style::Interior, 24.));
        assert_eq!(a.calculate(), Err(Problem::Missing(vec![3])));
        near(a.layers[4].value.rsi(3.5).unwrap() * R_PER_RSI, 14., 1e-9);
        assert!(a.layers[2].insulation && a.layers[4].insulation);
        let a = read(
            r#"{"name":"Steel studs","thickness":3.625,"role":"framing","spacing":16}"#,
        )
        .unwrap();
        assert!(a.style == Style::Steel && a.calculate().is_ok());
        assert!(read("").is_err());
        let one = r#"{"name":"A","thickness":1}"#;
        assert!(read(&vec![one; 23].join(",")).is_err());
        assert!(read(r#"{"name":"A","thickness":500}"#).is_err());
        assert_eq!(labelled_r("Batt R21 kraft"), Some(21.));
        assert_eq!(labelled_r("Exterior 6"), None);
    }

    #[test]
    fn saved_assemblies_are_bounded_and_survive_a_file() {
        let mut plan = sample_plan();
        let mut a = simple(0.25);
        a.target = Some(4.);
        a.layers[1].framing.as_mut().unwrap().share = Some(0.3);
        a.layers.push(row("Unknown board", 0.5, Value::Unknown));
        save_assembly(plan.edit(), &a).unwrap();
        a.name = "SIMPLE".into();
        save_assembly(plan.edit(), &a).unwrap();
        let bytes = plan.view().encode_bounded(1 << 24).unwrap();
        let mut plan = json::Owned::from_bytes(bytes.as_bytes()).unwrap();
        assert_eq!(saved_rows(plan.view()).count(), 1);
        assert_eq!(Assembly::read(saved_rows(plan.view()).at(0)).unwrap(), a);
        for i in 1..SAVED_LIMIT {
            a.name = format!("Wall {i}");
            save_assembly(plan.edit(), &a).unwrap();
        }
        a.name = "One more".into();
        assert!(save_assembly(plan.edit(), &a).is_err());
        a.name = "Wall 3".into();
        save_assembly(plan.edit(), &a).unwrap();
        a.name.clear();
        assert!(save_assembly(plan.edit(), &a).is_err());
        a.name = "Wall 3".into();
        a.spacing = f64::NAN;
        assert!(save_assembly(plan.edit(), &a).is_err());
        for bad in [
            r#"{"name":"A"}"#,
            r#"{"name":"A","layers":[]}"#,
            r#"{"name":"A","layers":[{"name":"B","thickness":-1,"rsi":1}]}"#,
            r#"{"name":"A","layers":[{"name":"B","thickness":1,"k":0}]}"#,
            r#"{"name":"A","share":4,"layers":[{"name":"B","thickness":1,"rsi":1}]}"#,
            r#"{"name":"A","layers":[{"name":"B","thickness":1,"rsi":"x"}]}"#,
        ] {
            let row = json::Owned::from_bytes(bad.as_bytes()).unwrap();
            assert!(Assembly::read(row.view()).is_none(), "{bad}");
        }
    }

    #[test]
    fn attached_results_notice_changed_layers() {
        let mut plan = sample_plan();
        let a = simple(0.25);
        let mut root = plan.edit();
        let mut types = root.field(c"wallTypes");
        let mut kind = types.at(0);
        assert_eq!(attached_summary(kind.view()), None);
        attach_result(&mut kind, &a, 3., "2026-01-02");
        let line = attached_summary(kind.view()).unwrap();
        assert_eq!(line.as_c_str(), c"Effective R-17.0 (RSI 3.00), 2026-01-02");
        assert_eq!(Assembly::read(kind.view().field(RESULT)).unwrap(), a);
        // A new name leaves the result current. A new thickness does not.
        kind.set_text(c"name", c"Renamed");
        assert_eq!(attached_summary(kind.view()).unwrap(), line);
        kind.field(c"layers").at(0).set_number(c"thickness", 1.);
        let line = attached_summary(kind.view()).unwrap();
        assert!(line.to_string_lossy().ends_with("Layers changed since then."));
    }

    #[test]
    fn reports_state_the_method_without_a_verdict() {
        for mut a in presets() {
            a.target = Some(4.);
            let t = a.calculate().unwrap();
            for metric in [false, true] {
                let text = a.text(&t, metric, "2026-01-02");
                assert!(text.contains(DISCLAIMER) && text.contains("2026-01-02"));
                assert!(text.contains("Target entered") && text.contains("Sources:"));
                let lower = text.to_lowercase();
                for word in ["pass", "fail", "complies", "compliant"] {
                    assert!(!lower.contains(word), "{word}");
                }
                assert!(a.layers.iter().all(|l| text.contains(&l.name)));
            }
        }
        // The longest list still fits its pages.
        let mut a = simple(0.25);
        a.layers = vec![row(&"Long layer name ".repeat(5), 1., Value::Rsi(1.)); LAYER_LIMIT];
        let t = a.calculate().unwrap();
        let layout = a.sheets(&t, false, "2026-01-02");
        let sheets = layout.view().field(c"sheets");
        assert!((1..=3).contains(&sheets.count()));
        for sheet in sheets.children() {
            let frame = frame_of(layout.view(), sheet);
            for item in sheet.field(c"items").children() {
                let h = sheet_note_height(layout.view(), sheet, item);
                assert!(item.num(c"y") + h <= frame.h - PAGE_MARGIN + 0.01);
                assert!(item.num(c"x") + item.num(c"w") <= frame.w - PAGE_MARGIN + 0.01);
            }
        }
    }

    // The opt-in check below only needs stored and deflated zip entries.
    fn inflate(data: &[u8], size: usize) -> Vec<u8> {
        struct Bits<'a>(&'a [u8], usize);
        impl Bits<'_> {
            fn take(&mut self, n: usize) -> usize {
                (0..n).fold(0, |v, i| {
                    let bit = self.0[self.1 / 8] >> (self.1 % 8) & 1;
                    self.1 += 1;
                    v | usize::from(bit) << i
                })
            }
        }
        struct Codes([usize; 16], Vec<usize>);
        impl Codes {
            fn new(lengths: &[usize]) -> Self {
                let mut counts = [0; 16];
                lengths.iter().for_each(|&n| counts[n] += 1);
                counts[0] = 0;
                let mut order: Vec<_> = (0..lengths.len()).filter(|&i| lengths[i] > 0).collect();
                order.sort_by_key(|&i| lengths[i]);
                Self(counts, order)
            }
            fn read(&self, bits: &mut Bits<'_>) -> usize {
                let (mut code, mut first, mut index) = (0, 0, 0);
                for n in 1..16 {
                    code |= bits.take(1);
                    if code < first + self.0[n] {
                        return self.1[index + code - first];
                    }
                    index += self.0[n];
                    first = (first + self.0[n]) << 1;
                    code <<= 1;
                }
                panic!("bad code");
            }
        }
        let mut bits = Bits(data, 0);
        let mut out = Vec::with_capacity(size);
        loop {
            let last = bits.take(1) == 1;
            let (codes, distances) = match bits.take(2) {
                0 => {
                    bits.1 = bits.1.div_ceil(8) * 8;
                    let n = bits.take(16);
                    bits.take(16);
                    for _ in 0..n {
                        out.push(bits.take(8) as u8);
                    }
                    if last {
                        return out;
                    }
                    continue;
                }
                1 => {
                    let n: Vec<_> = (0..288)
                        .map(|i| match i {
                            0..=143 => 8,
                            144..=255 => 9,
                            256..=279 => 7,
                            _ => 8,
                        })
                        .collect();
                    (Codes::new(&n), Codes::new(&[5; 30]))
                }
                _ => {
                    let (a, b, c) = (bits.take(5) + 257, bits.take(5) + 1, bits.take(4) + 4);
                    let mut n = [0; 19];
                    let order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    for &i in &order[..c] {
                        n[i] = bits.take(3);
                    }
                    let codes = Codes::new(&n);
                    let mut n = Vec::new();
                    while n.len() < a + b {
                        match codes.read(&mut bits) {
                            16 => {
                                let old = *n.last().unwrap();
                                n.extend(vec![old; bits.take(2) + 3]);
                            }
                            17 => n.extend(vec![0; bits.take(3) + 3]),
                            18 => n.extend(vec![0; bits.take(7) + 11]),
                            x => n.push(x),
                        }
                    }
                    (Codes::new(&n[..a]), Codes::new(&n[a..]))
                }
            };
            loop {
                let x = codes.read(&mut bits);
                if x < 256 {
                    out.push(x as u8);
                } else if x == 256 {
                    break;
                } else {
                    let x = x - 257;
                    let n = match x {
                        0..=7 => x + 3,
                        28 => 258,
                        _ => {
                            let extra = x / 4 - 1;
                            ((4 + x % 4) << extra) + 3 + bits.take(extra)
                        }
                    };
                    let x = distances.read(&mut bits);
                    let back = if x < 4 {
                        x + 1
                    } else {
                        let extra = x / 2 - 1;
                        ((2 + x % 2) << extra) + 1 + bits.take(extra)
                    };
                    for _ in 0..n {
                        out.push(out[out.len() - back]);
                    }
                }
                assert!(out.len() <= 16 << 20);
            }
            if last {
                return out;
            }
        }
    }

    fn part(file: &[u8], name: &str) -> String {
        let short = |i: usize| usize::from(u16::from_le_bytes([file[i], file[i + 1]]));
        let long = |i: usize| short(i) | short(i + 2) << 16;
        let end = (0..file.len() - 21)
            .rev()
            .find(|&i| file[i..].starts_with(b"PK\x05\x06"))
            .unwrap();
        let mut at = long(end + 16);
        for _ in 0..short(end + 10) {
            let n = short(at + 28);
            if &file[at + 46..at + 46 + n] == name.as_bytes() {
                let local = long(at + 42);
                let start = local + 30 + short(local + 26) + short(local + 28);
                let data = &file[start..start + long(at + 20)];
                let bytes = if short(at + 10) == 0 {
                    data.to_vec()
                } else {
                    inflate(data, long(at + 24))
                };
                return String::from_utf8(bytes).unwrap();
            }
            at += 46 + n + short(at + 30) + short(at + 32);
        }
        panic!("missing part");
    }

    /// Compares numbers only. It never prints or stores workbook content.
    #[test]
    fn sample_workbook_agrees_when_present() {
        let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
            return;
        };
        let mut checked = (0, 0, 0);
        for file in std::fs::read_dir(root).unwrap().flatten() {
            let path = file.path();
            let name = file.file_name().to_string_lossy().to_lowercase();
            if !name.contains("thermal") || !name.ends_with(".xlsx") {
                continue;
            }
            assert!(file.metadata().unwrap().len() < 16 << 20);
            let bytes = std::fs::read(path).unwrap();
            let inner = |s: &str, tag: &str| -> String {
                s.split(&format!("<{tag}"))
                    .skip(1)
                    .filter(|s| s.starts_with(['>', ' ']))
                    .filter_map(|s| s.split_once('>')?.1.split_once(&format!("</{tag}>")))
                    .map(|s| s.0)
                    .collect()
            };
            let shared: Vec<String> = part(&bytes, "xl/sharedStrings.xml")
                .split("<si>")
                .skip(1)
                .map(|s| inner(s, "t"))
                .collect();
            let sheets: Vec<_> = [1, 3, 4, 5]
                .map(|i| part(&bytes, &format!("xl/worksheets/sheet{i}.xml")))
                .into();
            let cell = |sheet: usize, at: &str| -> String {
                let Some((_, rest)) = sheets[sheet].split_once(&format!("<c r=\"{at}\"")) else {
                    return String::new();
                };
                let (head, body) = rest.split_once('>').unwrap();
                if head.ends_with('/') {
                    return String::new();
                }
                let v = inner(body.split_once("</c>").unwrap().0, "v");
                if head.contains("t=\"s\"") {
                    shared[v.parse::<usize>().unwrap()].clone()
                } else {
                    v
                }
            };
            let num = |sheet, at: &str| cell(sheet, at).parse::<f64>().unwrap_or(0.);
            let find = |sheet: usize, name: &str| {
                (4..=38).find(|i| cell(sheet, &format!("A{i}")) == name).unwrap()
            };
            let ratio = num(0, "B8");
            // Rows 15 to 26 hold the fixed layers, already calculated.
            let fixed: f64 = [15, 16, 17, 24, 25, 26]
                .iter()
                .map(|i| num(0, &format!("H{i}")))
                .sum();
            let frame = num(0, "G33");
            let mut worst: f64 = 0.;
            for i in 4..=15 {
                let framing = find(3, &cell(1, &format!("B{i}")));
                let share = num(3, &format!("B{framing}"));
                let depth = num(1, &format!("C{i}"));
                let batt = find(2, &cell(1, &format!("D{i}")));
                let batt = num(2, &format!("E{batt}"));
                let board = find(2, &cell(1, &format!("E{i}")));
                let inches = num(1, &format!("F{i}"));
                let board = num(2, &format!("D{board}")) * inches / ratio;
                let stud = depth * frame / ratio;
                let sheet = fixed + board + 1. / (share / stud + (1. - share) / batt);
                let mut a = Assembly {
                    name: "Sample".into(),
                    style: Style::Typical,
                    spacing: 16.,
                    share: Some(share),
                    target: None,
                    layers: vec![
                        row("Fixed", 0., Value::Rsi(fixed)),
                        row("Board", inches, Value::Rsi(board)),
                        Layer {
                            framing: Some(Framing { k: depth * METRE / stud, share: None }),
                            ..row("Studs", depth, Value::Rsi(batt))
                        },
                    ],
                };
                near(a.calculate().unwrap().effective.unwrap(), sheet, 1e-9);
                if cell(0, "B4") == cell(1, &format!("A{i}")) {
                    near(sheet, num(0, "E4"), 1e-6);
                    checked.1 += 1;
                }
                // The same wall from HomeCraft's own values and spacing
                // table, which also counts the outside air film.
                let spacing = SPACINGS[framing - 4];
                near(Style::Typical.share(spacing), share, 1e-9);
                let own = MATERIALS
                    .iter()
                    .filter(|m| m.name.starts_with("Batt"))
                    .min_by(|a, b| {
                        let gap = |m: &Material| (m.value.rsi(m.inches).unwrap() - batt).abs();
                        gap(a).total_cmp(&gap(b))
                    })
                    .unwrap();
                a = wall("Own", spacing, vec![solid("OSB sheathing"), framed("S", own.name, depth)]);
                a.layers[1] = solid("Fiber-cement siding");
                a.layers[2] = solid("Building paper");
                a.layers.push(row("Board", inches, Value::Rsi(board)));
                let own = a.calculate().unwrap().effective.unwrap();
                worst = worst.max((own / (sheet + 0.03) - 1.).abs());
                checked.2 += 1;
                checked.0 += 1;
            }
            assert!(worst < 0.005, "{worst}");
        }
        eprintln!(
            "Workbook: {} presets by formula, {} stored result, {} with own values",
            checked.0, checked.1, checked.2
        );
    }
}
