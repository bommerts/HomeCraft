//! Works out a live expression. Steps, nesting and text length are limited,
//! and nothing here can change the plan or reach outside it.
use super::{
    language::{decimals, plain_number, read, Expr, Op, MAX_DEPTH},
    objects::{canonical, schedule_key, Record, Thing, World},
};
use crate::*;
use std::ffi::{CStr, CString};

/// Longest text one expression can build, in bytes.
const MAX_TEXT: usize = 16_384;
/// Nested parts across all macros used by one text.
const MAX_NESTED: usize = 4 * MAX_DEPTH;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Fault {
    MissingObject,
    /// No schedule row has this mark any more.
    MissingRow(String),
    NeedsObject,
    Circular,
    TooComplex,
    Unavailable(String),
    /// A name that belongs to no macro in this plan.
    NoMacro(String),
    Mistake(String),
}

impl Fault {
    /// What the plan shows in place of the value.
    pub(super) fn marker(&self) -> String {
        match self {
            Self::MissingObject => "[missing object]".into(),
            Self::MissingRow(mark) => format!("[missing {mark}]"),
            Self::NeedsObject => "[no object]".into(),
            Self::Circular => "[circular macro]".into(),
            Self::TooComplex => "[macro too complex]".into(),
            Self::Unavailable(name) => format!("[{name} not available]"),
            // Unknown names stay as typed, as in ordinary text.
            Self::NoMacro(name) => format!("%{name}%"),
            Self::Mistake(_) => "[macro error]".into(),
        }
    }

    /// A sentence for the preview in the dialog.
    pub(super) fn explain(&self) -> String {
        match self {
            Self::MissingObject => "The object was deleted.".into(),
            Self::MissingRow(mark) => format!("No schedule row is marked {mark}."),
            Self::NeedsObject => "Select an object to see a value.".into(),
            Self::Circular => "This macro leads back to itself.".into(),
            Self::TooComplex => "This macro takes too much work.".into(),
            Self::Unavailable(name) => format!("This object has no {name}."),
            Self::NoMacro(name) => format!("There is no macro named {name}."),
            Self::Mistake(text) => format!("{text}."),
        }
    }

    /// Whether `try` may replace this problem with another value. A deleted
    /// object must stay visible, and limits always end the work.
    fn replaceable(&self) -> bool {
        matches!(
            self,
            Self::NeedsObject | Self::Unavailable(_) | Self::NoMacro(_) | Self::Mistake(_)
        )
    }
}

