//! What the Property Inspector dialog needs from live macros: the properties
//! of one object with their present values, and a label builder that writes
//! the expression. Values and expressions use the same evaluator as notes.
use super::{
    evaluate::{Fault, Value},
    explained,
    language::{Expr, Op},
    objects::{offered, schedule_key, Kind, Record, Thing, World, PROPERTIES, SCHEDULES},
    *,
};

/// Most properties one label can use.
pub(crate) const MAX_PIECES: usize = 64;
/// Longest text typed around them, in UTF-16 units.
pub(crate) const MAX_LABEL: usize = 4000;
/// Most objects listed at once by Choose Object.
pub(crate) const MAX_LISTED: usize = 2000;

/// Groups of the property list, in display order.
pub(crate) const TOPICS: [&str; 8] = [
    "General",
    "Size",
    "Location",
    "Construction",
    "Framing",
    "Finishes",
    "Schedule",
    "Project",
];

fn topic(name: &str) -> usize {
    let framing = ["rough_", "header", "framing", "footing", "floor_framing", "ceiling_framing"];
    match name {
        _ if framing.iter().any(|start| name.starts_with(start)) => 4,
        "king_studs" | "jack_studs" | "trusses" => 4,
        "size" | "width" | "height" | "depth" | "length" | "thickness" | "area"
        | "standard_area" | "perimeter" | "dimensions" | "dimension1" | "dimension2"
        | "ceiling_height" | "volume" => 1,
        "floor" | "room" | "wall" | "location" | "exterior" | "sill" | "head" | "elevation"
        | "floor_elevation" | "ceiling_elevation" => 2,
        "type" | "style" | "swing" | "glass" | "tempered" | "egress" | "fire_door"
        | "u_factor" | "layers" | "pitch" | "role" | "material" | "assembly" | "r_value" => 3,
        "base_trim" | "crown_trim" => 5,
        _ if name.ends_with("_finish") => 5,
        "mark" | "notes" => 6,
        _ => 0,
    }
}

/// What a value is, which decides the ways it can be written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sort {
    Words,
    Flag,
    Number,
    Length,
    Area,
    Volume,
    List,
}

impl Sort {
    fn of(value: &Value<'_>) -> Self {
        match value {
            Value::Flag(_) => Self::Flag,
            Value::Number(_) => Self::Number,
            Value::Measure(_, 1) => Self::Length,
            Value::Measure(_, 2) => Self::Area,
            Value::Measure(..) => Self::Volume,
            Value::List(_) => Self::List,
            _ => Self::Words,
        }
    }

    fn unit(self, name: &str, units: i32) -> &'static str {
        let metric = units >= MM;
        match self {
            Self::Length => match units {
                INCHES => "in",
                MM => "mm",
                CM => "cm",
                METERS => "m",
                _ => "ft, in",
            },
            Self::Area if metric => "sq m",
            Self::Area => "sq ft",
            Self::Volume if metric => "cu m",
            Self::Volume => "cu ft",
            Self::Number if name == "pitch" => "in 12",
            Self::Flag => "Yes or No",
            _ => "",
        }
    }

    /// Whether letters can be changed to capitals.
    pub(crate) fn has_case(self) -> bool {
        matches!(self, Self::Words | Self::Flag | Self::List)
    }
    pub(crate) fn measured(self) -> bool {
        matches!(self, Self::Length | Self::Area | Self::Volume)
    }
}

/// One property of the object in the dialog.
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) topic: usize,
    /// None if this object has no such value.
    pub(crate) value: Option<String>,
    pub(crate) sort: Sort,
    pub(crate) unit: &'static str,
}

impl Entry {
    pub(crate) fn matches(&self, words: &str) -> bool {
        let text = format!(
            "{} {} {}",
            self.label,
            self.name.replace('_', " "),
            TOPICS[self.topic]
        )
        .to_lowercase();
        words.to_lowercase().split_whitespace().all(|w| text.contains(w))
    }
}

