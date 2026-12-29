//! Insulation values and materials given for the same assembly in more
//! than one place. Text can only be read by rules of thumb, so what it says
//! is always something to review and never a certain problem.
use super::{engine::*, words::*};
use crate::{insulation::type_signature, *};
use std::{collections::HashMap, ffi::CStr};

const R_PER_RSI: f64 = 5.678263;
const NAME_LIMIT: usize = 1000;

/// Parts of a house that notes describe without a named wall type.
const PARTS: [&str; 13] = [
    "exterior wall",
    "basement wall",
    "foundation wall",
    "crawl space wall",
    "knee wall",
    "crawl space",
    "vaulted ceiling",
    "cathedral ceiling",
    "ceiling",
    "attic",
    "roof",
    "slab",
    "rim joist",
];

const SHEATHING: [&str; 3] = ["osb", "plywood", "zip system"];
const STUDS: [&str; 4] = ["2x3", "2x4", "2x6", "2x8"];
const CLADDING: [&str; 9] = [
    "vinyl siding",
    "fiber cement",
    "cedar siding",
    "wood siding",
    "metal siding",
    "steel siding",
    "stucco",
    "brick",
    "stone veneer",
];

/// Lower case words with single spaces, so that names compare by content.
pub(super) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() || c == '.' {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    let mut out = out.trim_end().replace("fibre", "fiber");
    for (many, one) in [
        ("walls", "wall"),
        ("ceilings", "ceiling"),
        ("attics", "attic"),
        ("roofs", "roof"),
    ] {
        out = out.replace(many, one);
    }
    for depth in ["3", "4", "6", "8"] {
        out = out.replace(&format!("2 x {depth}"), &format!("2x{depth}"));
    }
    out
}

fn has_phrase(text: &str, phrase: &str) -> Option<usize> {
    text.match_indices(phrase).map(|m| m.0).find(|&at| {
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        edge(text[..at].chars().next_back()) && edge(text[at + phrase.len()..].chars().next())
    })
}

/// The number at the start of a text, and what follows it.
fn leading(text: &str) -> Option<(f64, &str)> {
    let end = text
        .bytes()
        .take_while(|b| b.is_ascii_digit() || *b == b'.')
        .count();
    let digits = text[..end].trim_end_matches('.');
    Some((digits.parse().ok()?, &text[digits.len()..]))
}

/// An insulation value as an R-value, and whether it was given as RSI.
fn value_at(text: &str) -> Option<(f64, bool, &str)> {
    let metric = text.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("rsi"));
    let rest = if metric {
        &text[3..]
    } else {
        text.strip_prefix(['R', 'r'])?
    };
    let rest = rest.trim_start_matches(['-', ' ', '\u{2011}']);
    let (number, after) = leading(rest)?;
    // "R12'" is a radius, and "R3a" is a room or a zone.
    if after.starts_with(|c: char| c.is_alphabetic() || matches!(c, '\'' | '"')) {
        return None;
    }
    let value = if metric { number * R_PER_RSI } else { number };
    (2. ..=120.)
        .contains(&value)
        .then_some((value, metric, after))
}

pub(super) fn r_values(text: &str) -> Vec<(f64, bool, usize)> {
    let mut found = vec![];
    let mut previous = ' ';
    for (at, c) in text.char_indices() {
        if matches!(c, 'R' | 'r') && !previous.is_alphanumeric() {
            if let Some((value, metric, rest)) = value_at(&text[at..]) {
                found.push((value, metric, text.len() - rest.len()));
            }
        }
        previous = c;
    }
    found
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= (0.04 * a.max(b)).max(0.6)
}

/// An R-value directly followed by an RSI value that is not the same.
pub(super) fn mismatched_pair(text: &str) -> Option<(f64, f64)> {
    let values = r_values(text);
    values.windows(2).find_map(|pair| {
        let [(a, false, end), (b, true, _)] = pair else {
            return None;
        };
        let next = text[*end..].find(['R', 'r'])?;
        let between = &text[*end..*end + next];
        let adjacent = between.len() <= 4 && between.chars().all(|c| " (/,=".contains(c));
        (adjacent && !close(*a, *b)).then_some((*a, *b / R_PER_RSI))
    })
}

/// What one place says about an assembly.
struct Source {
    place: String,
    target: Target,
    /// From wall types and saved assemblies rather than from text.
    stored: bool,
    values: Vec<f64>,
    /// Other values that also agree, such as a calculated total.
    totals: Vec<f64>,
    terms: [Vec<&'static str>; 3],
}

impl Source {
    fn agrees(&self, value: f64) -> bool {
        let sum: f64 = self.values.iter().sum();
        let mut known = self.values.iter().chain(&self.totals);
        close(sum, value) || known.any(|v| close(*v, value))
    }