#[derive(Clone)]
pub(super) enum Value<'a> {
    Nothing,
    Text(String),
    Number(f64),
    /// Inches, square inches or cubic inches.
    Measure(f64, u8),
    Flag(bool),
    Thing(Thing<'a>),
    Record(Record),
    List(Vec<Value<'a>>),
}

/// Functions and how many values each takes. As a method, the value before
/// the period counts as the first.
pub(super) const FUNCTIONS: [(&str, usize, usize); 59] = [
    ("if", 3, 3),
    ("try", 2, 2),
    ("object", 1, 1),
    ("schedule", 2, 2),
    ("row", 1, 1),
    ("count", 1, 1),
    ("rows", 1, 1),
    ("total", 2, 2),
    ("one_of", 2, 64),
    ("round", 1, 2),
    ("ceil", 1, 2),
    ("floor", 1, 2),
    ("abs", 1, 1),
    ("min", 2, 16),
    ("max", 2, 16),
    ("mod", 2, 2),
    ("to_f", 1, 1),
    ("plain", 1, 1),
    ("to_i", 1, 1),
    ("to_s", 1, 1),
    ("in", 1, 1),
    ("ft", 1, 1),
    ("mm", 1, 1),
    ("cm", 1, 1),
    ("m", 1, 1),
    ("to_in", 1, 1),
    ("to_ft", 1, 1),
    ("to_mm", 1, 1),
    ("to_cm", 1, 1),
    ("to_m", 1, 1),
    ("to_sq_ft", 1, 1),
    ("to_sq_m", 1, 1),
    ("to_cu_ft", 1, 1),
    ("to_cu_yd", 1, 1),
    ("to_cu_m", 1, 1),
    ("feet_inches", 1, 2),
    ("inches", 1, 2),
    ("fraction", 1, 2),
    ("format", 2, 3),
    ("fixed", 2, 2),
    ("upper", 1, 1),
    ("lower", 1, 1),
    ("capitalize", 1, 1),
    ("strip", 1, 1),
    ("length", 1, 1),
    ("replace", 3, 3),
    ("contains", 2, 2),
    ("starts_with", 2, 2),
    ("ends_with", 2, 2),
    ("left", 2, 2),
    ("right", 2, 2),
    ("mid", 2, 3),
    ("trim_start", 2, 2),
    ("empty", 1, 1),
    ("join", 2, 3),
    ("layer", 1, 2),
    ("first", 1, 1),
    ("last", 1, 1),
    ("compact", 1, 1),
];

/// Names that stand on their own.
pub(super) const STARTING_NAMES: [&str; 4] = ["obj", "project", "view", "pi"];

/// Whether every function and starting name exists, so spelling mistakes are
/// reported while editing. Schedule columns can have any name.
pub(super) fn check(expr: &Expr) -> Result<(), String> {
    match expr {
        Expr::Call(name, args) => {
            let Some(&(_, least, most)) = FUNCTIONS.iter().find(|(n, ..)| n == name) else {
                return Err(format!("There is no function named {name}."));
            };
            if !(least..=most).contains(&args.len()) {
                return Err(format!("{name} has the wrong number of values."));
            }
        }
        Expr::Name(name)
            if canonical(name).is_none() && !STARTING_NAMES.contains(&name.as_str()) =>
        {
            return Err(format!("{name} is not a known property."));
        }
        Expr::Member(base, name, args) => {
            let known = canonical(name).is_some()
                || FUNCTIONS
                    .iter()
                    .any(|(n, least, most)| n == name && (least..=most).contains(&&(args.len() + 1)));
            let row = base.any(&|e| {
                matches!(e, Expr::Call(name, _) if name == "schedule" || name == "row")
            });
            if !known && !(row && args.is_empty()) {
                return Err(format!("{name} is not a known property or function."));
            }
        }
        _ => {}
    }
    expr.children().into_iter().try_for_each(check)
}

fn mistake<T>(text: impl Into<String>) -> Result<T, Fault> {
    Err(Fault::Mistake(text.into()))
}

fn finite<'a>(n: f64, dimension: u8) -> Result<Value<'a>, Fault> {
    if !n.is_finite() || n.abs() > 1e18 {
        return mistake("A number is too large");
    }
    Ok(if dimension == 0 {
        Value::Number(n)
    } else {
        Value::Measure(n, dimension)
    })
}

/// A number, with its power of inches.
fn numeric(value: &Value<'_>) -> Option<(f64, u8)> {
    match value {
        Value::Number(n) => Some((*n, 0)),
        Value::Measure(n, d) => Some((*n, *d)),
        Value::Text(text) => {
            let text = text.trim();
            if text.is_empty() || text.len() > 64 {
                return None;
            }
            if text.bytes().all(|c| matches!(c, b'0'..=b'9' | b'.' | b'-' | b'+')) {
                if let Some(n) = text.parse().ok().filter(|n: &f64| n.is_finite()) {
                    return Some((n, 0));
                }
            }
            length_inches(text.as_bytes(), INCHES).map(|n| (n, 1))
        }
        _ => None,
    }
}

fn number(value: &Value<'_>) -> Result<(f64, u8), Fault> {
    match (numeric(value), value) {
        (Some(n), _) => Ok(n),
        (None, Value::Nothing) => mistake("A number is empty"),
        (None, Value::Text(text)) => {
            let short: String = text.chars().take(40).collect();
            mistake(format!("\"{short}\" is not a number"))
        }
        _ => mistake("This value is not a number"),
    }
}

/// A whole number used as a position, a precision or a count.
fn whole(value: &Value<'_>) -> Result<i64, Fault> {
    let (n, _) = number(value)?;
    if n.abs() > 1e6 {
        return mistake("A number is too large");
    }
    Ok(n.round() as i64)
}

fn denominator(value: Option<&Value<'_>>, usual: i32) -> Result<i32, Fault> {
    let Some(value) = value else {
        return Ok(usual);
    };
    match whole(value)? {
        n @ (1 | 2 | 4 | 8 | 16 | 32 | 64) => Ok(n as i32),
        _ => mistake("Use 1, 2, 4, 8, 16, 32 or 64 for fractions"),
    }
}

/// Size of one unit in inches, or in square or cubic inches.
fn unit_size(name: &str) -> Option<(f64, u8)> {
    let foot = 12f64;
    let metre = 1. / 0.0254;
    Some(match name {
        "in" | "inch" | "inches" | "\"" => (1., 1),
        "ft" | "feet" | "foot" | "'" => (foot, 1),
        "yd" | "yard" | "yards" => (36., 1),
        "mm" => (metre / 1000., 1),
        "cm" => (metre / 100., 1),
        "m" => (metre, 1),
        "sq in" => (1., 2),
        "sq ft" | "ft\u{b2}" | "sqft" => (foot * foot, 2),
        "sq m" | "m\u{b2}" => (metre * metre, 2),
        "cu ft" | "ft\u{b3}" | "cuft" => (foot * foot * foot, 3),
        "cu yd" | "yd\u{b3}" => (46656., 3),
        "cu m" | "m\u{b3}" => (metre * metre * metre, 3),
        _ => return None,
    })
}

/// Ruby style rounding, away from zero, to places before or after the point.
fn rounded(n: f64, places: i64, round: fn(f64) -> f64) -> Result<f64, Fault> {
    if !(-9..=9).contains(&places) {
        return mistake("Use at most 9 decimals");
    }
    let scale = 10f64.powi(places as i32);
    // Remove noise such as 35.00000000000001 before rounding up or down.
    let scaled = n * scale;
    let near = scaled.round();
    let exact = if fabs(scaled - near) < 1e-7 { near } else { scaled };
    Ok(round(exact) / scale)
}

impl<'a> World<'a> {
    /// Text of one live macro, or a marker for what stopped it.
    pub(super) fn show(&self, name: &CStr, source: &CStr) -> String {
        self.remembered(name, || {
            self.run(name, source)
                .and_then(|value| self.words(&value))
                .unwrap_or_else(|fault| fault.marker())
        })
    }

    pub(super) fn run(&self, name: &CStr, source: &CStr) -> Result<Value<'a>, Fault> {
        self.session.enter(name, || {
            let source = source.to_str().map_err(|_| Fault::Mistake("The text is damaged".into()))?;
            self.session.spend(1 + source.len() / 16)?;
            let expr = read(source).map_err(|e| Fault::Mistake(e.trim_end_matches('.').into()))?;
            self.eval(&expr)
        })
    }

    /// Text of one label. A mistake shows the same marker as in other text.
    pub(super) fn label(&self, template: &Expr) -> String {
        self.eval(template)
            .and_then(|value| self.words(&value))
            .unwrap_or_else(|fault| fault.marker())
    }

    /// A value as text. Lengths and areas follow the units of the plan.
    pub(super) fn words(&self, value: &Value<'a>) -> Result<String, Fault> {
        let text = match value {
            Value::Nothing => String::new(),
            Value::Text(text) => text.clone(),
            Value::Number(n) => plain_number(*n).into_owned(),
            Value::Measure(n, 1) => self.lengths().text(*n).into_owned(),
            Value::Measure(n, 2) => area_text(*n, self.metric()).into_owned(),
            Value::Measure(n, _) => {
                if self.metric() {
                    let (size, _) = unit_size("cu m").unwrap_or((1., 3));
                    format!("{} m\u{b3}", decimals(n / size, 1))
                } else {
                    format!("{} cu ft", decimals(n / 1728., 0))
                }
            }
            Value::Flag(on) => if *on { "Yes" } else { "No" }.to_owned(),
            Value::Thing(thing) => self.display(thing)?,
            Value::Record(record) => record.mark(),
            Value::List(list) => {
                let mut out = String::new();
                for item in list {
                    if !out.is_empty() {
                        out.push_str(", ");
                    }
                    out.push_str(&self.words(item)?);
                    if out.len() > MAX_TEXT {
                        return Err(Fault::TooComplex);
                    }
                }
                out
            }
        };
        if text.len() > MAX_TEXT {
            return Err(Fault::TooComplex);
        }
        self.session.spend(1 + text.len() / 32)?;
        Ok(text)
    }

    fn truth(&self, value: &Value<'a>) -> bool {
        match value {
            Value::Nothing => false,
            Value::Flag(on) => *on,
            Value::Text(text) => !text.is_empty(),
            Value::Number(n) | Value::Measure(n, _) => *n != 0.,
            Value::List(list) => !list.is_empty(),
            _ => true,
        }
    }

    fn eval(&self, expr: &Expr) -> Result<Value<'a>, Fault> {
        self.session.spend(1)?;
        let depth = &self.session.depth;
        if depth.get() >= MAX_NESTED {
            return Err(Fault::TooComplex);
        }
        depth.set(depth.get() + 1);
        let result = self.part(expr);
        depth.set(depth.get() - 1);
        result
    }

    fn all(&self, list: &[Expr]) -> Result<Vec<Value<'a>>, Fault> {
        list.iter().map(|item| self.eval(item)).collect()
    }

    fn part(&self, expr: &Expr) -> Result<Value<'a>, Fault> {
        Ok(match expr {
            Expr::Nothing => Value::Nothing,
            Expr::Flag(on) => Value::Flag(*on),
            Expr::Number(n) => Value::Number(*n),
            Expr::Text(text) => {
                self.session.spend(text.len() / 64)?;
                Value::Text(text.clone())
            }
            Expr::Join(parts) => {
                let mut out = String::new();
                for part in parts {
                    out.push_str(&match part {
                        Expr::Text(text) => text.clone(),
                        part => match self.eval(part) {
                            Err(fault @ Fault::NoMacro(_)) => fault.marker(),
                            value => self.words(&value?)?,
                        },
                    });
                    if out.len() > MAX_TEXT {
                        return Err(Fault::TooComplex);
                    }
                }
                self.session.spend(out.len() / 32)?;
                Value::Text(out)
            }
            Expr::Macro(name) => self.other_macro(name)?,
            Expr::Name(name) => match name.as_str() {
                "obj" => Value::Thing(self.subject()?),
                "project" => Value::Thing(self.project()),
                "view" => Value::Text(self.session.view.name().into()),
                "pi" => Value::Number(std::f64::consts::PI),
                name => self.property(&self.subject()?, name)?,
            },
            Expr::Member(base, name, args) => {
                let base = self.eval(base)?;
                if args.is_empty() {
                    match &base {
                        Value::Thing(thing) if canonical(name).is_some() => {
                            return self.property(thing, name)
                        }
                        Value::Record(record) => return self.record_field(record, name),
                        _ => {}
                    }
                }
                let mut values = vec![base];
                values.extend(self.all(args)?);
                self.call(name, values)?
            }
            Expr::Index(base, index) => {
                let base = self.eval(base)?;
                let index = self.eval(index)?;
                item(&base, whole(&index)?)?
            }
            Expr::Call(name, args) => match (name.as_str(), args.as_slice()) {
                ("if", [test, yes, no]) => {
                    let test = self.eval(test)?;
                    return self.eval(if self.truth(&test) { yes } else { no });
                }
                ("try", [value, other]) => match self.eval(value) {
                    Err(fault) if fault.replaceable() => return self.eval(other),
                    // A whole object can still fail when it becomes text.
                    Ok(value @ Value::Thing(_)) if self.words(&value).is_err() => {
                        return self.eval(other)
                    }
                    result => return result,
                },
                _ => self.call(name, self.all(args)?)?,
            },
            Expr::List(list) => Value::List(self.all(list)?),
            Expr::Not(a) => Value::Flag(!self.truth(&self.eval(a)?)),
            Expr::Minus(a) => {
                let (n, d) = number(&self.eval(a)?)?;
                finite(-n, d)?
            }
            Expr::Binary(op, a, b) => {
                let left = self.eval(a)?;
                match op {
                    Op::Or if self.truth(&left) => return Ok(left),
                    Op::And if !self.truth(&left) => return Ok(left),
                    Op::Or | Op::And => return self.eval(b),
                    _ => {}
                }
                let right = self.eval(b)?;
                self.combine(*op, left, right)?
            }
            Expr::Choose(test, yes, no) => {
                let test = self.eval(test)?;
                return self.eval(if self.truth(&test) { yes } else { no });
            }
        })
    }

    /// Another macro. Live ones give their value, so sizes stay exact.
    fn other_macro(&self, name: &str) -> Result<Value<'a>, Fault> {
        let name = CString::new(name).map_err(|_| Fault::Mistake("Invalid name".into()))?;
        let row = self.macros.children().find(|m| m.is(c"name", &name));
        self.session.spend(1 + self.macros.count().max(0) as usize / 32)?;
        if row.is_some_and(|row| row.flag(super::LIVE)) {
            let row = row.unwrap_or_default();
            if let Some(text) = floor_text(row, self.level) {
                return Ok(Value::Text(text.to_string_lossy().into_owned()));
            }
            let object = row.field(super::OBJECT);
            let world = World {
                bound: if object.is_null() { self.bound } else { object },
                fixed: self.fixed.clone(),
                session: self.session.clone(),
                ..*self
            };
            return world.run(&name, row.text(c"value"));
        }
        let text = expanded_inside(
            self.plan,
            self.level,
            &name,
            self.macros,
            (self.note, self.bound),
            self.session.clone(),
        );
        let Some((text, tokens)) = text else {
            return Err(Fault::NoMacro(name.to_string_lossy().into_owned()));
        };
        let search = 1 + self.macros.count().max(0) as usize / 32;
        self.session.spend(tokens * search + text.len() / 32)?;
        if text.len() > MAX_TEXT {
            return Err(Fault::TooComplex);
        }
        Ok(Value::Text(text))
    }

    fn combine(&self, op: Op, left: Value<'a>, right: Value<'a>) -> Result<Value<'a>, Fault> {
        let numbers = numeric(&left).zip(numeric(&right));
        let typed = |v: &Value<'_>| matches!(v, Value::Number(_) | Value::Measure(..));
        match op {
            Op::Add if !(numbers.is_some() && (typed(&left) || typed(&right))) => {
                if [&left, &right]
                    .iter()
                    .all(|v| matches!(v, Value::Nothing | Value::Flag(_)))
                {
                    return mistake("These values cannot be added");
                }
                let text = self.words(&left)? + &self.words(&right)?;
                if text.len() > MAX_TEXT {
                    return Err(Fault::TooComplex);
                }
                Ok(Value::Text(text))
            }
            Op::Add | Op::Subtract | Op::Remainder => {
                let ((a, d), (b, e)) = (number(&left)?, number(&right)?);
                if d != e && d != 0 && e != 0 {
                    return mistake("A length and an area cannot be combined");
                }
                let n = match op {
                    Op::Add => a + b,
                    Op::Subtract => a - b,
                    _ if b == 0. => return mistake("Division by zero"),
                    _ => a - b * (a / b).floor(),
                };
                finite(n, d.max(e))
            }
            Op::Multiply => {
                let ((a, d), (b, e)) = (number(&left)?, number(&right)?);
                if d + e > 3 {
                    return mistake("Too many lengths are multiplied");
                }
                finite(a * b, d + e)
            }
            Op::Divide => {
                let ((a, d), (b, e)) = (number(&left)?, number(&right)?);
                if b == 0. {
                    return mistake("Division by zero");
                }
                if e > d {
                    return mistake("A number cannot be divided by a length");
                }
                finite(a / b, d - e)
            }
            Op::Same | Op::Differs => {
                let same = match (&left, &right) {
                    (Value::Nothing, Value::Nothing) => true,
                    (Value::Nothing, _) | (_, Value::Nothing) => false,
                    (Value::Flag(a), Value::Flag(b)) => a == b,
                    _ => match numbers {
                        Some(((a, _), (b, _))) => fabs(a - b) <= 1e-6 * fmax(1., fabs(a)),
                        None => self.words(&left)? == self.words(&right)?,
                    },
                };
                Ok(Value::Flag(same == (op == Op::Same)))
            }
            _ => {
                let order = match numbers {
                    Some(((a, _), (b, _))) => a.total_cmp(&b),
                    None => match (&left, &right) {
                        (Value::Text(a), Value::Text(b)) => a.cmp(b),
                        _ => return mistake("These values cannot be compared"),
                    },
                };
                Ok(Value::Flag(match op {
                    Op::Less => order.is_lt(),
                    Op::AtMost => order.is_le(),
                    Op::More => order.is_gt(),
                    _ => order.is_ge(),
                }))
            }
        }
    }

    fn schedule(&self, name: &Value<'a>) -> Result<&'static CStr, Fault> {
        let name = self.words(name)?;
        schedule_key(&name).ok_or_else(|| Fault::Mistake(format!("There is no {name} schedule")))
    }

    fn call(&self, name: &str, args: Vec<Value<'a>>) -> Result<Value<'a>, Fault> {
        let Some(&(_, least, most)) = FUNCTIONS.iter().find(|(n, ..)| *n == name) else {
            // Reading a property of something that is not an object.
            return Err(Fault::Unavailable(name.to_owned()));
        };
        if !(least..=most).contains(&args.len()) {
            return mistake(format!("{name} has the wrong number of values"));
        }
        let first = &args[0];
        let text = |i: usize| self.words(&args[i]);
        let done = |text: String| {
            if text.len() > MAX_TEXT {
                Err(Fault::TooComplex)
            } else {
                Ok(Value::Text(text))
            }
        };
        // Convert to a unit. Plain numbers count as inches already.
        let convert = |unit: &str| -> Result<Value<'a>, Fault> {
            let (n, d) = number(first)?;
            let (size, dimension) = unit_size(unit).unwrap_or((1., 1));
            if d != 0 && d != dimension {
                return mistake(format!("This value cannot be shown in {unit}"));
            }
            finite(n / size, 0)
        };
        match name {
            "object" => Ok(Value::Thing(self.object(&text(0)?)?)),
            "schedule" => {
                let key = self.schedule(first)?;
                let mark = text(1)?;
                self.record(key, &mark)?
                    .map(Value::Record)
                    .ok_or(Fault::MissingRow(mark))
            }
            "row" => {
                let mark = text(0)?;
                for (_, key, _) in super::objects::SCHEDULES {
                    // Notes and lumber lists have no marks of their own.
                    if matches!(key.to_bytes(), b"note-schedule" | b"framing" | b"plants") {
                        continue;
                    }
                    if let Some(record) = self.record(key, &mark)? {
                        return Ok(Value::Record(record));
                    }
                }
                Err(Fault::MissingRow(mark))
            }
            "count" => finite(self.quantity(self.schedule(first)?)?, 0),
            "rows" => finite(self.rows(self.schedule(first)?)?, 0),
            "total" => self.total(self.schedule(first)?, &text(1)?),
            "one_of" => {
                for other in &args[1..] {
                    let same = self.combine(Op::Same, first.clone(), other.clone())?;
                    if self.truth(&same) {
                        return Ok(Value::Flag(true));
                    }
                }
                Ok(Value::Flag(false))
            }
            "round" | "ceil" | "floor" => {
                let how: fn(f64) -> f64 = match name {
                    "round" => f64::round,
                    "ceil" => f64::ceil,
                    _ => f64::floor,
                };
                let (n, d) = number(first)?;
                match args.get(1) {
                    // Rounding to a unit gives a plain count of that unit.
                    Some(Value::Text(unit)) => {
                        let Some((size, dimension)) = unit_size(unit.trim()) else {
                            return mistake(format!("{unit} is not a unit"));
                        };
                        if d != 0 && d != dimension {
                            return mistake(format!("This value cannot be shown in {unit}"));
                        }
                        finite(rounded(n / size, 0, how)?, 0)
                    }
                    places => {
                        let places = places.map_or(Ok(0), whole)?;
                        // Areas round in square feet and volumes in cubic feet.
                        let size = match (d, self.metric()) {
                            (2, false) => unit_size("sq ft"),
                            (3, false) => unit_size("cu ft"),
                            (2, true) => unit_size("sq m"),
                            (3, true) => unit_size("cu m"),
                            _ => None,
                        };
                        match size {
                            Some((size, _)) => finite(rounded(n / size, places, how)?, 0),
                            None => finite(rounded(n, places, how)?, d),
                        }
                    }
                }
            }
            "abs" => {
                let (n, d) = number(first)?;
                finite(n.abs(), d)
            }
            "min" | "max" => {
                let mut best = number(first)?;
                for other in &args[1..] {
                    let next = number(other)?;
                    if (next.0 < best.0) == (name == "min") {
                        best = (next.0, best.1.max(next.1));
                    }
                }
                finite(best.0, best.1)
            }
            "mod" => self.combine(Op::Remainder, args[0].clone(), args[1].clone()),
            "to_f" => finite(number(first)?.0, 0),
            // The number alone, in the units of the plan.
            "plain" => match first {
                Value::Measure(n, d) => {
                    let unit = match (d, self.metric()) {
                        (1, false) => "in",
                        (1, true) => "mm",
                        (2, false) => "sq ft",
                        (2, true) => "sq m",
                        (_, false) => "cu ft",
                        (_, true) => "cu m",
                    };
                    let (size, _) = unit_size(unit).unwrap_or((1., 1));
                    finite(rounded(n / size, if *d == 1 { 4 } else { 2 }, f64::round)?, 0)
                }
                other => Ok(other.clone()),
            },
            "to_i" => finite(number(first)?.0.trunc(), 0),
            "to_s" => done(text(0)?),
            "in" | "ft" | "mm" | "cm" | "m" => {
                let (n, d) = number(first)?;
                let (size, _) = unit_size(name).unwrap_or((1., 1));
                if d != 0 {
                    finite(n, d)
                } else {
                    finite(n * size, 1)
                }
            }
            "to_in" | "to_ft" | "to_mm" | "to_cm" | "to_m" => convert(&name[3..]),
            "to_sq_ft" => convert("sq ft"),
            "to_sq_m" => convert("sq m"),
            "to_cu_ft" => convert("cu ft"),
            "to_cu_yd" => convert("cu yd"),
            "to_cu_m" => convert("cu m"),
            "feet_inches" | "inches" | "fraction" => {
                let (n, d) = number(first)?;
                if d > 1 {
                    return mistake("Only a length can be shown in inches");
                }
                let usual = display_precision(self.plan).0;
                let fraction = denominator(args.get(1), usual)?;
                let unit = if name == "feet_inches" { FEET } else { INCHES };
                let shown = measurement_text(n, unit, fraction, -1);
                done(if name == "fraction" {
                    shown.trim_end_matches('"').to_owned()
                } else {
                    shown.into_owned()
                })
            }
            "format" => {
                let unit = text(1)?;
                let (n, d) = number(first)?;
                let Some((size, dimension)) = unit_size(unit.trim()) else {
                    return mistake(format!("{unit} is not a unit"));
                };
                if d != 0 && d != dimension {
                    return mistake(format!("This value cannot be shown in {unit}"));
                }
                let places = args.get(2).map_or(Ok(2), whole)?;
                if !(0..=9).contains(&places) {
                    return mistake("Use at most 9 decimals");
                }
                let mark = matches!(unit.trim(), "\"" | "'");
                done(format!(
                    "{}{}{}",
                    decimals(n / size, places as usize),
                    if mark { "" } else { " " },
                    unit.trim()
                ))
            }
            "fixed" => {
                let (n, _) = number(first)?;
                let places = whole(&args[1])?;
                let shown = rounded(n, places.max(0), f64::round)?;
                done(format!("{shown:.*}", places.clamp(0, 9) as usize))
            }
            "upper" => done(text(0)?.to_uppercase()),
            "lower" => done(text(0)?.to_lowercase()),
            "capitalize" => {
                let lower = text(0)?.to_lowercase();
                let mut chars = lower.chars();
                done(match chars.next() {
                    Some(c) => c.to_uppercase().chain(chars).collect(),
                    None => String::new(),
                })
            }
            "strip" => done(text(0)?.trim().to_owned()),
            "length" => match first {
                Value::List(list) => finite(list.len() as f64, 0),
                Value::Text(text) => finite(text.chars().count() as f64, 0),
                _ => Err(Fault::Unavailable("length".into())),
            },
            "replace" => {
                let (source, from, to) = (text(0)?, text(1)?, text(2)?);
                if from.is_empty() {
                    return done(source);
                }
                let grown = source.matches(&from).count() * to.len();
                if source.len() + grown > MAX_TEXT {
                    return Err(Fault::TooComplex);
                }
                done(source.replace(&from, &to))
            }
            "contains" => match first {
                Value::List(list) => {
                    for item in list {
                        let same = self.combine(Op::Same, item.clone(), args[1].clone())?;
                        if self.truth(&same) {
                            return Ok(Value::Flag(true));
                        }
                    }
                    Ok(Value::Flag(false))
                }
                _ => Ok(Value::Flag(text(0)?.contains(&text(1)?))),
            },
            "starts_with" => Ok(Value::Flag(text(0)?.starts_with(&text(1)?))),
            "ends_with" => Ok(Value::Flag(text(0)?.ends_with(&text(1)?))),
            "trim_start" => {
                let (source, start) = (text(0)?, text(1)?);
                done(source.strip_prefix(&start).unwrap_or(&source).to_owned())
            }
            "left" | "right" | "mid" => {
                let source: Vec<char> = text(0)?.chars().collect();
                let n = whole(&args[1])?.max(0) as usize;
                done(match name {
                    "left" => source.iter().take(n).collect(),
                    "right" => source[source.len().saturating_sub(n)..].iter().collect(),
                    // The first character is number 1.
                    _ => {
                        let count = args.get(2).map_or(Ok(MAX_TEXT as i64), whole)?;
                        let skipped = source.iter().skip(n.saturating_sub(1));
                        skipped.take(count.max(0) as usize).collect()
                    }
                })
            }
            "empty" => Ok(Value::Flag(match first {
                Value::List(list) => list.is_empty(),
                Value::Nothing => true,
                _ => text(0)?.is_empty(),
            })),
            "join" => {
                let Value::List(list) = first else {
                    return mistake("Only a list can be joined");
                };
                let (between, before) = (text(1)?, args.get(2).map_or(Ok(String::new()), |v| self.words(v))?);
                let mut out = String::new();
                for (i, item) in list.iter().enumerate() {
                    if i != 0 {
                        out.push_str(&between);
                    }
                    out.push_str(&before);
                    out.push_str(&self.words(item)?);
                    if out.len() > MAX_TEXT {
                        return Err(Fault::TooComplex);
                    }
                }
                Ok(Value::Text(out))
            }
            "compact" => {
                let Value::List(list) = first else {
                    return mistake("Only a list can be shortened");
                };
                let mut kept = Vec::with_capacity(list.len());
                for value in list {
                    if !self.words(value)?.trim().is_empty() {
                        kept.push(value.clone());
                    }
                }
                Ok(Value::List(kept))
            }
            "layer" => {
                // Either layer(2) or wall.layer(2), counted from the outside.
                let (wall, index) = match args.as_slice() {
                    [Value::Thing(thing), index] => (thing.clone(), index),
                    [index] => (self.subject()?, index),
                    _ => return mistake("layer needs a number"),
                };
                let layers = self.property(&wall, "layers")?;
                let index = whole(index)?;
                if index < 1 {
                    return mistake("The first layer is number 1");
                }
                item(&layers, index - 1)
            }
            "first" => item(first, 0),
            "last" => item(first, -1),
            _ => Err(Fault::Unavailable(name.to_owned())),
        }
    }
}

/// One item of a list, counted from 0, or from the end when negative.
fn item<'a>(list: &Value<'a>, index: i64) -> Result<Value<'a>, Fault> {
    let Value::List(list) = list else {
        return mistake("Only a list has numbered items");
    };
    let index = if index < 0 {
        index + list.len() as i64
    } else {
        index
    };
    usize::try_from(index)
        .ok()
        .and_then(|i| list.get(i))
        .cloned()
        .ok_or_else(|| Fault::Unavailable(format!("item {}", index + 1)))
}