/// Type and ID, as a label stores the object it points to.
pub(crate) type Target = (CString, CString);

/// Where a property is read from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Place {
    Object(Target),
    /// Another object found through this one, such as the wall of a door.
    Through(Target, &'static str),
    /// A schedule by its short name, and a mark.
    Row(&'static str, String),
    Project,
}

impl Place {
    /// The object whose change of place or size this follows.
    pub(crate) fn root(&self) -> Option<&Target> {
        match self {
            Self::Object(target) | Self::Through(target, _) => Some(target),
            _ => None,
        }
    }

    /// The expression for one property. Properties of the main object need
    /// no name in front, so the text can point at another object later.
    fn read(&self, name: &str, main: Option<&Target>) -> Expr {
        let fixed = |target: &Target| {
            Expr::call("object", vec![Expr::text(target.1.to_string_lossy())])
        };
        let base = match self {
            Self::Object(target) if Some(target) == main => return Expr::Name(name.into()),
            Self::Object(target) => fixed(target),
            Self::Through(target, path) if Some(target) == main => Expr::Name((*path).into()),
            Self::Through(target, path) => fixed(target).member(path, Vec::new()),
            Self::Row(key, mark) => {
                Expr::call("schedule", vec![Expr::text(*key), Expr::text(mark.as_str())])
            }
            Self::Project => Expr::Name("project".into()),
        };
        base.member(name, Vec::new())
    }
}

enum Found<'a> {
    Thing(Thing<'a>),
    Row(Record),
}

/// Objects offered by Choose Object: label and plan collection.
pub(crate) const COLLECTIONS: [(&CStr, &CStr); 12] = [
    (c"Doors", c"openings"),
    (c"Windows", c"openings"),
    (c"Walls", c"walls"),
    (c"Rooms", c"roomTags"),
    (c"Cabinets", c"objects"),
    (c"Furniture, fixtures and other objects", c"objects"),
    (c"Roof planes", c"roofPlanes"),
    (c"Slabs", c"slabs"),
    (c"Beams", c"beams"),
    (c"Stairs", c"stairs"),
    (c"Framing members", c"framingMembers"),
    (c"Notes", c"annotations"),
];

/// Schedules offered by Choose Object, by short name and label.
pub(crate) fn schedules() -> impl Iterator<Item = (&'static str, &'static str)> {
    SCHEDULES.iter().map(|&(short, _, label)| (short, label))
}

/// Text that a macro can be part of or describe.
pub(crate) fn is_note(row: PlanRef<'_>) -> bool {
    matches!(
        row.text(c"kind").to_bytes(),
        b"text" | b"note" | b"callout" | b"label"
    )
}

/// The plan as live macros see it, for one macro book and one text.
pub(crate) struct View<'a>(World<'a>);

impl<'a> View<'a> {
    pub(crate) fn new(
        plan: PlanRef<'a>,
        macros: PlanRef<'a>,
        level: &'a CStr,
        note: PlanRef<'a>,
        bound: PlanRef<'a>,
        session: &Session,
    ) -> Self {
        Self(World {
            plan,
            lib: catalog(),
            macros,
            level,
            note,
            bound,
            fixed: None,
            session: session.renewed(),
        })
    }