    /// The main value of either one is found in the other.
    fn same_values(&self, other: &Self) -> bool {
        let top = |s: &Self| s.values.iter().copied().reduce(f64::max);
        match (top(self), top(other)) {
            (Some(a), Some(b)) => other.agrees(a) || self.agrees(b),
            _ => true,
        }
    }

    fn values(&self) -> String {
        let mut values = self.values.clone();
        values.sort_by(|a, b| b.total_cmp(a));
        values.dedup_by(|a, b| close(*a, *b));
        let text: Vec<_> = values
            .iter()
            .map(|v| format!("R-{}", (v * 10.).round() / 10.))
            .collect();
        text.join(" and ")
    }
}

fn terms(text: &str, cladding: bool) -> [Vec<&'static str>; 3] {
    let pick = |list: &[&'static str]| {
        list.iter()
            .copied()
            .filter(|t| has_phrase(text, t).is_some())
            .collect()
    };
    [
        pick(&STUDS),
        pick(&SHEATHING),
        if cladding { pick(&CLADDING) } else { vec![] },
    ]
}

/// Values and materials in the layers of a wall type or saved assembly.
fn stored_source(row: PlanRef<'_>, place: String, target: Target) -> Source {
    let mut values = vec![];
    let mut names = String::new();
    for layer in row.field(c"layers").children().take(64) {
        let name = string(layer.text(c"name"));
        let named = r_values(&name);
        let rsi = layer.num(c"rsi");
        // A typed R-value wins over one in the name, as in Wall Insulation.
        let typed = layer.num(c"r");
        if typed > 0. {
            if typed >= 2. {
                values.push(typed);
            }
        } else if let Some(first) = named.first() {
            values.push(first.0);
        } else if layer.flag(c"insulation") && rsi > 0. && rsi < 20. {
            values.push(rsi * R_PER_RSI);
        }
        names += &format!(" {} {} ,", plain(&name), string(layer.text(c"stud")));
    }
    let effective = [row, row.field(c"insulation")]
        .into_iter()
        .map(|r| r.num(c"effective"))
        .filter(|r| *r > 0. && *r < 20.)
        .map(|r| r * R_PER_RSI);
    let nominal = construction::nominal_total(row.field(c"layers")).0;
    Source {
        place,
        target,
        stored: true,
        values,
        totals: effective.chain((nominal > 0.).then_some(nominal)).collect(),
        terms: terms(&names, true),
    }
}

#[derive(Default)]
struct Assembly {
    name: String,
    sources: Vec<Source>,
}

fn differing(sources: &[Source], same: impl Fn(&Source, &Source) -> bool) -> Option<usize> {
    let base = sources.iter().position(|s| s.stored).unwrap_or(0);
    let first = sources.get(base)?;
    let direct = (0..sources.len()).find(|&i| i != base && !same(first, &sources[i]));
    direct.or_else(|| {
        (0..sources.len()).find(|&i| sources[..i].iter().any(|s| !same(s, &sources[i])))
    })
}

fn lines<'s>(sources: impl Iterator<Item = (&'s Source, String)>) -> String {
    let mut lines: Vec<String> = vec![];
    for (source, what) in sources.filter(|s| !s.1.is_empty()) {
        let line = format!("{what}: {}", source.place);
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    let more = lines.len().saturating_sub(8);
    lines.truncate(8);
    if more > 0 {
        lines.push(format!("and {} more", more));
    }
    lines.join("\n")
}

fn compare(check: &mut Check<'_>, key: &str, assembly: &Assembly) {
    let sources = &assembly.sources;
    let name = &assembly.name;
    if let Some(at) = differing(sources, Source::same_values) {
        check.add(
            ("insulation", &[&cstring(key)]),
            (Severity::Review, Category::Insulation),
            format!("Different insulation values for {name}"),
            sources[at].place.clone(),
            lines(sources.iter().map(|s| (s, s.values()))),
            sources[at].target.clone(),
        );
    }
    for (slot, what) in ["stud sizes", "sheathing", "siding"]
        .into_iter()
        .enumerate()
    {
        let same = |a: &Source, b: &Source| {
            let (a, b) = (&a.terms[slot], &b.terms[slot]);
            a.is_empty() || b.is_empty() || a.iter().any(|t| b.contains(t))
        };
        if let Some(at) = differing(sources, same) {
            check.add(
                ("material", &[&cstring(key), &cstring(what)]),
                (Severity::Review, Category::Materials),
                format!("Different {what} for {name}"),
                sources[at].place.clone(),
                lines(sources.iter().map(|s| (s, s.terms[slot].join(" and ")))),
                sources[at].target.clone(),
            );
        }
    }
}

/// Words that name an assembly, and the key it is kept under.
struct Name {
    phrase: String,
    key: String,
    stored: bool,
}

/// The one assembly a line of text is about, and the line without its name.
/// A line that names two assemblies could mean either, so it is left out.
fn subject<'n>(line: &str, names: &'n [Name]) -> Option<(&'n str, bool, String)> {
    let mut rest = line.to_owned();
    let mut found: Option<(&str, bool)> = None;
    for name in names {
        while let Some(at) = has_phrase(&rest, &name.phrase) {
            if found.is_some_and(|f| f.0 != name.key) {
                return None;
            }
            found = Some((&name.key, name.stored));
            rest.replace_range(at..at + name.phrase.len(), "|");
        }
    }
    found.map(|(name, stored)| (name, stored, rest))
}

