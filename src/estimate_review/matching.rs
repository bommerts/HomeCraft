//! Pairs estimate lines with prices the user already has.
//!
//! Sizes, species, grades, colors and similar words must agree, so a 2x4
//! never matches a 2x6. Nothing here makes up a price.
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// Prices compared in detail for one line, after the direct lookups.
const FUZZY_LIMIT: usize = 300;
/// Prices with the same code or name that are looked at for one line.
const SAME_LIMIT: usize = 256;
const HIT_LIMIT: usize = 12;
/// Text beyond this adds nothing to a match.
const TEXT_LIMIT: usize = 400;
const TOKEN_LIMIT: usize = 64;

// ------------------------------------------------------------------- units

#[derive(Clone, Copy, Debug, PartialEq)]
enum Measure {
    Length,
    Area,
    Volume,
    Pieces,
    Liquid,
    Weight,
}

/// Units with an exact relation, as multiples of ft, sq ft, cu ft, each,
/// US gallon and pound.
fn known_unit(name: &str) -> Option<(Measure, f64)> {
    const FOOT: f64 = 0.3048;
    use Measure::*;
    let name: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    Some(match name.as_str() {
        "lf" | "ft" => (Length, 1.),
        "in" | "inch" | "inches" => (Length, 1. / 12.),
        "yd" | "yard" | "yards" | "ly" => (Length, 3.),
        "m" | "meter" | "meters" | "metre" | "metres" | "lm" => (Length, 1. / FOOT),
        "cm" => (Length, 0.01 / FOOT),
        "mm" => (Length, 0.001 / FOOT),
        "sf" | "sqft" => (Area, 1.),
        "sy" | "sqyd" => (Area, 9.),
        "sq" => (Area, 100.),
        "m2" | "m²" | "sqm" | "sm" => (Area, 1. / (FOOT * FOOT)),
        "cf" | "cuft" | "ft3" | "ft³" | "cubicfeet" | "cubicfoot" => (Volume, 1.),
        "cy" | "cuyd" => (Volume, 27.),
        "m3" | "m³" | "cum" => (Volume, 1. / (FOOT * FOOT * FOOT)),
        "ea" => (Pieces, 1.),
        "dozen" | "doz" | "dz" => (Pieces, 12.),
        "gal" => (Liquid, 1.),
        "l" | "liter" | "liters" | "litre" | "litres" => (Liquid, 1. / 3.785411784),
        "lb" => (Weight, 1.),
        "kg" => (Weight, 1. / 0.45359237),
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Units {
    Same,
    /// Multiply a price by this to get the price per unit of the line.
    Factor(f64),
    /// As for Factor, from the coverage that the price's own text states.
    Coverage(f64),
    /// One of the two has no unit.
    Unknown,
    Differ,
}

impl Units {
    pub(super) fn factor(self) -> Option<f64> {
        match self {
            Self::Same | Self::Unknown => Some(1.),
            Self::Factor(n) | Self::Coverage(n) => Some(n),
            Self::Differ => None,
        }
    }

    /// How a price per `from` becomes a price per `to`.
    pub(super) fn between(from: &str, to: &str) -> Self {
        if from.is_empty() || to.is_empty() {
            return Self::Unknown;
        }
        if from.eq_ignore_ascii_case(to) {
            return Self::Same;
        }
        match (known_unit(from), known_unit(to)) {
            (Some((a, from)), Some((b, to))) if a == b => {
                if from == to {
                    Self::Same
                } else {
                    Self::Factor(to / from)
                }
            }
            _ => Self::Differ,
        }
    }
}

// ------------------------------------------------------------- text traits

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Kind {
    Species,
    Product,
    Material,
    Treatment,
    Color,
    Place,
    Hand,
    Edge,
    Grade,
    Finish,
    Leaves,
    Model,
    Number,
    Insulation,
    Gauge,
    Rating,
    Pack,
    Spacing,
    Type,
}

/// Words that name a different product when they differ.
fn telling(word: &str) -> Option<(Kind, &str)> {
    use Kind::*;
    let same = |kind| Some((kind, word));
    match word {
        "spf" | "fir" | "cedar" | "hemlock" | "pine" | "syp" | "oak" | "maple" | "walnut"
        | "birch" | "cherry" | "ash" | "spruce" | "poplar" | "mahogany" | "ipe" | "redwood"
        | "hickory" | "bamboo" => same(Species),
        "ply" | "plywood" => Some((Product, "plywood")),
        "osb" | "lvl" | "psl" | "lsl" | "glulam" | "mdf" | "hdf" | "tji" | "particleboard" => {
            same(Product)
        }
        "aluminum" | "aluminium" => Some((Material, "aluminum")),
        "fiberglass" | "fibreglass" => Some((Material, "fiberglass")),
        "vinyl" | "pvc" | "steel" | "copper" | "pex" | "abs" | "iron" | "brass" | "concrete"
        | "cellulose" | "mineral" | "marble" | "granite" | "quartz" | "porcelain" | "ceramic"
        | "glass" | "brick" | "lvt" | "laminate" | "composite" => same(Material),
        "treated" | "pt" => Some((Treatment, "treated")),
        "untreated" => same(Treatment),
        "grey" | "gray" => Some((Color, "gray")),
        "white" | "black" | "brown" | "beige" | "bronze" | "tan" | "ivory" | "almond" | "red"
        | "blue" | "green" | "silver" | "dark" | "light" | "clear" => same(Color),
        "int" | "interior" => Some((Place, "int")),
        "ext" | "exterior" => Some((Place, "ext")),
        "left" | "right" => same(Hand),
        "t&g" | "tg" => Some((Edge, "t&g")),
        "select" | "btr" | "premium" | "cdx" => same(Grade),
        "better" => Some((Grade, "btr")),
        "galv" | "galvanized" | "galvanised" => Some((Finish, "galv")),
        "stainless" | "primed" | "unfinished" | "prefinished" => same(Finish),
        "single" | "double" | "triple" => same(Leaves),
        _ => None,
    }
}

/// Words that say nothing about which product it is.
fn filler(word: &str) -> bool {
    word.len() < 2
        || matches!(
            word,
            "and" | "the" | "of" | "with" | "for" | "per" | "by" | "in" | "on" | "to" | "or"
                | "at" | "no" | "thick" | "wide" | "long" | "high" | "deep" | "tall" | "inch"
                | "inches" | "feet" | "foot" | "ft" | "size" | "nominal" | "each" | "ea" | "oc"
                | "item"
        )
}

fn root(word: &str) -> &str {
    match word {
        "gypsum" | "gyp" | "sheetrock" => "drywall",
        "insul" => "insulation",
        "bd" | "brd" => "board",
        "molding" | "moulding" | "mldg" => "molding",
        _ if word.len() > 3 && word.ends_with('s') && !word.ends_with("ss") => {
            &word[..word.len() - 1]
        }
        _ => word,
    }
}

fn mix(value: impl Hash) -> u64 {
    let mut state = DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

/// What a line or a price is, as far as its text tells.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Traits {
    /// Upper case with one dash for each run of punctuation.
    code: String,
    /// The letters and digits of the code.
    bare_code: String,
    /// Thousandths of an inch, sorted. 4x4 keeps both fours.
    sizes: Vec<i32>,
    /// Sizes written together, like 2x4, each sorted.
    groups: Vec<Vec<i32>>,
    /// The area of a wall or a room that a program wrote as the size.
    areas: Vec<i32>,
    specs: Vec<(Kind, u64)>,
    words: Vec<u64>,
    /// Single letters after a word, like "profile A".
    letters: Vec<u64>,
    /// Square feet per piece, only where the text says so.
    coverage: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    None,
    Inches,
    Feet,
    Metric(f64),
}

struct Reader<'a> {
    rest: &'a str,
}

impl<'a> Reader<'a> {
    fn blanks(&mut self) {
        self.rest = self.rest.trim_start_matches(' ')
    }
    fn digits(&mut self) -> Option<&'a str> {
        let end = self
            .rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(self.rest.len());
        if end == 0 || end > 9 {
            return None;
        }
        let (digits, rest) = self.rest.split_at(end);
        self.rest = rest;
        Some(digits)
    }

    /// "3", "3.5", "3/4", "3 3/4" or "3-3/4". The flag marks a fraction
    /// over one, like the 14/2 of a cable.
    fn number(&mut self) -> Option<(f64, bool)> {
        let start = self.rest;
        let whole = if self.rest.starts_with('.') { "0" } else { self.digits()? };
        let mut value: f64 = whole.parse().ok()?;
        if let Some(rest) = self.rest.strip_prefix('.') {
            let mut part = Reader { rest };
            if let Some(digits) = part.digits() {
                value = format!("{whole}.{digits}").parse().ok()?;
                self.rest = part.rest;
                return Some((value, false));
            }
            if start.starts_with('.') {
                return None;
            }
        }
        if let Some(rest) = self.rest.strip_prefix('/') {
            let mut part = Reader { rest };
            if let Some(below) = part.digits().and_then(|d| d.parse::<f64>().ok()) {
                if below > 0. {
                    self.rest = part.rest;
                    return Some((value / below, value >= below));
                }
            }
        }
        let mut part = Reader {
            rest: self.rest.strip_prefix('-').unwrap_or(self.rest),
        };
        part.blanks();
        if part.rest.len() < self.rest.len() {
            let above = part.digits().and_then(|d| d.parse::<f64>().ok());
            if let (Some(above), Some(rest)) = (above, part.rest.strip_prefix('/')) {
                part.rest = rest;
                if let Some(below) = part.digits().and_then(|d| d.parse::<f64>().ok()) {
                    if above < below {
                        self.rest = part.rest;
                        return Some((value + above / below, false));
                    }
                }
            }
        }
        Some((value, false))
    }

    /// Letters and digits, with & and with a dash before a digit.
    fn word(&mut self) -> &'a str {
        let mut end = 0;
        for (i, c) in self.rest.char_indices() {
            let dash = c == '-'
                && end == i
                && self.rest[i + 1..].starts_with(|n: char| n.is_ascii_digit());
            if !(c.is_alphanumeric() || c == '&' || dash) {
                break;
            }
            end = i + c.len_utf8();
        }
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        word
    }

    fn take_word(&mut self, names: &[&str]) -> bool {
        let trimmed = self.rest.trim_start_matches([' ', '.', '-']);
        for name in names {
            if let Some(rest) = trimmed.strip_prefix(name) {
                if !rest.starts_with(|c: char| c.is_alphanumeric()) {
                    self.rest = rest.strip_prefix('.').unwrap_or(rest);
                    return true;
                }
            }
        }
        false
    }

    fn mark(&mut self) -> Mark {
        for (sign, mark) in [("\"", Mark::Inches), ("''", Mark::Inches), ("'", Mark::Feet)] {
            if let Some(rest) = self.rest.strip_prefix(sign) {
                self.rest = rest;
                return mark;
            }
        }
        for (names, mark) in [
            (&["in", "inch", "inches"][..], Mark::Inches),
            (&["mm"], Mark::Metric(1. / 25.4)),
            (&["cm"], Mark::Metric(1. / 2.54)),
        ] {
            if self.take_word(names) {
                return mark;
            }
        }
        Mark::None
    }

    /// One side of a size. The flag tells a cable's 14/2 from inches.
    fn side(&mut self) -> Option<(f64, Mark, bool)> {
        let (value, ratio) = self.number()?;
        let mark = self.mark();
        if mark == Mark::Feet {
            let mut part = Reader {
                rest: self.rest.trim_start_matches([' ', '-']),
            };
            // In "4'x8' 3/8" the fraction is a thickness of its own.
            let joined = self.rest.trim_start_matches(' ').starts_with('-');
            if let Some((inches, false)) = part.number() {
                if part.rest.starts_with('"') && (inches >= 1. || joined) {
                    self.rest = &part.rest[1..];
                    return Some((value * 12. + inches, Mark::Inches, false));
                }
            }
        }
        Some((value, mark, ratio))
    }

    /// The x of 2x4, or the W and D of 24W24D.
    fn joint(&mut self) -> bool {
        let trimmed = self.rest.trim_start_matches(' ');
        if let Some(rest) = trimmed.strip_prefix('x') {
            let next = rest.trim_start_matches(' ');
            if next.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
                self.rest = next;
                return true;
            }
        }
        if let Some(rest) = self.rest.strip_prefix(['w', 'd', 'h']) {
            if rest.starts_with(|c: char| c.is_ascii_digit()) {
                self.rest = rest;
                return true;
            }
        }
        false
    }
}