    /// Fresh limits for the next value.
    fn world(&self) -> World<'a> {
        World {
            fixed: None,
            session: self.0.session.renewed(),
            ..self.0
        }
    }

    fn object(&self, (kind, id): &Target) -> Result<Thing<'a>, Fault> {
        let mut target = json::Owned::empty_object();
        write_target(target.edit(), kind, id);
        self.0.linked(target.view())
    }

    fn find(&self, place: &Place) -> Result<Found<'a>, Fault> {
        let world = self.world();
        Ok(match place {
            Place::Object(target) => Found::Thing(self.object(target)?),
            Place::Through(target, path) => match world.property(&self.object(target)?, path)? {
                Value::Thing(thing) => Found::Thing(thing),
                _ => return Err(Fault::Unavailable((*path).into())),
            },
            Place::Row(short, mark) => {
                let row = match schedule_key(short) {
                    Some(key) => world.record(key, mark)?,
                    None => None,
                };
                Found::Row(row.ok_or_else(|| Fault::MissingRow(mark.clone()))?)
            }
            Place::Project => Found::Thing(world.project()),
        })
    }

    /// "Door", "Cabinet", "Wall" and so on.
    fn word(&self, thing: &Thing<'a>) -> String {
        if thing.kind == Kind::Object && !cabinet_spec(self.0.lib, thing.row).is_null() {
            return "Cabinet".into();
        }
        match self.world().property(thing, "kind") {
            Ok(Value::Text(word)) => word,
            _ => thing.kind.label().into(),
        }
    }

    /// A short name such as "Door: 3068".
    pub(crate) fn title(&self, place: &Place) -> String {
        if let Place::Row(short, mark) = place {
            let schedule = schedules().find(|(s, _)| s == short).map_or("", |(_, l)| l);
            return clipped(&format!("Schedule row: {mark} ({schedule})"), 90);
        }
        match self.find(place) {
            Ok(Found::Thing(thing)) if thing.kind == Kind::Project => "Project".into(),
            Ok(Found::Thing(thing)) => {
                let word = self.word(&thing);
                match self.world().display(&thing) {
                    Ok(name) if !name.trim().is_empty() && name != word => {
                        clipped(&format!("{word}: {name}"), 90)
                    }
                    _ => word,
                }
            }
            _ => "Deleted object".into(),
        }
    }

    /// Other objects and rows that belong with this one.
    pub(crate) fn links(&self, target: &Target) -> Vec<Place> {
        let Ok(thing) = self.object(target) else {
            return Vec::new();
        };
        let mut out: Vec<Place> = Vec::new();
        for path in ["wall", "room", "floor", "assembly"] {
            let place = Place::Through(target.clone(), path);
            // The room of a door is only a name, so it is found below.
            if self.find(&place).is_ok() {
                out.push(place);
            }
        }
        let world = self.world();
        let row = thing.row;
        let wall = match thing.kind {
            Kind::Opening => world.plan.field(c"walls").find_id(row.text(c"wallId")),
            Kind::Wall => row,
            _ => PlanRef::empty(),
        };
        if !wall.is_null() {
            let along = match thing.kind {
                Kind::Opening => row.num(c"offset"),
                _ => length(wall.direction()) * 0.5,
            };
            let across = unit(wall.direction());
            let away = mul(v(-across.y, across.x), wall.num(c"thickness") * 0.5 + 3.);
            for side in [1., -1.] {
                let at = add(wall.along(along), mul(away, side));
                let Some(room) = world.room_at(wall.text(c"levelId"), at) else {
                    continue;
                };
                let room = Place::Object((c"room".into(), room.row.id().into()));
                if room.root().is_some_and(|(_, id)| !id.is_empty()) && !out.contains(&room) {
                    out.push(room);
                }
            }
        }
        out.extend(self.own_row(&thing));
        out
    }

    /// The schedule row that lists an object, if its mark finds it again.
    fn own_row(&self, thing: &Thing<'a>) -> Option<Place> {
        let world = self.world();
        let row = thing.row;
        let mark = |world: &World<'a>| match world.property(thing, "mark") {
            Ok(Value::Text(mark)) => Some(mark),
            _ => None,
        };
        let (short, mark) = match thing.kind {
            Kind::Opening if row.is(c"kind", c"window") => ("window", mark(&world)?),
            Kind::Opening => ("door", mark(&world)?),
            Kind::Wall => ("wall", mark(&world)?),
            Kind::Room => ("room", mark(&world)?),
            Kind::Object if !cabinet_spec(world.lib, row).is_null() => {
                let lookup = SurfaceLookup {
                    plan: world.plan,
                    library: world.lib,
                    loaded: world.lib,
                };
                let code = CabinetUnit::read(lookup, row).label();
                // Cabinets of one size can have several finishes. Then the
                // mark alone does not say which row is meant.
                let rows = world.marks(c"cabinet-schedule");
                let code = code.to_string_lossy().into_owned();
                let same = |(mark, _): &&(String, String)| mark.eq_ignore_ascii_case(&code);
                if rows.iter().filter(same).count() != 1 {
                    return None;
                }
                ("cabinet", code)
            }
            Kind::Other if row.is(c"kind", c"note") => {
                let number = annotation_numbers(world.plan).view().num(row.id());
                (number > 0.).then_some(("note", format!("{number:.0}")))?
            }
            _ => return None,
        };
        let place = Place::Row(short, mark);
        self.find(&place).is_ok().then_some(place)
    }

    /// The object a text points to, by its link or its arrow.
    pub(crate) fn pointed(&self) -> Option<Target> {
        let thing = self.world().subject().ok()?;
        let link = self.0.note.field(c"target");
        let id = thing.row.id();
        if id.is_empty() {
            return None;
        }
        if link.id() == id {
            let (group, _) = target_row(self.0.plan, link)?;
            return Some((type_for_group(group).into(), id.into()));
        }
        let kind = match thing.kind {
            Kind::Opening => c"opening",
            Kind::Wall => c"wall",
            Kind::Room => c"room",
            Kind::Object => c"object",
            _ => return None,
        };
        Some((kind.into(), id.into()))
    }

    /// Whether the plan holds this object and a label can point to it.
    pub(crate) fn can_label(&self, target: &Target) -> bool {
        target.0.as_c_str() != c"annotation" && self.object(target).is_ok()
    }

    /// The floor an object is on.
    pub(crate) fn floor_of(&self, target: &Target) -> Option<CString> {
        match self.find(&Place::Through(target.clone(), "floor")) {
            Ok(Found::Thing(floor)) => Some(floor.row.id().into()),
            _ => None,
        }
    }

    /// Objects of one row of COLLECTIONS, up to one more than MAX_LISTED.
    pub(crate) fn listed(&self, collection: usize) -> Vec<Place> {
        let Some(&(label, group)) = COLLECTIONS.get(collection) else {
            return Vec::new();
        };
        let lib = self.0.lib;
        self.0
            .plan
            .field(group)
            .children()
            .filter(|row| !row.id().is_empty())
            .filter(|&row| match label.to_bytes() {
                b"Doors" => !row.is(c"kind", c"window"),
                b"Windows" => row.is(c"kind", c"window"),
                b"Cabinets" => !cabinet_spec(lib, row).is_null(),
                b"Notes" => is_note(row),
                _ => group != c"objects" || cabinet_spec(lib, row).is_null(),
            })
            .take(MAX_LISTED + 1)
            .map(|row| Place::Object((type_for_group(group).into(), row.id().into())))
            .collect()
    }

    /// Marks of one schedule, each with a short description.
    pub(crate) fn schedule_marks(&self, short: &str) -> Vec<(String, String)> {
        schedule_key(short).map_or_else(Vec::new, |key| self.world().marks(key))
    }

    /// Every property of an object, or why it has none.
    pub(crate) fn entries(&self, place: &Place) -> Result<Vec<Entry>, String> {
        let units = plan_units(self.0.plan);
        let entry = |name: &str, label: String, topic, value: Result<Value<'a>, Fault>| {
            let sort = value.as_ref().map_or(Sort::Words, Sort::of);
            let value = value.and_then(|value| self.world().words(&value)).ok();
            Entry {
                name: name.to_owned(),
                label,
                topic,
                value,
                sort,
                unit: sort.unit(name, units),
            }
        };
        Ok(match self.find(place).map_err(|fault| fault.explain())? {
            Found::Thing(thing) => {
                let note = is_text(&thing);
                offered(thing.kind)
                    .filter(|p| !(note && p.name == "label"))
                    // The project has one name, listed as Project name.
                    .filter(|p| !(thing.kind == Kind::Project && p.name == "name"))
                    .map(|p| {
                        let label = if note && p.name == "name" { "Text" } else { p.label };
                        let topic = if thing.kind == Kind::Project { 7 } else { topic(p.name) };
                        let value = self.world().property(&thing, p.name);
                        entry(p.name, label.into(), topic, value)
                    })
                    .collect()
            }
            Found::Row(record) => {
                let columns = self.world().columns(record.key, &record.mark());
                columns
                    .iter()
                    .filter(|(name, _)| !matches!(name.as_str(), "id" | "hint"))
                    .filter(|(name, _)| is_word(name))
                    .map(|(name, _)| {
                        let own = PROPERTIES.iter().any(|p| p.name == name);
                        let topic = if own { topic(name) } else { 6 };
                        let value = self.world().record_field(&record, name);
                        entry(name, column_label(name), topic, value)
                    })
                    .collect()
            }
        })
    }

    /// The text an expression gives now, or a sentence on what is wrong.
    pub(crate) fn preview(&self, name: &CStr, source: &str) -> String {
        problem(source).unwrap_or_else(|| explained(&self.world(), name, &c_text(source)))
    }
}