/// Add construction assemblies. Walls share the entry of their wall type.
fn assemblies(plan: PlanRef<'_>, found: &mut HashMap<String, Assembly>, names: &mut Vec<Name>) {
    let types = plan.field(c"wallTypes");
    for row in plan.field(c"assemblies").children().take(NAME_LIMIT) {
        let (kind, mark) = (string(row.text(c"kind")), string(row.text(c"mark")));
        let name = string(construction::assembly_name(types, row));
        let called = short(&format!("{mark} {name}"), 60);
        let wall = kind == "wall";
        let mut key = plain(&name);
        if !usable(&key) {
            key = plain(&format!("{kind} {mark}"));
            if !usable(&key) {
                continue;
            }
        }
        let entry = found.entry(key.clone()).or_default();
        if entry.name.is_empty() {
            entry.name = called.clone();
            names.push(Name { phrase: key.clone(), key: key.clone(), stored: true });
        }
        if !wall {
            let place = format!("Assembly {called}");
            entry.sources.push(stored_source(row, place, Target::Assemblies));
        } else if entry.sources.is_empty() {
            let kind = types.find_id(row.text(c"typeId"));
            let place = format!("Wall type {name}");
            entry.sources.push(stored_source(kind, place, Target::WallTypes));
        }
        for line in string(row.text(c"description")).lines().take(20) {
            entry.sources.push(Source {
                place: format!("Description of assembly {called}"),
                target: Target::Assemblies,
                stored: false,
                values: r_values(line).iter().map(|v| v.0).collect(),
                totals: vec![],
                terms: terms(&plain(line), true),
            });
        }
        // Notes name an assembly by its mark, as in "Wall W1". A roof marked
        // R12 would read as an R-value.
        if mark.contains(|c: char| c.is_ascii_digit()) && r_values(&mark).is_empty() {
            for phrase in [format!("{kind} {mark}"), format!("{kind} type {mark}"), format!("assembly {mark}")] {
                let phrase = plain(&phrase);
                if phrase != key {
                    names.push(Name { phrase, key: key.clone(), stored: true });
                }
            }
        }
    }
}

/// A name such as "W1" would match too much other text.
fn usable(key: &str) -> bool {
    key.len() >= 5 && key.contains(|c: char| c.is_alphabetic())
}