impl Traits {
    pub(super) fn read(code: &str, description: &str, size: &str) -> Self {
        let mut result = Self::default();
        for c in code.trim().chars().take(TEXT_LIMIT) {
            if c.is_alphanumeric() {
                result.code.extend(c.to_uppercase());
                result.bare_code.extend(c.to_uppercase())
            } else if !result.code.ends_with('-') {
                result.code.push('-')
            }
        }
        let text: String = description
            .chars()
            .chain([' ', ';', ' '])
            .chain(size.chars())
            .take(TEXT_LIMIT)
            .flat_map(|c| c.to_lowercase())
            .fold(String::new(), |mut text, c| {
                match c {
                    '\u{2019}' | '\u{2032}' => text.push('\''),
                    '\u{201c}' | '\u{201d}' | '\u{2033}' => text.push('"'),
                    '\u{d7}' => text.push('x'),
                    '\u{2044}' => text.push('/'),
                    '\u{bd}' => text.push_str(" 1/2"),
                    '\u{bc}' => text.push_str(" 1/4"),
                    '\u{be}' => text.push_str(" 3/4"),
                    c if c.is_whitespace() => text.push(' '),
                    c => text.push(c),
                }
                text
            });
        result.scan(&text);
        result.coverage = result.coverage.filter(|&area| area > 0.);
        for list in [&mut result.sizes, &mut result.areas] {
            list.sort_unstable()
        }
        result.specs.sort_unstable();
        result.specs.dedup();
        result.words.sort_unstable();
        result.words.dedup();
        result
    }