/// Whether a schedule column can be written after a period.
fn is_word(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|c| c == b'_' || c.is_ascii_alphabetic())
        && bytes.all(|c| c == b'_' || c.is_ascii_alphanumeric())
}

/// "Wall finish" for `wallFinish`, or the usual name of the property.
fn column_label(name: &str) -> String {
    let usual = match name {
        "qty" | "count" | "total" => "Quantity",
        "no" => "Number",
        "ufactor" => "U-factor",
        "ref" => "Reference",
        _ => match PROPERTIES.iter().find(|p| p.name == name) {
            Some(p) => p.label,
            None => {
                let mut label = String::new();
                for c in name.chars() {
                    if label.is_empty() {
                        label.push(c.to_ascii_uppercase());
                    } else if c == '_' {
                        label.push(' ');
                    } else {
                        if c.is_ascii_uppercase() {
                            label.push(' ');
                        }
                        label.push(c.to_ascii_lowercase());
                    }
                }
                return label;
            }
        },
    };
    usual.into()
}

fn is_text(thing: &Thing<'_>) -> bool {
    thing.kind == Kind::Other && is_note(thing.row)
}

impl<'a> World<'a> {
    /// The words of a note and what sort of note it is. None for a property
    /// or an object that has nothing special about it.
    pub(super) fn note_property(
        &self,
        thing: &Thing<'a>,
        name: &str,
    ) -> Option<Result<Value<'a>, Fault>> {
        if !is_text(thing) {
            return None;
        }
        let row = thing.row;
        Some(match name {
            "kind" => Ok(Value::Text(
                match row.text(c"kind").to_bytes() {
                    b"callout" => "Callout",
                    b"label" => "Label",
                    b"note" => "Note",
                    _ => "Text",
                }
                .into(),
            )),
            "name" | "label" if row.text(c"text").is_empty() => {
                Err(Fault::Unavailable("text".into()))
            }
            "name" | "label" => {
                let (text, tokens) =
                    expanded_note(self.plan, row, self.macros, self.session.clone());
                let search = 1 + self.macros.count().max(0) as usize / 32;
                self.session
                    .spend(tokens * search + text.len() / 32)
                    .map(|()| Value::Text(text))
            }
            _ => return None,
        })
    }
}