fn duplicate_types(check: &mut Check<'_>) {
    let plan = check.plan;
    let mut first: HashMap<String, PlanRef<'_>> = HashMap::new();
    for kind in check.rows(c"wallTypes") {
        let name = plain(&string(kind.text(c"name")));
        let result = kind.field(c"insulation");
        if result.num(c"effective") > 0.
            && result.text(c"layerCheck") != type_signature(kind).as_c_str()
        {
            check.add(
                ("insulation-stale", &[kind.id()]),
                (Severity::Review, Category::Insulation),
                "Insulation result is out of date".into(),
                format!("Wall type {}", string(kind.text(c"name"))),
                "The layers changed after the result was attached. Run Wall Insulation again."
                    .into(),
                Target::WallTypes,
            );
        }
        let Some(other) = first.get(&name) else {
            first.insert(name, kind);
            continue;
        };
        if type_signature(*other) != type_signature(kind) {
            check.add(
                ("wall-type-name", &[other.id(), kind.id()]),
                (Severity::Review, Category::Materials),
                "Two wall types share a name but have different layers".into(),
                format!("Wall type {}", string(kind.text(c"name"))),
                "Notes and schedules cannot tell them apart. Rename one of them.".into(),
                Target::WallTypes,
            );
        }
    }
    let look = |m: PlanRef<'_>| {
        [c"color", c"texture"]
            .into_iter()
            .fold(0, |h, key| m.field(key).stamp(h))
    };
    let mut first: HashMap<String, PlanRef<'_>> = HashMap::new();
    for material in plan.field(c"customMaterials").children().take(ROW_LIMIT) {
        let name = plain(&string(material.text(c"name")));
        if name.is_empty() {
            continue;
        }
        let Some(other) = first.get(&name) else {
            first.insert(name, material);
            continue;
        };
        if look(*other) != look(material) {
            check.add(
                ("material-name", &[other.id(), material.id()]),
                (Severity::Review, Category::Materials),
                "Two materials share a name but look different".into(),
                string(material.text(c"name")),
                "Material lists cannot tell them apart. Rename one of them.".into(),
                Target::Nowhere,
            );
        }
    }
}

pub(super) fn run<'a>(check: &mut Check<'a>, texts: &[Words<'a>]) {
    duplicate_types(check);
    let plan = check.plan;
    let mut found: HashMap<String, Assembly> = HashMap::new();
    let mut names: Vec<Name> = vec![];
    for (rows, what) in [
        (plan.field(c"wallTypes"), "Wall type"),
        (
            plan.settings().field(c"insulationAssemblies"),
            "Saved assembly",
        ),
    ] {
        for row in rows.children().take(NAME_LIMIT) {
            let name = string(row.text(c"name"));
            let key = plain(&name);
            if !usable(&key) {
                continue;
            }
            let entry = found.entry(key.clone()).or_default();
            if entry.name.is_empty() {
                entry.name = short(&name, 60);
                names.push(Name { phrase: key.clone(), key, stored: true });
            }
            entry
                .sources
                .push(stored_source(row, format!("{what} {name}"), Target::WallTypes));
        }
    }
    assemblies(plan, &mut found, &mut names);
    for part in PARTS {
        if !found.contains_key(part) {
            names.push(Name { phrase: part.to_owned(), key: part.to_owned(), stored: false });
        }
    }
    // Longer names first, so "vaulted ceiling" is not read as "ceiling".
    names.sort_by_key(|n| std::cmp::Reverse(n.phrase.len()));
    for words in texts {
        if check.late() {
            return;
        }
        let text = string(words.text);
        if let Some((r, rsi)) = mismatched_pair(&text) {
            let [home, id] = words.ids();
            check.add(
                ("r-and-rsi", &[home, id]),
                (Severity::Review, Category::Insulation),
                format!(
                    "R-{r} and RSI {} are not the same",
                    (rsi * 100.).round() / 100.
                ),
                words.place(check),
                format!(
                    "R-{r} is RSI {:.2}. Text: {}",
                    r / R_PER_RSI,
                    short(&text, 160)
                ),
                words.target(),
            );
        }
        let title = match words.home {
            Home::Detail(row) | Home::Section(row) => plain(&string(row.text(c"name"))),
            _ => String::new(),
        };
        for line in text.lines().take(200) {
            let clean = plain(line);
            // Remodel notes give one value for old walls and one for new.
            if has_phrase(&clean, "existing").is_some() {
                continue;
            }
            let values: Vec<f64> = r_values(line).iter().map(|v| v.0).collect();
            let subject = subject(&clean, &names).or_else(|| {
                // A line in the detail of an assembly is about that assembly.
                let own = names.iter().find(|n| n.stored && n.phrase == title)?;
                Some((own.key.as_str(), true, clean.clone()))
            });
            let Some((name, stored, rest)) = subject else {
                continue;
            };
            let mut terms = terms(&rest, stored);
            if !stored && name != "exterior wall" {
                terms = Default::default();
            }
            if values.is_empty() && terms.iter().all(Vec::is_empty) {
                continue;
            }
            let entry = found.entry(name.to_owned()).or_insert_with(|| Assembly {
                name: name.to_owned(),
                sources: vec![],
            });
            if entry.sources.len() < 200 {
                entry.sources.push(Source {
                    place: words.place(check),
                    target: words.target(),
                    stored: false,
                    values,
                    totals: vec![],
                    terms,
                });
            }
        }
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    for (key, assembly) in &found {
        compare(check, key, assembly);
    }
}