    fn spec(&mut self, kind: Kind, value: impl Hash) {
        self.specs.push((kind, mix(value)))
    }

    fn scan(&mut self, text: &str) {
        let sheet = ["osb", "ply", "drywall", "gyp", "sheet", "panel"]
            .iter()
            .any(|word| text.contains(word));
        let mut reader = Reader { rest: text };
        let mut after_word = false;
        for _ in 0..TOKEN_LIMIT {
            reader.rest = reader
                .rest
                .trim_start_matches(|c: char| !c.is_alphanumeric() && c != '#' && c != '.');
            let Some(first) = reader.rest.chars().next() else {
                break;
            };
            if first == '#' || first == '.' && !reader.rest[1..].starts_with(|c: char| c.is_ascii_digit()) {
                reader.rest = &reader.rest[1..];
                if first == '#' {
                    if let Some(digits) = reader.digits() {
                        self.spec(Kind::Grade, digits.trim_start_matches('0'))
                    }
                }
                continue;
            }
            let follows = std::mem::replace(&mut after_word, false);
            if first.is_ascii_digit() || first == '.' {
                let before = reader.rest;
                self.scan_number(&mut reader, sheet);
                if reader.rest.len() == before.len() {
                    // Over nine digits, like a bar code.
                    let word = reader.word();
                    if word.is_empty() {
                        reader.rest = &reader.rest[first.len_utf8()..]
                    } else {
                        self.spec(Kind::Model, word)
                    }
                }
                continue;
            }
            let word = reader.word();
            if word.is_empty() {
                reader.rest = &reader.rest[first.len_utf8()..];
                continue;
            }
            // After a number a letter is a side, as in 24" W. "w/" is "with",
            // and an x before a number is "by".
            let single = word.chars().count() == 1;
            let next = reader.rest.trim_start().chars().next();
            let by = word == "x" && next.is_some_and(|c| c.is_ascii_digit());
            if follows && single && !by && !reader.rest.starts_with('/') {
                self.letters.push(mix(word))
            }
            after_word = !single;
            self.scan_word(word, &mut reader);
        }
    }