/// One way to write a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shape {
    /// As the plan shows it.
    Plan,
    FeetInches,
    Inches,
    Decimal(&'static str),
    /// List items on separate lines.
    Lines,
}

const LENGTHS: [(&str, Shape); 8] = [
    ("Plan units", Shape::Plan),
    ("Feet and inches", Shape::FeetInches),
    ("Inches", Shape::Inches),
    ("Decimal inches", Shape::Decimal("in")),
    ("Decimal feet", Shape::Decimal("ft")),
    ("Millimeters", Shape::Decimal("mm")),
    ("Centimeters", Shape::Decimal("cm")),
    ("Meters", Shape::Decimal("m")),
];
const AREAS: [(&str, Shape); 3] = [
    ("Plan units", Shape::Plan),
    ("Square feet", Shape::Decimal("sq ft")),
    ("Square meters", Shape::Decimal("sq m")),
];
const VOLUMES: [(&str, Shape); 4] = [
    ("Plan units", Shape::Plan),
    ("Cubic feet", Shape::Decimal("cu ft")),
    ("Cubic yards", Shape::Decimal("cu yd")),
    ("Cubic meters", Shape::Decimal("cu m")),
];
const NUMBERS: [(&str, Shape); 2] = [
    ("As it is", Shape::Plan),
    ("Fixed rounding", Shape::Decimal("")),
];
const LISTS: [(&str, Shape); 2] = [("On one line", Shape::Plan), ("One per line", Shape::Lines)];
const WORDS: [(&str, Shape); 1] = [("As it is", Shape::Plan)];