    fn scan_word(&mut self, word: &str, reader: &mut Reader<'_>) {
        if word == "no" {
            let mut next = Reader {
                rest: reader.rest.trim_start_matches(['.', ' ']),
            };
            if let Some(digits) = next.digits() {
                self.spec(Kind::Grade, digits.trim_start_matches('0'));
                reader.rest = next.rest;
            }
            return;
        }
        if word == "type" {
            let mut next = Reader { rest: reader.rest };
            next.blanks();
            let name = next.word();
            if (1..=2).contains(&name.len()) {
                self.spec(Kind::Type, name);
                reader.rest = next.rest;
            }
            return;
        }
        if let Some(value) = word
            .strip_prefix('r')
            .map(|rest| rest.trim_start_matches('-'))
            .filter(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        {
            return self.spec(Kind::Insulation, value);
        }
        if word.contains(|c: char| c.is_ascii_digit()) {
            let model: String = word.chars().filter(|&c| c != '-').collect();
            return self.spec(Kind::Model, model);
        }
        if let Some((kind, name)) = telling(word) {
            return self.spec(kind, name);
        }
        if matches!(word, "cover" | "covers" | "coverage") {
            self.coverage = self.coverage.or(Some(0.));
            return;
        }
        let word = root(word);
        if !filler(word) {
            self.words.push(mix(word))
        }
    }

    fn scan_number(&mut self, reader: &mut Reader<'_>, sheet: bool) {
        let start = reader.rest;
        let Some((value, mark, ratio)) = reader.side() else {
            return;
        };
        let mut sides = vec![(value, mark)];
        while sides.len() < 6 && reader.joint() {
            match reader.side() {
                Some((value, mark, _)) => sides.push((value, mark)),
                None => break,
            }
        }
        // 24W24D ends in a letter.
        if sides.len() > 1 {
            if let Some(rest) = reader.rest.strip_prefix(['w', 'd', 'h']) {
                if !rest.starts_with(|c: char| c.is_alphanumeric()) {
                    reader.rest = rest
                }
            }
        }
        if let [(value, Mark::None)] = sides[..] {
            return self.scan_amount(reader, start, value, ratio);
        }
        if let [(value, Mark::Inches)] = sides[..] {
            if reader.take_word(&["o.c", "oc", "on center", "on centre"]) {
                return self.spec(Kind::Spacing, thousandths(value));
            }
        }
        let plain = |i: usize| sides.get(i).filter(|s| s.1 == Mark::None).map(|s| s.0);
        let mut feet = [false; 6];
        if let (Some(a), Some(b)) = (plain(0), plain(1)) {
            // Sheets are 4x8 feet. A board's third number is its length.
            if sheet && (a == 4. || a == 5.) && (8. ..=16.).contains(&b) {
                feet[0] = true;
                feet[1] = true;
            } else if a <= 6. && b <= 12. && plain(2).is_some_and(|c| (6. ..=24.).contains(&c)) {
                feet[2] = true;
            }
        }
        let mut group: Vec<i32> = sides
            .iter()
            .zip(feet)
            .map(|(&(value, mark), feet)| {
                thousandths(match mark {
                    Mark::Feet => value * 12.,
                    Mark::Metric(scale) => value * scale,
                    _ if feet => value * 12.,
                    _ => value,
                })
            })
            .collect();
        group.sort_unstable();
        self.include(group)
    }

    /// A number on its own means what the next word says.
    fn scan_amount<'a>(&mut self, reader: &mut Reader<'a>, start: &'a str, value: f64, ratio: bool) {
        let key = thousandths(value);
        for (kind, names) in [
            (Kind::Gauge, &["ga", "gauge"][..]),
            (Kind::Rating, &["a", "amp", "amps"]),
            (Kind::Rating, &["v", "volt", "volts"]),
            (Kind::Rating, &["w", "watt", "watts"]),
            (Kind::Rating, &["gal", "gallon", "gallons"]),
            (Kind::Rating, &["mil", "mils"]),
            (Kind::Rating, &["psi", "mpa", "btu", "btuh", "cfm", "oz", "lb", "lbs", "kg"]),
            (Kind::Pack, &["pk", "pack", "pc", "pcs", "ct", "count", "box"]),
        ] {
            // One letter counts only right after the number.
            let spaced = reader.rest.starts_with(' ');
            if names.iter().any(|n| {
                (n.len() > 1 || !spaced) && reader.take_word(&[n])
            }) {
                return self.spec(kind, (names[0], key));
            }
        }
        if reader.take_word(&["sq ft", "sq. ft", "sqft", "sf", "square feet"]) {
            let mut after = Reader { rest: reader.rest };
            let each = after.take_word(&["per box", "per roll", "per bundle", "per carton", "per bag",
                "per sheet", "per piece", "/box", "/roll", "/bundle", "/carton", "/bag", "/sheet"]);
            // "covers 32 sq ft": the word stays in the text before it.
            if each {
                reader.rest = after.rest;
            }
            if each || self.coverage == Some(0.) {
                self.coverage = (value > 0.).then_some(value);
            } else {
                self.areas.push(key)
            }
            return;
        }
        let glued = reader.rest.starts_with(|c: char| c.is_alphanumeric());
        if glued {
            let mut whole = Reader { rest: start };
            let word = whole.word();
            let name = word.trim_start_matches(|c: char| c.is_ascii_digit());
            if telling(name).is_some_and(|(kind, _)| kind == Kind::Species) {
                // "2SPF" is number two SPF.
                self.spec(Kind::Grade, &word[..word.len() - name.len()]);
                return;
            }
            if !word.is_empty() {
                self.spec(Kind::Model, word.replace('-', ""));
                reader.rest = whole.rest;
                return;
            }
        }
        if value < 1. && value > 0. && !ratio {
            // "3/8 OSB" leaves out the inch mark.
            return self.include(vec![key]);
        }
        self.spec(Kind::Number, key)
    }

    /// The list keeps the largest count of each size in any one group.
    fn include(&mut self, group: Vec<i32>) {
        for &size in &group {
            let count = |list: &[i32]| list.iter().filter(|&&s| near(s, size)).count();
            if count(&self.sizes) < count(&group) {
                self.sizes.push(size)
            }
        }
        if group.len() > 1 {
            self.groups.push(group)
        }
    }

    /// A code that can only belong to one product.
    fn has_strong_code(&self) -> bool {
        self.bare_code.len() >= 3 && self.bare_code.contains(|c: char| c.is_ascii_digit())
    }

    /// Equal for texts that say the same thing, whatever their order.
    fn signature(&self) -> u64 {
        mix((&self.sizes, &self.specs, &self.words))
    }
    /// As for signature, for any size.
    pub(super) fn name(&self) -> Option<u64> {
        (!self.words.is_empty() || !self.specs.is_empty()).then(|| mix((&self.specs, &self.words)))
    }

    fn keys(&self) -> impl Iterator<Item = u64> + '_ {
        let sizes = (!self.sizes.is_empty()).then(|| mix(("size", &self.sizes)));
        let specs = self.specs.iter().map(mix);
        self.words.iter().copied().chain(specs).chain(sizes)
    }
}

fn thousandths(value: f64) -> i32 {
    (value * 1000.).round().clamp(0., 1e9) as i32
}
fn near(a: i32, b: i32) -> bool {
    (a - b).abs() <= 2
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Agree {
    Clash,
    /// Only one of the two says it.
    Partly,
    Fully,
}

/// Whether the shorter sorted list is part of the longer one.
fn part_of(short: &[i32], long: &[i32]) -> bool {
    let mut rest = long.iter();
    short.iter().all(|&a| rest.any(|&b| near(a, b)))
}

fn sizes_agree(a: &Traits, b: &Traits) -> Agree {
    let (short, long) = if a.sizes.len() <= b.sizes.len() { (a, b) } else { (b, a) };
    // A 2x4 must not pass as part of "2x10, 4 in".
    let grouped = short.groups.is_empty()
        || long.groups.is_empty()
        || short.groups.iter().all(|group| {
            long.groups
                .iter()
                .any(|other| part_of(group, other) || part_of(other, group))
        });
    if !grouped || !part_of(&short.sizes, &long.sizes) {
        Agree::Clash
    } else if short.sizes.len() == long.sizes.len() {
        Agree::Fully
    } else {
        Agree::Partly
    }
}

/// Split off the leading specs of one kind.
fn take_kind<'a>(list: &mut &'a [(Kind, u64)], kind: Kind) -> &'a [(Kind, u64)] {
    let (head, rest) = list.split_at(list.partition_point(|s| s.0 == kind));
    *list = rest;
    head
}

fn specs_agree(a: &Traits, b: &Traits) -> Agree {
    let mut result = Agree::Fully;
    let (mut a, mut b) = (&a.specs[..], &b.specs[..]);
    while let Some(kind) = a.first().into_iter().chain(b.first()).map(|s| s.0).min() {
        let (left, right) = (take_kind(&mut a, kind), take_kind(&mut b, kind));
        if left == right {
            continue;
        }
        if !left.is_empty() && !right.is_empty() {
            return Agree::Clash;
        }
        result = Agree::Partly;
    }
    result
}

// ----------------------------------------------------------------- matches

/// Where a price comes from, in the order they are preferred.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Origin {
    File(String),
    Master,
    Project,
    Import(String),
    Saved(String),
    /// The built-in planning numbers. These are not quotes.
    Allowance,
}