const FRACTIONS: [(&str, u8); 7] = [
    ("Whole inches", 1),
    ("1/2 inch", 2),
    ("1/4 inch", 4),
    ("1/8 inch", 8),
    ("1/16 inch", 16),
    ("1/32 inch", 32),
    ("1/64 inch", 64),
];
const DECIMALS: [(&str, u8); 5] = [
    ("Whole numbers", 0),
    ("1 decimal", 1),
    ("2 decimals", 2),
    ("3 decimals", 3),
    ("4 decimals", 4),
];

pub(crate) const ROUNDING: [&str; 3] = ["To the nearest", "Up", "Down"];
pub(crate) const CASES: [&str; 4] = ["As it is", "ALL CAPITALS", "all small letters", "First letter capital"];

/// The simple choices for one inserted property.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Format {
    pub(crate) shape: Shape,
    /// The nearest 1/n inch, or decimals.
    pub(crate) precision: u8,
    /// Index in ROUNDING and in CASES.
    pub(crate) rounding: usize,
    pub(crate) case: usize,
    pub(crate) before: String,
    pub(crate) after: String,
    pub(crate) unit: bool,
    /// Show nothing when the object has no such value.
    pub(crate) optional: bool,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            shape: Shape::Plan,
            precision: 0,
            rounding: 0,
            case: 0,
            before: String::new(),
            after: String::new(),
            unit: true,
            optional: false,
        }
    }
}

impl Format {
    pub(crate) fn shapes(sort: Sort) -> &'static [(&'static str, Shape)] {
        match sort {
            Sort::Length => &LENGTHS,
            Sort::Area => &AREAS,
            Sort::Volume => &VOLUMES,
            Sort::Number => &NUMBERS,
            Sort::List => &LISTS,
            Sort::Words | Sort::Flag => &WORDS,
        }
    }

    pub(crate) fn precisions(&self) -> &'static [(&'static str, u8)] {
        match self.shape {
            Shape::FeetInches | Shape::Inches => &FRACTIONS,
            Shape::Decimal(_) => &DECIMALS,
            Shape::Plan | Shape::Lines => &[],
        }
    }

    /// Change the shape and start from its usual precision.
    pub(crate) fn reshape(&mut self, shape: Shape) {
        self.shape = shape;
        self.precision = match shape {
            Shape::FeetInches | Shape::Inches => 16,
            Shape::Decimal("mm" | "") => 0,
            Shape::Decimal(_) => 2,
            Shape::Plan | Shape::Lines => 0,
        };
        if self.precisions().is_empty() {
            self.rounding = 0;
        }
    }

    /// Whether the choice between a value with and without its unit applies.
    pub(crate) fn has_unit(&self, sort: Sort) -> bool {
        sort.measured() && self.shape != Shape::FeetInches
    }

    /// The property as one value, before any text around it.
    fn value(&self, base: Expr, sort: Sort) -> Expr {
        let number = |n: u8| Expr::Number(f64::from(n));
        let round = ["round", "ceil", "floor"][self.rounding.min(2)];
        let bare = !self.unit && self.has_unit(sort);
        let value = match self.shape {
            Shape::Plan if bare => Expr::call("plain", vec![base]),
            Shape::Plan => base,
            Shape::Lines => Expr::call("join", vec![base, Expr::text("\n"), Expr::text("- ")]),
            Shape::FeetInches | Shape::Inches => {
                let steps = self.precision.max(1);
                let length = if self.rounding == 0 {
                    base
                } else {
                    let inches = Expr::call("to_in", vec![base]);
                    let count = Expr::binary(Op::Multiply, inches, number(steps));
                    Expr::binary(Op::Divide, Expr::call(round, vec![count]), number(steps))
                };
                let name = match self.shape {
                    Shape::FeetInches => "feet_inches",
                    _ if bare => "fraction",
                    _ => "inches",
                };
                Expr::call(name, vec![length, number(steps)])
            }
            Shape::Decimal("") => Expr::call(round, vec![base, number(self.precision)]),
            Shape::Decimal(unit) if self.rounding == 0 && !bare => {
                Expr::call("format", vec![base, Expr::text(unit), number(self.precision)])
            }
            Shape::Decimal(unit) => {
                let plain = Expr::call(&format!("to_{}", unit.replace(' ', "_")), vec![base]);
                let shown = Expr::call(round, vec![plain, number(self.precision)]);
                if bare {
                    shown
                } else {
                    let shown = Expr::call("to_s", vec![shown]);
                    Expr::binary(Op::Add, shown, Expr::text(format!(" {unit}")))
                }
            }
        };
        match self.case {
            1..=3 if sort.has_case() => {
                Expr::call(["upper", "lower", "capitalize"][self.case - 1], vec![value])
            }
            _ => value,
        }
    }

    fn parts(&self, base: Expr, sort: Sort) -> Vec<Expr> {
        let value = self.value(base.clone(), sort);
        let around = !(self.before.is_empty() && self.after.is_empty());
        let text = |s: &String| Expr::text(s.as_str());
        if !self.optional {
            return if around {
                vec![text(&self.before), value, text(&self.after)]
            } else {
                vec![value]
            };
        }
        let nothing = || Expr::text("");
        // The words around a value go away with it. They are added as text,
        // since "3" + 36" would otherwise be a sum.
        let shown = if around {
            let mut shown = Expr::call("to_s", vec![value]);
            if !self.before.is_empty() {
                shown = Expr::binary(Op::Add, text(&self.before), shown);
            }
            if !self.after.is_empty() {
                shown = Expr::binary(Op::Add, shown, text(&self.after));
            }
            Expr::choose(Expr::call("empty", vec![base]), nothing(), shown)
        } else {
            value
        };
        vec![Expr::call("try", vec![shown, nothing()])]
    }
}

/// One property inserted in the label. The text shows its token.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub(crate) place: Place,
    pub(crate) name: String,
    pub(crate) sort: Sort,
    pub(crate) token: String,
    pub(crate) format: Format,
}

enum Part<'t> {
    Text(&'t str),
    Piece(usize),
}

/// Typed text with properties between.
#[derive(Default)]
pub(crate) struct Label {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) text: String,
}