impl Origin {
    pub(super) fn label(&self) -> String {
        match self {
            Self::File(name) => format!("Price file: {name}"),
            Self::Master => "Master List".into(),
            Self::Project => "This project".into(),
            Self::Import(name) => format!("Imported list: {name}"),
            Self::Saved(name) => format!("Saved list: {name}"),
            Self::Allowance => "Planning allowance, not a quote".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Offer {
    pub(super) origin: Origin,
    pub(super) code: String,
    pub(super) description: String,
    pub(super) size: String,
    pub(super) unit: String,
    pub(super) price: f64,
    pub(super) supplier: String,
    pub(super) manufacturer: String,
    pub(super) accounting: String,
    pub(super) traits: Traits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Confidence {
    Weak,
    Likely,
    Exact,
}

impl Confidence {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Weak => "Weak",
            Self::Likely => "Likely",
            Self::Exact => "Exact",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hit {
    pub(super) offer: usize,
    pub(super) confidence: Confidence,
    pub(super) units: Units,
    pub(super) why: &'static str,
    likeness: f64,
}

/// The line that wants a price.
pub(super) struct Wanted<'a> {
    pub(super) traits: &'a Traits,
    pub(super) unit: &'a str,
    pub(super) manufacturer: &'a str,
    /// The code is a real product code, not one HomeCraft made.
    pub(super) own_code: bool,
}

fn shared(a: &[u64], b: &[u64]) -> usize {
    a.iter().filter(|word| b.binary_search(word).is_ok()).count()
}

fn compare(line: &Wanted<'_>, offer: &Offer) -> Option<(Confidence, &'static str, f64)> {
    use Confidence::*;
    let (a, b) = (line.traits, &offer.traits);
    let (sizes, specs) = (sizes_agree(a, b), specs_agree(a, b));
    if sizes == Agree::Clash || specs == Agree::Clash {
        return None;
    }
    let common = shared(&a.words, &b.words)
        + a.specs.iter().filter(|s| b.specs.binary_search(s).is_ok()).count();
    let all = a.words.len() + a.specs.len() + b.words.len() + b.specs.len() - common;
    let likeness = if all == 0 { 0. } else { common as f64 / all as f64 };
    let nameless = |t: &Traits| t.words.is_empty() && t.specs.is_empty();
    let mut cap = Exact;
    // A size that is only the area of a wall says nothing about the product.
    if a.areas != b.areas {
        let area = |unit: &str| known_unit(unit).is_some_and(|u| u.0 == Measure::Area);
        if !area(line.unit) || !area(&offer.unit) {
            return None;
        }
        cap = Likely
    }
    if !a.code.is_empty() && a.code == b.code {
        return Some(if a.has_strong_code() && (common > 0 || nameless(a) || nameless(b)) {
            (cap, "Same code", likeness)
        } else {
            (Likely, "Same code, but the descriptions differ", likeness)
        });
    }
    if a.has_strong_code() && a.bare_code == b.bare_code {
        return Some((Likely, "Same code apart from its punctuation", likeness));
    }
    let mut note = "Same description, size and grade";
    if a.letters != b.letters {
        cap = Likely;
        note = "Same description and size, but a letter differs";
    }
    if line.own_code && a.has_strong_code() && b.has_strong_code() {
        cap = Likely;
        note = "Same description and size, but another code";
    }
    let makers = [line.manufacturer, &offer.manufacturer].map(|s| s.trim().to_lowercase());
    if makers.iter().all(|s| !s.is_empty()) && makers[0] != makers[1] {
        cap = cap.min(Likely);
        note = "Same description and size, but another manufacturer";
    }
    if sizes == Agree::Fully && specs == Agree::Fully {
        if common > 0 && common == all {
            return Some((cap, note, likeness));
        }
        if likeness >= 0.6 {
            return Some((Likely, "Same size and grade, similar description", likeness));
        }
    }
    // A window that names its lintel lumber is not that lumber.
    let same_thing = sizes == Agree::Fully
        || a.words.is_empty() && b.words.is_empty()
        || shared(&a.words, &b.words) > 0;
    (same_thing && likeness >= 0.34).then_some((
        Weak,
        if sizes == Agree::Partly {
            "Similar description, but only one gives the full size"
        } else {
            "Similar description"
        },
        likeness,
    ))
}

/// All known prices, ready for quick lookups.
#[derive(Default)]
pub(super) struct Index {
    pub(super) offers: Vec<Offer>,
    codes: HashMap<String, Vec<usize>>,
    exact: HashMap<u64, Vec<usize>>,
    keys: HashMap<u64, Vec<usize>>,
}

impl Index {
    pub(super) fn new(offers: Vec<Offer>) -> Self {
        let mut index = Self {
            offers,
            ..Self::default()
        };
        for (i, offer) in index.offers.iter().enumerate() {
            let traits = &offer.traits;
            if !traits.bare_code.is_empty() {
                let list = index.codes.entry(traits.bare_code.clone());
                list.or_default().push(i)
            }
            index.exact.entry(traits.signature()).or_default().push(i);
            for key in traits.keys() {
                index.keys.entry(key).or_default().push(i)
            }
        }
        index
    }

    /// The best prices for a line, best first. The work for one line is
    /// bounded, however many prices share its words.
    pub(super) fn find(&self, line: &Wanted<'_>, allowances: bool) -> Vec<Hit> {
        let traits = line.traits;
        let mut order: Vec<usize> = Vec::new();
        order.extend(self.codes.get(&traits.bare_code).into_iter().flatten().take(SAME_LIMIT));
        order.extend(self.exact.get(&traits.signature()).into_iter().flatten().take(SAME_LIMIT));
        let mut lists: Vec<&Vec<usize>> = traits.keys().filter_map(|k| self.keys.get(&k)).collect();
        lists.sort_by_key(|list| list.len());
        order.extend(lists.into_iter().flatten().take(FUZZY_LIMIT));
        let mut seen = HashSet::with_capacity(order.len());
        let mut hits: Vec<Hit> = order
            .into_iter()
            .filter(|i| seen.insert(*i))
            .filter_map(|i| {
                let offer = &self.offers[i];
                if !allowances && offer.origin == Origin::Allowance {
                    return None;
                }
                let (mut confidence, why, likeness) = compare(line, offer)?;
                let mut units = Units::between(&offer.unit, line.unit);
                let cap = match units {
                    Units::Differ => {
                        let area = known_unit(line.unit).filter(|u| u.0 == Measure::Area);
                        // The coverage is of one piece, so a price per dozen has none.
                        let pack = known_unit(&offer.unit).is_none_or(|u| u == (Measure::Pieces, 1.));
                        if let (Some((_, size)), true, Some(covers)) =
                            (area, pack, offer.traits.coverage)
                        {
                            units = Units::Coverage(size / covers)
                        }
                        Confidence::Likely
                    }
                    Units::Unknown => Confidence::Weak,
                    _ => Confidence::Exact,
                };
                confidence = confidence.min(cap);
                if matches!(offer.origin, Origin::Allowance | Origin::Saved(_)) {
                    confidence = confidence.min(Confidence::Likely)
                }
                Some(Hit { offer: i, confidence, units, why, likeness })
            })
            .collect();
        hits.sort_by(|a, b| {
            let rank = |hit: &Hit| {
                (
                    hit.units != Units::Differ,
                    self.offers[hit.offer].origin != Origin::Allowance,
                    hit.confidence,
                )
            };
            rank(b)
                .cmp(&rank(a))
                .then_with(|| b.likeness.total_cmp(&a.likeness))
                .then_with(|| self.offers[a.offer].origin.cmp(&self.offers[b.offer].origin))
                .then_with(|| a.offer.cmp(&b.offer))
        });
        let mut kept: Vec<Hit> = Vec::new();
        for hit in hits {
            let offer = &self.offers[hit.offer];
            let known = kept.iter().any(|k| {
                let other = &self.offers[k.offer];
                other.origin == offer.origin
                    && other.price == offer.price
                    && other.unit == offer.unit
                    && other.traits == offer.traits
            });
            if !known {
                kept.push(hit)
            }
            if kept.len() == HIT_LIMIT {
                break;
            }
        }
        kept
    }

    pub(super) fn price(&self, hit: &Hit) -> Option<f64> {
        let price = self.offers[hit.offer].price * hit.units.factor()?;
        price.is_finite().then_some(price)
    }

    /// Exact matches that ask for different prices need a person.
    pub(super) fn settled(&self, hits: &[Hit]) -> bool {
        let mut prices = hits
            .iter()
            .filter(|h| h.confidence == Confidence::Exact)
            .filter_map(|h| self.price(h));
        let Some(first) = prices.next() else {
            return false;
        };
        prices.all(|price| (price - first).abs() <= 1e-6 * first.abs().max(1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(origin: Origin, code: &str, text: &str, size: &str, unit: &str, price: f64) -> Offer {
        Offer {
            origin,
            code: code.into(),
            description: text.into(),
            size: size.into(),
            unit: unit.into(),
            price,
            supplier: String::new(),
            manufacturer: String::new(),
            accounting: String::new(),
            traits: Traits::read(code, text, size),
        }
    }
    fn find(line: (&str, &str, &str, &str), offers: Vec<Offer>) -> Vec<(Confidence, Option<f64>)> {
        let (code, text, size, unit) = line;
        let traits = Traits::read(code, text, size);
        let index = Index::new(offers);
        let wanted = Wanted { traits: &traits, unit, manufacturer: "", own_code: true };
        let hits = index.find(&wanted, true);
        hits.iter().map(|h| (h.confidence, index.price(h))).collect()
    }
    fn against(a: (&str, &str), b: (&str, &str)) -> Option<Confidence> {
        let price = offer(Origin::Master, "", b.0, b.1, "ea", 5.);
        find(("", a.0, a.1, "ea"), vec![price]).first().map(|h| h.0)
    }

    #[test]
    fn sizes_and_grades_must_agree() {
        use Confidence::*;
        assert_eq!(against(("#2SPF", "2\" x 4\""), ("2x4 #2 SPF", "")), Some(Exact));
        assert_eq!(against(("#2SPF", "2\" x 4\""), ("2SPF", "2x4")), Some(Exact));
        assert_eq!(against(("SPF No. 2", "2x4"), ("#2 SPF", "2 x 4")), Some(Exact));
        for other in ["2x6 #2 SPF", "2x4 #1 SPF", "2x4 #2 cedar", "2x10 #2 SPF 4 in", "4x4 #2 SPF",
            "1x4 #2 SPF"] {
            assert_eq!(against(("#2SPF stud", "2\" x 4\""), (other, "")), None, "{other}");
        }
        assert_eq!(against(("#2 SPF", "2x10"), ("2x4x10 #2 SPF", "")), None);
        // A length that only one of them gives leaves it open.
        assert_eq!(against(("#2 SPF stud", "2x4"), ("2x4x8 #2 SPF stud", "")), Some(Weak));
        assert_eq!(against(("#2 SPF stud", "2x4x96\""), ("2x4x8' #2 SPF stud", "")), Some(Exact));
        assert_eq!(against(("cedar post", "4x4"), ("cedar post", "2x4")), None);
        let window = ("Casement (2)2x10 - #2SPF", "55\"x30\"");
        assert_eq!(against(window, ("#2 SPF", "2x10")), None);
    }

    #[test]
    fn sheets_fractions_and_metric_sizes_compare() {
        use Confidence::*;
        let osb = ("3/8\" OSB", "96\"x48\"x3/8\"");
        assert_eq!(against(osb, ("OSB 4x8x3/8", "")), Some(Exact));
        assert_eq!(against(osb, ("OSB 4'x8' 3/8\"", "")), Some(Exact));
        assert_eq!(against(osb, ("OSB 4x8x7/16", "")), None);
        assert_eq!(against(osb, ("Plywood 4x8x3/8", "")), None);
        assert_eq!(against(("rod", "12.7 mm"), ("rod", "1/2\"")), Some(Exact));
        assert_eq!(against(("rod", "12 mm"), ("rod", "1/2\"")), None);
        assert_eq!(against(("beam", "11'-2 5/8\""), ("beam", "134.625\"")), Some(Exact));
        assert_eq!(against(("Sink", "24W18D"), ("Sink", "24\" x 18\"")), Some(Exact));
        assert_eq!(against(("Drywall - 1/2\" - 48\"x12'", "48\"x144\"x1/2\""), ("Gypsum 4x12x1/2", "")), Some(Exact));
    }

    #[test]
    fn telling_words_and_numbers_keep_products_apart() {
        for (a, b) in [
            ("interior casing white", "exterior casing white"),
            ("casing white", "casing black"),
            ("Batt insulation R-20", "Batt insulation R24"),
            ("14/2 wire", "12/2 wire"),
            ("breaker 15 amp", "breaker 20 amp"),
            ("base molding BM05", "base molding BM15"),
            ("Drywall type X", "Drywall type C"),
            ("left hinge", "right hinge"),
            ("screws #8", "screws #10"),
        ] {
            assert_eq!(against((a, ""), (b, "")), None, "{a} / {b}");
        }
        // One letter can be the whole difference, so a person has to look.
        for (a, b) in [("casing profile A", "casing profile B"), ("door style C", "door style")] {
            assert_eq!(against((a, ""), (b, "")), Some(Confidence::Likely), "{a} / {b}");
        }
        assert_eq!(against(("casing profile A", ""), ("Casing, profile a", "")), Some(Confidence::Exact));
        assert_eq!(against(("panel", "24\" W x 80\" H"), ("panel 24x80", "")), Some(Confidence::Exact));
        assert_eq!(against(("ridge vent", ""), ("Ridge vents", "")), Some(Confidence::Exact));
        assert_eq!(against(("ridge vent", ""), ("door knob", "")), None);
        assert_eq!(
            against(("window casing profile A flat", ""), ("window casing flat", "")),
            Some(Confidence::Likely)
        );
    }

    #[test]
    fn codes_match_first_but_never_across_sizes() {
        use Confidence::*;
        let by_code = |code: &str, text: &str, size: &str| {
            let price = offer(Origin::Project, "AB-100", "hinged door", "30x80", "ea", 5.);
            find((code, text, size, "ea"), vec![price]).first().map(|h| h.0)
        };
        assert_eq!(by_code("ab 100", "door", "30\"x80\""), Some(Exact));
        assert_eq!(by_code("AB100", "door", "30x80"), Some(Likely));
        assert_eq!(by_code("AB-100", "bath fan", ""), Some(Likely));
        assert_eq!(by_code("AB-100", "door", "36x80"), None);
        assert_eq!(by_code("CD-200", "hinged door", "30x80"), Some(Likely));
        // A code without a number could mean anything.
        let price = offer(Origin::Master, "PULL", "cabinet pull", "", "ea", 2.);
        assert_eq!(find(("PULL", "cabinet pull", "", "ea"), vec![price])[0].0, Likely);
    }

    #[test]
    fn units_convert_only_by_exact_factors() {
        let near = |units: Units, price: f64, want: f64| {
            assert!((units.factor().unwrap() * price - want).abs() < 1e-9, "{units:?}")
        };
        near(Units::between("yd", "lf"), 9., 3.);
        near(Units::between("lf", "yd"), 3., 9.);
        near(Units::between("sy", "sf"), 18., 2.);
        near(Units::between("cy", "cf"), 270., 10.);
        near(Units::between("sq", "sf"), 100., 1.);
        near(Units::between("m", "lf"), 1., 0.3048);
        near(Units::between("m²", "sf"), 1., 0.09290304);
        near(Units::between("m3", "cy"), 1., 0.764554857984);
        near(Units::between("dozen", "ea"), 24., 2.);
        assert_eq!(Units::between("ea", "EA"), Units::Same);
        assert_eq!(Units::between("", "ea"), Units::Unknown);
        for (a, b) in [("box", "ea"), ("roll", "sf"), ("ea", "sf"), ("lf", "sf"), ("bf", "lf"), ("bag", "cy")] {
            assert_eq!(Units::between(a, b), Units::Differ, "{a} {b}");
        }
    }

    #[test]
    fn packages_need_a_stated_coverage() {
        let line = ("", "vapor barrier", "", "sf");
        let bare = offer(Origin::Master, "", "vapor barrier", "", "roll", 50.);
        assert_eq!(find(line, vec![bare]), [(Confidence::Likely, None)]);
        for text in ["vapor barrier 500 sq ft per roll", "vapor barrier covers 500 sq ft"] {
            let stated = offer(Origin::Master, "", text, "", "roll", 50.);
            assert_eq!(find(line, vec![stated]), [(Confidence::Likely, Some(0.1))], "{text}");
        }
        let dozen = offer(Origin::Master, "", "vapor barrier 500 sq ft per roll", "", "dozen", 50.);
        assert_eq!(find(line, vec![dozen]), [(Confidence::Likely, None)]);
        // A sheet size is not a statement of coverage.
        let sheet = offer(Origin::Master, "", "OSB 4x8x3/8", "", "ea", 20.);
        assert_eq!(find(("", "OSB 4x8x3/8", "", "sf"), vec![sheet])[0].1, None);
    }

    #[test]
    fn allowances_and_snapshots_are_never_exact() {
        let make = |origin| offer(origin, "GR-1", "gravel", "", "cy", 40.);
        let line = ("GR-1", "gravel", "", "cy");
        let hits = find(line, vec![make(Origin::Allowance), make(Origin::Saved("Old".into()))]);
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|h| h.0 == Confidence::Likely));
        let traits = Traits::read("GR-1", "gravel", "");
        let wanted = Wanted { traits: &traits, unit: "cy", manufacturer: "", own_code: true };
        assert!(Index::new(vec![make(Origin::Allowance)]).find(&wanted, false).is_empty());
        let mut dear = make(Origin::Project);
        dear.price = 44.;
        let index = Index::new(vec![make(Origin::Master), dear]);
        let hits = index.find(&wanted, false);
        assert_eq!(index.offers[hits[0].offer].origin, Origin::Master);
        assert!(hits[0].confidence == Confidence::Exact && !index.settled(&hits));
        assert!(index.settled(&hits[..1]) && !index.settled(&[]));
    }

    #[test]
    fn wall_areas_are_not_product_sizes() {
        let price = |unit| offer(Origin::Master, "", "fiberglass batts", "80 sq ft", unit, 1.);
        let line = |unit| ("", "fiberglass batts", "105.9 sq ft", unit);
        assert_eq!(find(line("sf"), vec![price("sf")])[0].0, Confidence::Likely);
        assert!(find(line("ea"), vec![price("ea")]).is_empty());
    }

    #[test]
    fn hostile_text_ends() {
        for text in ["", "####", "x x x", "1/0 x 5/", "999999999999999999 x", "2x", "..5.5.", "é×½″", "''''\"\"",
            "-&-&", "1'1'1'1'1'", "0/0/0", "no.no.no.", "type", "r-", "\u{1f600}2\u{1f600}x4", "2.²x"] {
            for repeat in [1, 300] {
                let text = text.repeat(repeat);
                let traits = Traits::read(&text, &text, &text);
                assert!(traits.words.len() <= TOKEN_LIMIT);
            }
        }
    }

    #[test]
    fn large_lists_stay_quick() {
        let offers: Vec<_> = (0..20_000)
            .map(|i| {
                let text = format!("Wall panel style {} white", i % 5000);
                offer(Origin::Master, &format!("P-{}", 1000 + i), &text, "4x8x1/2", "ea", 1. + i as f64)
            })
            .collect();
        let index = Index::new(offers);
        let start = std::time::Instant::now();
        let mut found = 0;
        for i in 0..10_000 {
            let traits = Traits::read(&format!("P-{}", 1000 + i), "Wall panel white", "4x8x1/2");
            let wanted = Wanted { traits: &traits, unit: "ea", manufacturer: "", own_code: true };
            let hits = index.find(&wanted, false);
            assert!(hits.len() <= HIT_LIMIT);
            found += usize::from(hits[0].confidence == Confidence::Exact && hits[0].offer == i);
        }
        assert_eq!(found, 10_000);
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
        println!("matched 10,000 lines with 20,000 prices in {:?}", start.elapsed());
    }
}