impl Label {
    /// Add a property and return the token to insert in the text. Tokens are
    /// unique, so the same property can be used twice in different formats.
    pub(crate) fn add(&mut self, place: Place, entry: &Entry, of: Option<&str>) -> Option<&str> {
        // Properties deleted from the text make room for new ones.
        if self.pieces.len() >= MAX_PIECES {
            let used = self.used();
            let mut index = 0;
            self.pieces.retain(|_| {
                index += 1;
                used.contains(&(index - 1))
            });
        }
        if self.pieces.len() >= MAX_PIECES {
            return None;
        }
        let safe = |s: &str| clipped(s, 40).replace(['[', ']'], " ");
        let title = match of {
            Some(of) => format!("{} {}", safe(of), safe(&entry.label)),
            None => safe(&entry.label),
        };
        let token = (1..=MAX_PIECES + 1)
            .map(|n| match n {
                1 => format!("[{title}]"),
                n => format!("[{title} {n}]"),
            })
            // Text that already looks like this token stays plain text.
            .find(|t| !self.text.contains(t.as_str()) && self.pieces.iter().all(|p| p.token != *t))?;
        self.pieces.push(Piece {
            place,
            name: entry.name.clone(),
            sort: entry.sort,
            token,
            format: Format::default(),
        });
        self.pieces.last().map(|p| p.token.as_str())
    }

    fn parts(&self) -> Vec<Part<'_>> {
        let mut out = Vec::new();
        let (mut start, mut at) = (0, 0);
        while let Some(next) = self.text[at..].find('[') {
            at += next;
            let rest = &self.text[at..];
            match self.pieces.iter().position(|p| rest.starts_with(&p.token)) {
                Some(index) => {
                    if start < at {
                        out.push(Part::Text(&self.text[start..at]));
                    }
                    out.push(Part::Piece(index));
                    at += self.pieces[index].token.len();
                    start = at;
                }
                None => at += 1,
            }
        }
        if start < self.text.len() {
            out.push(Part::Text(&self.text[start..]));
        }
        out
    }

    /// Properties that are still in the text, in order.
    pub(crate) fn used(&self) -> Vec<usize> {
        let mut used = Vec::new();
        for part in self.parts() {
            if let Part::Piece(index) = part {
                if !used.contains(&index) {
                    used.push(index);
                }
            }
        }
        used
    }

    /// The object the macro follows: that of the first property with one.
    pub(crate) fn main(&self) -> Option<&Target> {
        self.used().into_iter().find_map(|i| self.pieces[i].place.root())
    }

    pub(crate) fn source(&self) -> String {
        let main = self.main();
        let mut parts = Vec::new();
        for part in self.parts() {
            match part {
                Part::Text(text) => parts.push(Expr::text(text)),
                Part::Piece(index) => {
                    let piece = &self.pieces[index];
                    let base = piece.place.read(&piece.name, main);
                    parts.extend(piece.format.parts(base, piece.sort));
                }
            }
        }
        // One property alone stays a value that other macros can count with.
        match parts.as_slice() {
            [only] => only.source(),
            _ => Expr::joined(parts).source(),
        }
    }
}

/// A new macro row for this expression. With an object, it always describes
/// that one. Otherwise it describes what each text points to.
pub(crate) fn live_draft(book: &MacroBook, object: Option<&Target>) -> Option<MacroDraft> {
    let mut draft = book.draft(15, None)?;
    let mut item = draft.item.edit();
    item.set_flag(LIVE, true);
    if let Some((kind, id)) = object {
        item.replace_object(OBJECT);
        write_target(item.field(OBJECT), kind, id);
    }
    Some(draft)
}

/// A blank text that points to an object, to preview a macro with.
pub(crate) fn sample_text(object: Option<&Target>) -> json::Owned {
    let mut note = json::Owned::empty_object();
    if let Some((kind, id)) = object {
        write_target(note.edit().ensure_object(c"target"), kind, id);
    }
    note
}

/// Add a macro to a text, and link the text to the object it should follow.
pub(crate) fn add_to_text(
    drawing: PlanEdit<'_>,
    note: &CStr,
    name: &CStr,
    object: Option<&Target>,
) -> bool {
    insert_reference(drawing, note, name, object)
}

/// Lower case letters, digits and single underscores.
pub(crate) fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().take(60) {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_end_matches('_').into()
}
