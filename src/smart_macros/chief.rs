//! Turns the data-only part of Chief's macro language into live expressions.
//! Nothing is ever run: the source is read as text, known properties and
//! calculations are matched, and everything else is refused with a reason.
use super::{
    evaluate::check,
    language::{read, Expr, Op, Reader, Token, MAX_SOURCE},
    objects::{canonical, kinds_with, measured},
};
use crate::*;
use std::collections::HashMap;

/// Longest imported macro, in bytes.
const MAX_IMPORT: usize = 4 * MAX_SOURCE;
/// Most parts that repeated names may add while they are filled in.
const MAX_GROWTH: usize = 20_000;

/// What an imported macro became.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Translated {
    /// An expression that follows the plan.
    Live(String),
    /// Ordinary text, with references to other macros at most.
    Text(String),
    /// Text that needs a value typed in by hand, and why.
    Manual(String, &'static str),
}

type Read<T> = Result<T, String>;

/// Stands for "this value exists". The live version finds out by trying.
const KNOWN: &str = "\u{1}known";
/// A list whose items each get the same text in front.
const MAPPED: &str = "\u{1}mapped";
/// The item inside a list block.
const ITEM: &str = "\u{1}item";
/// The names of every property of the object.
const NAMES: &str = "\u{1}names";
/// Whether the object has the named property.
const HAS: &str = "\u{1}has";
/// A list item that is only there if its test is true.
const MAYBE: &str = "\u{1}maybe";
/// A property HomeCraft does not have. It is an error only if it is used.
const MISSING: &str = "\u{1}missing";

#[derive(Clone, Default)]
struct Formatter {
    unit: Option<String>,
    fractions: bool,
    denominator: Option<f64>,
    places: Option<f64>,
    hide_unit: bool,
}

#[derive(Clone)]
enum Variable {
    Value(Expr),
    Formatter(Formatter),
    /// The problem inside a rescue block. Its message is left out.
    Problem,
    /// A small helper: its value names, and where its steps start.
    Helper(Vec<String>, usize),
}

struct Script {
    reader: Reader,
    names: HashMap<String, Variable>,
    growth: usize,
}

fn empty() -> Expr {
    Expr::text("")
}

fn known() -> Expr {
    Expr::call(KNOWN, Vec::new())
}

fn is_known(expr: &Expr) -> bool {
    matches!(expr, Expr::Call(name, _) if name == KNOWN)
}

fn all_names() -> Expr {
    Expr::call(NAMES, Vec::new())
}

fn is_call(expr: &Expr, kind: &str) -> bool {
    matches!(expr, Expr::Call(name, _) if name == kind)
}

/// Whether the object has a property. Unknown names are never there.
fn has(name: &str) -> Expr {
    if name == "object_type" {
        known()
    } else if canonical(name).is_some() {
        Expr::call(HAS, vec![Expr::text(name)])
    } else {
        Expr::Flag(false)
    }
}

/// A check for a property that is not about to be read becomes a check for
/// the kinds of object that have it.
fn settled(test: Expr) -> Expr {
    let kinds = match &test {
        Expr::Call(kind, args) if kind == HAS => match args.as_slice() {
            [Expr::Text(name)] => kinds_with(name),
            _ => Vec::new(),
        },
        _ => return test,
    };
    let kind = Expr::Name("kind".into());
    let mut names: Vec<_> = kinds.into_iter().map(Expr::text).collect();
    match names.len() {
        0 => Expr::Flag(false),
        1 => Expr::binary(Op::Same, kind, names.remove(0)),
        _ => {
            names.insert(0, kind);
            Expr::call("one_of", names)
        }
    }
}

/// Whether a test is only true when the value is missing or blank.
fn tests_blank(test: &Expr, value: &Expr) -> bool {
    match test {
        Expr::Binary(Op::Or, a, b) => tests_blank(a, value) && tests_blank(b, value),
        Expr::Binary(Op::Same, a, b) => **a == *value && **b == Expr::Nothing,
        Expr::Member(base, name, _) if name == "empty" => {
            let mut base = &**base;
            while let Expr::Member(inner, name, args) = base {
                if !args.is_empty() || !matches!(name.as_str(), "to_s" | "strip" | "plain") {
                    break;
                }
                base = inner;
            }
            base == value
        }
        _ => false,
    }
}

/// A list that has more items if a test is true.
fn longer(test: &Expr, yes: &Expr, no: &Expr) -> Option<Expr> {
    let (Expr::List(more), Expr::List(less)) = (yes, no) else {
        return None;
    };
    let added = more.strip_prefix(less.as_slice())?;
    let mut list = less.clone();
    list.extend(added.iter().map(|item| {
        Expr::call(MAYBE, vec![test.clone(), item.clone()])
    }));
    Some(Expr::List(list))
}

fn object() -> Expr {
    Expr::Name("obj".into())
}

fn size(expr: &Expr) -> usize {
    1 + expr.children().into_iter().map(size).sum::<usize>()
}

/// Ruby keeps whole numbers whole when it divides them.
fn whole(expr: &Expr) -> bool {
    match expr {
        Expr::Number(n) => n.fract() == 0.,
        Expr::Member(_, name, args) => {
            matches!(name.as_str(), "to_i") || (args.is_empty() && rounds(name))
        }
        Expr::Binary(Op::Add | Op::Subtract | Op::Multiply | Op::Remainder, a, b) => {
            whole(a) && whole(b)
        }
        _ => false,
    }
}

fn rounds(name: &str) -> bool {
    matches!(name, "round" | "ceil" | "floor")
}

fn choose(test: Expr, yes: Expr, no: Expr) -> Expr {
    if yes == no {
        return yes;
    }
    match test {
        // An object that is not there stops the macro on its own.
        test if test == object() => yes,
        Expr::Nothing => no,
        Expr::Flag(on) => {
            if on {
                yes
            } else {
                no
            }
        }
        Expr::Not(inner) => choose(*inner, no, yes),
        test if is_known(&test) => attempt(yes, no),
        // Reading the property finds out whether it is there.
        Expr::Call(kind, args)
            if kind == HAS
                && matches!(args.as_slice(), [Expr::Text(name)] if reads(&yes, name)) =>
        {
            attempt(yes, no)
        }
        test if yes == Expr::Nothing && tests_blank(&test, &no) => no,
        test => {
            let test = settled(test);
            match longer(&test, &yes, &no) {
                Some(list) => list,
                None => Expr::choose(test, yes, no),
            }
        }
    }
}

/// Whether an expression always fails if the object lacks one property.
fn reads(expr: &Expr, name: &str) -> bool {
    // These names belong to one kind of object, but others have the property.
    if name.starts_with("wall_") || name.starts_with("room_") {
        return false;
    }
    match expr {
        Expr::Name(read) => Some(read.as_str()) == canonical(name),
        // A fallback hides the failure, and a branch may not be used.
        Expr::Call(call, _) if call == "try" || call == MAYBE => false,
        Expr::Choose(test, _, _) => reads(test, name),
        Expr::Binary(Op::And | Op::Or, a, _) => reads(a, name),
        expr => expr.children().into_iter().any(|part| reads(part, name)),
    }
}

fn attempt(value: Expr, other: Expr) -> Expr {
    if matches!(value, Expr::Text(_) | Expr::Number(_) | Expr::Flag(_) | Expr::Nothing)
        || value == other
        || value == object()
        || is_call(&value, NAMES)
    {
        return value;
    }
    let other = if other == Expr::Nothing { empty() } else { other };
    match value {
        // The same fallback already covers the inner value.
        Expr::Call(name, args) if name == "try" && args.get(1) == Some(&other) => {
            Expr::Call(name, args)
        }
        value => Expr::call("try", vec![value, other]),
    }
}

fn negate(test: Expr) -> Expr {
    match test {
        Expr::Flag(on) => Expr::Flag(!on),
        Expr::Nothing => Expr::Flag(true),
        Expr::Not(inner) => *inner,
        test => Expr::Not(Box::new(settled(test))),
    }
}

/// A name between percent signs, or a bare name in the script.
fn token_name(name: &str) -> Expr {
    let short = ["owner.", "referenced.", "obj."]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .unwrap_or(name);
    if let Some(value) = project_name(short) {
        return value;
    }
    // Names such as %date% and %file% keep their own meaning.
    let built_in = GLOBAL_MACROS
        .iter()
        .any(|(known, _)| known.to_bytes() == short.as_bytes());
    match canonical(short) {
        Some(name) if !built_in => Expr::Name(name.into()),
        _ => Expr::Macro(short.into()),
    }
}

fn project_name(name: &str) -> Option<Expr> {
    let field = match name {
        "client.name" | "client_name" => "client",
        "client.address" => "address",
        "designer.name" | "designer_name" => "designer",
        "designer.company_name" | "designer.company" | "company_name" => "company",
        "designer.phone" | "designer.business_phone" => "phone",
        _ => return None,
    };
    Some(Expr::Name("project".into()).member(field, Vec::new()))
}

/// Text with `%name%` or `%calculation%` inside it.
fn template(source: &str) -> Read<Expr> {
    let mut parts = Vec::new();
    let mut rest = source;
    while let Some(start) = rest.find('%') {
        parts.push(Expr::text(&rest[..start]));
        let tail = &rest[start + 1..];
        let end = tail
            .find('%')
            .filter(|&end| end > 0 && !tail[..end].contains(['\n', '\r']));
        let inside = end.map(|end| &tail[..end]);
        let calculation = |s: &str| {
            !s.starts_with(|c: char| c.is_whitespace() || c.is_ascii_digit())
                && !s.ends_with(char::is_whitespace)
                && s.contains(['.', '(', '+', '-', '*', '/', '['])
        };
        match inside {
            Some(name) if valid_macro_name(name.as_bytes()) => {
                // Dots join ordinary names as well as method calls.
                let method = name.split_once('.').is_some_and(|(first, _)| {
                    matches!(first, "owner" | "referenced" | "obj" | "room" | "layers")
                        || canonical(first).is_some()
                });
                let plain = token_name(name);
                parts.push(if method && matches!(plain, Expr::Macro(_)) {
                    shown(expression(name)?)
                } else {
                    shown(plain)
                });
            }
            Some(code) if calculation(code) => parts.push(shown(expression(code)?)),
            _ => {
                parts.push(Expr::text("%"));
                rest = tail;
                continue;
            }
        }
        rest = &tail[inside.map_or(0, str::len) + 1..];
    }
    parts.push(Expr::text(rest));
    Ok(Expr::joined(parts))
}

/// Chief shows a bare length or area as a number without its unit.
fn shown(expr: Expr) -> Expr {
    let measured = match &expr {
        Expr::Name(name) => measured(name),
        Expr::Member(_, name, args) => args.is_empty() && measured(name),
        _ => false,
    };
    if measured {
        expr.member("plain", Vec::new())
    } else {
        expr
    }
}

/// Whether text goes on with the unit of an area, as in " SQ FT".
fn starts_with_area_unit(text: &str) -> bool {
    let text = text.trim_start().to_lowercase();
    ["sq ft", "sq. ft", "sqft", "square feet", "sf", "s.f"]
        .iter()
        .filter_map(|unit| text.strip_prefix(unit))
        .any(|rest| !rest.starts_with(char::is_alphanumeric))
}

/// An area with a fallback, as a number without its unit.
fn bare_area(expr: Expr) -> Expr {
    match expr {
        Expr::Name(name) if name.ends_with("area") => shown(Expr::Name(name)),
        Expr::Choose(test, yes, no) => {
            Expr::Choose(test, Box::new(bare_area(*yes)), Box::new(bare_area(*no)))
        }
        Expr::Call(name, args) if name == "try" => {
            Expr::Call(name, args.into_iter().map(bare_area).collect())
        }
        expr => expr,
    }
}

/// Text from its parts. An area does not repeat a unit that follows it.
fn joined_values(parts: Vec<Expr>) -> Expr {
    let mut parts = parts.into_iter().peekable();
    let mut out = Vec::new();
    while let Some(part) = parts.next() {
        let unit = matches!(parts.peek(), Some(Expr::Text(text)) if starts_with_area_unit(text));
        out.push(shown(if unit { bare_area(part) } else { part }));
    }
    Expr::joined(out)
}

fn expression(source: &str) -> Read<Expr> {
    let mut script = Script::new(source)?;
    let raw = script.reader.expression()?;
    if !script.reader.ended() {
        return Err("a calculation in the text could not be read".into());
    }
    script.translate(raw)
}

impl Script {
    fn new(source: &str) -> Read<Self> {
        Ok(Self {
            reader: Reader::new(source, true)?,
            names: HashMap::new(),
            growth: 0,
        })
    }

    fn at_word(&self, words: &[&str]) -> bool {
        matches!(self.reader.peek(), Token::Word(w) if words.contains(&w.as_str()))
    }

    /// Statements up to one of the closing words. The last one is the result.
    fn block(&mut self, ends: &[&str]) -> Read<Option<Expr>> {
        let mut last = None;
        loop {
            self.reader.skip_lines();
            if self.reader.ended() || self.at_word(ends) {
                return Ok(last);
            }
            if let Some(value) = self.statement()? {
                last = Some(value);
            }
            let done = matches!(
                self.reader.peek(),
                Token::Line | Token::End | Token::Symbol(";")
            );
            if !done && !self.at_word(ends) {
                return Err("part of this script is not supported".into());
            }
        }
    }

    /// Read one statement within the nesting limit of the reader.
    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        self.growth += 1;
        if self.growth > MAX_GROWTH {
            return Err("the macro is too large".into());
        }
        self.reader.enter()?;
        let result = read(self);
        self.reader.leave();
        result
    }

    fn statement(&mut self) -> Read<Option<Expr>> {
        self.deeper(Self::one_statement)
    }

    fn one_statement(&mut self) -> Read<Option<Expr>> {
        if matches!(self.reader.peek(), Token::Symbol("$" | "@")) {
            return Err("it uses shared script values".into());
        }
        for word in ["def", "lambda", "proc", "while", "until", "for", "loop", "class", "module"] {
            if self.at_word(&[word]) {
                return Err(format!("it uses the script word {word}"));
            }
        }
        if let Token::Word(name) = self.reader.peek().clone() {
            match self.reader.peek_after() {
                Token::Symbol("=") => {
                    self.reader.next();
                    self.reader.next();
                    self.reader.skip_lines();
                    if self.reader.word("lambda") || self.reader.word("proc") {
                        return self.helper(name).map(|()| None);
                    }
                    return self.assign(&name).map(Some);
                }
                Token::Symbol("+=" | "<<") if self.names.contains_key(&name) => {
                    self.reader.next();
                    self.reader.next();
                    self.reader.skip_lines();
                    return self.append(&name).map(Some);
                }
                Token::Symbol(",") => return self.pair(name).map(|()| None),
                Token::Symbol(".")
                    if matches!(self.names.get(&name), Some(Variable::Formatter(_))) =>
                {
                    if self.setting(&name)? {
                        return Ok(None);
                    }
                }
                _ => {}
            }
        }
        let before = self.names.clone();
        let value = self.right_side()?;
        self.modified(value, before).map(Some)
    }

    /// A value, or an if, case or begin that gives one.
    fn right_side(&mut self) -> Read<Expr> {
        if self.at_word(&["if", "unless"]) {
            let negated = self.at_word(&["unless"]);
            self.reader.next();
            return self.deeper(|s| s.condition(negated));
        }
        if self.at_word(&["case"]) {
            self.reader.next();
            return self.deeper(Self::cases);
        }
        if self.at_word(&["begin"]) {
            self.reader.next();
            return self.deeper(Self::guarded);
        }
        let raw = self.reader.expression()?;
        self.translate(raw)
    }

    /// `value if test`, `value unless test` and `value rescue other`.
    fn modified(&mut self, value: Expr, before: HashMap<String, Variable>) -> Read<Expr> {
        let mut value = value;
        loop {
            let negated = self.at_word(&["unless"]);
            if self.reader.word("rescue") {
                let raw = self.reader.expression()?;
                value = attempt(value, self.translate(raw)?);
            } else if self.reader.word("if") || self.reader.word("unless") {
                let raw = self.reader.expression()?;
                let test = self.translate(raw)?;
                let test = if negated { negate(test) } else { test };
                let changed = std::mem::replace(&mut self.names, before.clone());
                self.merge(&test, changed, before.clone());
                value = choose(test, value, Expr::Nothing);
            } else {
                return Ok(value);
            }
        }
    }

    /// `name = lambda do |value| ... end`. The steps are read where the
    /// helper is used, with the values it gets there.
    fn helper(&mut self, name: String) -> Read<()> {
        let unread = || "a helper in the script could not be read".to_owned();
        let mut values = Vec::new();
        if !self.reader.word("do") {
            return Err(unread());
        }
        if self.reader.symbol("|") {
            loop {
                match self.reader.next() {
                    Token::Word(value) => values.push(value),
                    Token::Symbol(",") => {}
                    Token::Symbol("|") => break,
                    _ => return Err(unread()),
                }
            }
        }
        let start = self.reader.mark();
        // Find the end that belongs to this helper.
        let (mut open, mut first) = (1usize, true);
        while open > 0 {
            if self.reader.ended() {
                return Err(unread());
            }
            let token = self.reader.next();
            match &token {
                Token::Word(word) => match word.as_str() {
                    "begin" | "case" | "do" | "def" => open += 1,
                    // After a value these are conditions without an end.
                    "if" | "unless" | "while" | "until" if first => open += 1,
                    "end" => open -= 1,
                    _ => {}
                },
                _ => {}
            }
            first = match &token {
                Token::Line | Token::Symbol(";" | "=" | "(" | "||" | "&&") => true,
                Token::Word(word) => matches!(
                    word.as_str(),
                    "then" | "else" | "begin" | "do" | "rescue" | "ensure"
                ),
                _ => false,
            };
        }
        self.names.insert(name, Variable::Helper(values, start));
        Ok(())
    }

    /// The result of a helper for the values given to it.
    fn use_helper(&mut self, values: Vec<String>, start: usize, args: Vec<Expr>) -> Read<Expr> {
        if values.len() != args.len() {
            return Err("a helper in the script gets the wrong number of values".into());
        }
        let args = self.list(args)?;
        let before = self.names.clone();
        let back = self.reader.mark();
        self.names
            .extend(values.into_iter().zip(args.into_iter().map(Variable::Value)));
        self.reader.rewind(start);
        let result = self.deeper(|s| s.block(&["end"]));
        self.reader.rewind(back);
        self.names = before;
        Ok(result?.unwrap_or(Expr::Nothing))
    }

    fn assign(&mut self, name: &str) -> Read<Expr> {
        let before = self.names.clone();
        if self.at_word(&["NumberFormatter"]) {
            self.reader.next();
            self.reader.expect(".")?;
            if !self.reader.word("new") {
                return Err("a number format could not be read".into());
            }
            if self.reader.symbol("(") {
                self.reader.expect(")")?;
            }
            self.names
                .insert(name.into(), Variable::Formatter(Formatter::default()));
            return Ok(empty());
        }
        let value = self.right_side()?;
        // A rescue belongs to the value, a condition to the assignment.
        let value = if self.reader.word("rescue") {
            let raw = self.reader.expression()?;
            attempt(value, self.translate(raw)?)
        } else {
            value
        };
        self.names
            .insert(name.into(), Variable::Value(value.clone()));
        self.modified(value, before)
    }

    /// `text += more`, `text << more` and `list << item`.
    fn append(&mut self, name: &str) -> Read<Expr> {
        let before = self.names.clone();
        let old = self.name(name)?;
        let more = self.right_side()?;
        let value = match old {
            Expr::List(mut list) => {
                list.push(more);
                Expr::List(list)
            }
            old if text_like(&old) => Expr::joined(vec![old, shown(more)]),
            old => Expr::binary(Op::Add, old, more),
        };
        self.names
            .insert(name.into(), Variable::Value(value.clone()));
        self.modified(value, before)
    }

    /// `feet, inches = value.divmod(12)`.
    fn pair(&mut self, first: String) -> Read<()> {
        self.reader.next();
        self.reader.next();
        let Token::Word(second) = self.reader.next() else {
            return Err("part of this script is not supported".into());
        };
        self.reader.expect("=")?;
        match self.right_side()? {
            Expr::List(list) if list.len() == 2 => {
                for (name, value) in [first, second].into_iter().zip(list) {
                    self.names.insert(name, Variable::Value(value));
                }
                Ok(())
            }
            _ => Err("two values are set from one that is not a pair".into()),
        }
    }

    /// `format.unit = "in"`. False if this is an ordinary use of the format.
    fn setting(&mut self, name: &str) -> Read<bool> {
        let start = self.reader.mark();
        self.reader.next();
        self.reader.next();
        let Token::Word(field) = self.reader.next() else {
            return Err("a number format could not be read".into());
        };
        if !self.reader.symbol("=") {
            self.reader.rewind(start);
            return Ok(false);
        }
        let raw = self.reader.expression()?;
        let value = self.translate(raw)?;
        let Some(Variable::Formatter(format)) = self.names.get_mut(name) else {
            return Ok(false);
        };
        match (field.as_str(), value) {
            ("unit", Expr::Text(unit)) => format.unit = Some(unit),
            ("use_fractions", Expr::Flag(on)) => format.fractions = on,
            ("show_unit", Expr::Flag(on)) => format.hide_unit = !on,
            ("denominator" | "fraction_denominator", Expr::Number(n)) => {
                format.denominator = Some(n)
            }
            ("decimal_places" | "precision", Expr::Number(n)) => format.places = Some(n),
            ("reduce_fractions" | "suppress_trailing_zeros" | "suppress_leading_zeros", _) => {}
            (field, _) => return Err(format!("the number format option {field} is not supported")),
        }
        Ok(true)
    }

    /// Names after a condition: changed in one branch, or in the other.
    fn merge(
        &mut self,
        test: &Expr,
        yes: HashMap<String, Variable>,
        no: HashMap<String, Variable>,
    ) {
        let value = |names: &HashMap<String, Variable>, name: &str| match names.get(name) {
            Some(Variable::Value(value)) => value.clone(),
            _ => Expr::Nothing,
        };
        let mut merged = no.clone();
        for (name, variable) in &yes {
            let combined = match variable {
                Variable::Value(a) => {
                    Variable::Value(choose(test.clone(), a.clone(), value(&no, name)))
                }
                other => other.clone(),
            };
            merged.insert(name.clone(), combined);
        }
        for name in no.keys().filter(|name| !yes.contains_key(*name)) {
            if let Some(Variable::Value(b)) = no.get(name) {
                let combined = choose(test.clone(), Expr::Nothing, b.clone());
                merged.insert(name.clone(), Variable::Value(combined));
            }
        }
        self.names = merged;
    }

    fn condition(&mut self, negated: bool) -> Read<Expr> {
        let raw = self.reader.expression()?;
        let test = self.translate(raw)?;
        let test = if negated { negate(test) } else { test };
        self.reader.word("then");
        let before = self.names.clone();
        let yes = self
            .block(&["elsif", "else", "end"])?
            .unwrap_or(Expr::Nothing);
        let after = std::mem::replace(&mut self.names, before);
        let no = if self.reader.word("elsif") {
            self.deeper(|s| s.condition(false))?
        } else {
            let no = if self.reader.word("else") {
                self.block(&["end"])?.unwrap_or(Expr::Nothing)
            } else {
                Expr::Nothing
            };
            if !self.reader.word("end") {
                return Err("an end is missing".into());
            }
            no
        };
        let other = std::mem::take(&mut self.names);
        self.merge(&test, after, other);
        Ok(choose(test, yes, no))
    }

    fn cases(&mut self) -> Read<Expr> {
        let raw = self.reader.expression()?;
        let subject = self.translate(raw)?;
        self.reader.skip_lines();
        self.case_branch(&subject)
    }

    fn case_branch(&mut self, subject: &Expr) -> Read<Expr> {
        if self.reader.word("end") {
            return Ok(Expr::Nothing);
        }
        let before = self.names.clone();
        if self.reader.word("else") {
            let value = self.block(&["end"])?.unwrap_or(Expr::Nothing);
            self.reader.word("end");
            return Ok(value);
        }
        if !self.reader.word("when") {
            return Err("a case could not be read".into());
        }
        let mut choices = vec![subject.clone()];
        loop {
            let raw = self.reader.expression()?;
            choices.push(self.translate(raw)?);
            if !self.reader.symbol(",") {
                break;
            }
        }
        self.reader.word("then");
        let test = if choices.len() == 2 {
            Expr::binary(Op::Same, subject.clone(), choices.remove(1))
        } else {
            Expr::call("one_of", choices)
        };
        let yes = self
            .block(&["when", "else", "end"])?
            .unwrap_or(Expr::Nothing);
        let after = std::mem::replace(&mut self.names, before);
        let no = self.deeper(|s| s.case_branch(subject))?;
        let other = std::mem::take(&mut self.names);
        self.merge(&test, after, other);
        Ok(choose(test, yes, no))
    }

    /// The inside of begin, rescue and end.
    fn guarded(&mut self) -> Read<Expr> {
        let before = self.names.clone();
        let value = self.block(&["rescue", "ensure", "end"])?;
        if self.reader.word("end") {
            return Ok(value.unwrap_or(Expr::Nothing));
        }
        if !self.reader.word("rescue") {
            return Err("it uses the script word ensure".into());
        }
        let after = std::mem::replace(&mut self.names, before.clone());
        loop {
            match self.reader.next() {
                Token::Line | Token::Symbol(";") => break,
                Token::Symbol("=>") => {
                    if let Token::Word(name) = self.reader.next() {
                        self.names.insert(name, Variable::Problem);
                    }
                }
                Token::Word(name) if name == "then" => break,
                Token::Word(_) | Token::Symbol("," | ".") => {}
                _ => return Err("a rescue could not be read".into()),
            }
        }
        let other = self.block(&["rescue", "ensure", "end"])?;
        if !self.reader.word("end") {
            return Err("only one rescue is supported".into());
        }
        let fallback = std::mem::replace(&mut self.names, after.clone());
        for (name, variable) in &after {
            let old = before.get(name);
            let same = matches!(
                (old, variable),
                (Some(Variable::Value(a)), Variable::Value(b)) if a == b
            );
            if let (Variable::Value(value), false) = (variable, same) {
                let other = match fallback.get(name) {
                    Some(Variable::Value(other)) => other.clone(),
                    _ => Expr::Nothing,
                };
                self.names
                    .insert(name.clone(), Variable::Value(attempt(value.clone(), other)));
            }
        }
        Ok(attempt(
            value.unwrap_or(Expr::Nothing),
            other.unwrap_or(Expr::Nothing),
        ))
    }

    fn list(&mut self, list: Vec<Expr>) -> Read<Vec<Expr>> {
        list.into_iter().map(|e| self.translate(e)).collect()
    }

    /// Replace Ruby names and methods in one expression.
    fn translate(&mut self, expr: Expr) -> Read<Expr> {
        Ok(match expr {
            Expr::Name(name) => return self.name(&name),
            Expr::Macro(name) => token_name(&name),
            Expr::Join(parts) => {
                joined_values(self.list(parts)?)
            }
            Expr::List(list) => Expr::List(self.list(list)?),
            Expr::Not(a) => negate(self.translate(*a)?),
            Expr::Minus(a) => Expr::Minus(Box::new(self.translate(*a)?)),
            Expr::Index(base, index) => {
                let (base, index) = (self.translate(*base)?, self.translate(*index)?);
                match (&base, &index) {
                    (Expr::List(list), Expr::Number(n)) if *n >= 0. => list
                        .get(*n as usize)
                        .cloned()
                        .ok_or("a list has too few items")?,
                    _ => Expr::Index(Box::new(base), Box::new(index)),
                }
            }
            Expr::Choose(test, yes, no) => {
                let test = self.translate(*test)?;
                choose(test, self.translate(*yes)?, self.translate(*no)?)
            }
            Expr::Binary(op, a, b) => {
                let (a, b) = (self.translate(*a)?, self.translate(*b)?);
                return self.operation(op, a, b);
            }
            Expr::Call(name, args) => return self.call(&name, args),
            Expr::Member(base, name, args) => return self.member(*base, &name, args),
            plain => plain,
        })
    }

    fn name(&mut self, name: &str) -> Read<Expr> {
        if let Some(variable) = self.names.get(name) {
            return match variable {
                Variable::Value(value) => {
                    self.growth += size(value);
                    if self.growth > MAX_GROWTH {
                        return Err("the macro is too large".into());
                    }
                    Ok(value.clone())
                }
                Variable::Problem => Ok(empty()),
                Variable::Formatter(_) => Err("a number format is used as a value".into()),
                Variable::Helper(..) => Err("a helper in the script is used as a value".into()),
            };
        }
        match name {
            "owner" | "referenced" | "obj" | "self" | "here" | "this" => Ok(object()),
            "macros" => Err("it lists the macros themselves".into()),
            "names" => Err("it lists the names of all properties".into()),
            _ if name == ITEM => Ok(Expr::Name(name.into())),
            _ if name.starts_with(|c: char| c.is_ascii_uppercase()) => {
                Err(format!("it uses the script object {name}"))
            }
            _ => canonical(name)
                .map(|name| Expr::Name(name.into()))
                .ok_or_else(|| format!("the property {name} has no match in HomeCraft")),
        }
    }

    fn operation(&mut self, op: Op, a: Expr, b: Expr) -> Read<Expr> {
        let whole_object = |e: &Expr| *e == object();
        Ok(match (op, a, b) {
            (Op::And, a, b) if is_known(&a) || a == Expr::Flag(true) || whole_object(&a) => b,
            (Op::And, a, b) if is_known(&b) || b == Expr::Flag(true) => a,
            (Op::And, a, _) if a == Expr::Flag(false) || a == Expr::Nothing => a,
            (Op::Or, a, _) if whole_object(&a) => a,
            (Op::Same, Expr::Nothing, Expr::Nothing) => Expr::Flag(true),
            (Op::Same, Expr::Text(a), Expr::Text(b)) => Expr::Flag(a == b),
            (Op::Same, Expr::Text(_) | Expr::Join(_) | Expr::List(_), Expr::Nothing) => {
                Expr::Flag(false)
            }
            (Op::Or, a, _) if is_known(&a) || a == Expr::Flag(true) => a,
            (Op::Or, a, b) if a == Expr::Flag(false) || a == Expr::Nothing => b,
            (Op::Same, a, Expr::Flag(true)) => a,
            (Op::Same, a, Expr::Flag(false)) => negate(a),
            // An object that is not there stops the macro on its own.
            (Op::Same, a, Expr::Nothing) if whole_object(&a) => Expr::Flag(false),
            (Op::Differs, a, Expr::Nothing) if whole_object(&a) => Expr::Flag(true),
            (Op::Divide, a, b) if whole(&a) && whole(&b) => {
                Expr::call("floor", vec![Expr::binary(Op::Divide, a, b)])
            }
            (Op::Remainder, Expr::Text(format), b) => {
                let args = match b {
                    Expr::List(list) => list,
                    b => vec![b],
                };
                return printf(&format, args);
            }
            (op, a, b) => Expr::binary(op, settled(a), settled(b)),
        })
    }

    fn call(&mut self, name: &str, args: Vec<Expr>) -> Read<Expr> {
        if matches!(name, "defined?" | "respond_to?") {
            return Ok(known());
        }
        let mut args = self.list(args)?;
        match (name, args.len()) {
            ("sprintf" | "format", 1..) => match args.remove(0) {
                Expr::Text(format) => printf(&format, args),
                _ => Err("a number format could not be read".into()),
            },
            ("Array", 1) => Ok(args.remove(0)),
            ("Float", 1) => Ok(args.remove(0).member("to_f", Vec::new())),
            ("Integer", 1) => Ok(args.remove(0).member("to_i", Vec::new())),
            ("String", 1) => Ok(args.remove(0).member("to_s", Vec::new())),
            ("pattern", _) => Err("it uses a text pattern".into()),
            ("block", _) => Err("it uses a script block".into()),
            _ => Err(format!("the script function {name} is not supported")),
        }
    }

    fn member(&mut self, base: Expr, name: &str, args: Vec<Expr>) -> Read<Expr> {
        if let Expr::Name(owner) = &base {
            match self.names.get(owner) {
                Some(Variable::Formatter(format)) if name == "apply" && args.len() == 1 => {
                    let format = format.clone();
                    let value = self.list(args)?.remove(0);
                    return format.apply(value);
                }
                Some(Variable::Problem) => return Ok(empty()),
                Some(Variable::Helper(values, start)) if name == "call" => {
                    let (values, start) = (values.clone(), *start);
                    return self.use_helper(values, start, args);
                }
                Some(_) => {}
                None if owner == "macros" => {
                    return if name == "respond_to?" {
                        Ok(known())
                    } else if args.is_empty() {
                        Ok(Expr::Macro(name.into()))
                    } else {
                        Err("a macro is used as a function".into())
                    }
                }
                None if owner == "names" && name == "include?" => return Ok(known()),
                None => {
                    if let Some(value) = project_name(&format!("{owner}.{name}")) {
                        return Ok(value);
                    }
                }
            }
        }
        if let (Expr::Member(_, list, none), "include?") = (&base, name) {
            if list == "names" && none.is_empty() {
                return Ok(known());
            }
        }
        if name == "respond_to?" {
            return Ok(known());
        }
        let base = self.translate(base)?;
        if let [Expr::Call(kind, block)] = args.as_slice() {
            if kind == "block" {
                return self.list_block(base, name, block.clone());
            }
        }
        if let ("sub" | "gsub", [Expr::Call(kind, pattern), Expr::Text(to)]) =
            (name, args.as_slice())
        {
            if let ("pattern", [Expr::Text(pattern)]) = (kind.as_str(), pattern.as_slice()) {
                return replaced(base, name, pattern, to);
            }
        }
        let args = self.list(args)?;
        let method = |base: Expr, name: &str, args: Vec<Expr>| Ok(base.member(name, args));
        match (name, args.len()) {
            ("names", 0) if base == object() => Ok(all_names()),
            ("include?", 1) if is_call(&base, NAMES) => match &args[0] {
                Expr::Text(name) => Ok(has(name)),
                _ => Err("a property name is worked out by the script".into()),
            },
            ("to_s" | "strip" | "downcase" | "upcase", 0) if base == Expr::Nothing => Ok(empty()),
            ("to_s" | "to_sym", 0) if matches!(base, Expr::Text(_)) => Ok(base),
            ("downcase", 0) if matches!(base, Expr::Text(_)) => match base {
                Expr::Text(text) => Ok(Expr::text(text.to_lowercase())),
                base => Ok(base),
            },
            ("to_s" | "strip", 0) if is_trimmed(&base) => Ok(base),
            ("nil?", 0) if base == object() => Ok(Expr::Flag(false)),
            ("nil?", 0) if is_known(&base) => Ok(Expr::Flag(false)),
            ("nil?", 0) => self.operation(Op::Same, base, Expr::Nothing),
            ("to_s", 1) | ("to_formatted_s", 1) => {
                let Expr::Text(unit) = &args[0] else {
                    return Err("a unit could not be read".into());
                };
                Formatter {
                    unit: Some(unit.clone()),
                    fractions: true,
                    ..Formatter::default()
                }
                .apply(base)
            }
            ("to_s", 0) if matches!(base, Expr::Text(_) | Expr::Join(_)) => Ok(base),
            ("to_s", 0) => Ok(shown(base).member(name, args)),
            ("strip", 0) if matches!(base, Expr::Text(_)) => match base {
                Expr::Text(text) => Ok(Expr::text(text.trim())),
                base => Ok(base),
            },
            ("empty?", 0) if matches!(base, Expr::Text(_)) => {
                Ok(Expr::Flag(base == empty()))
            }
            ("compact", 0) if fixed_list(&base).is_some() => Ok(Expr::List(without_blanks(base))),
            (
                "to_s" | "to_f" | "to_i" | "abs" | "in" | "ft" | "mm" | "cm" | "m" | "to_in"
                | "to_ft" | "to_mm" | "to_cm" | "to_m" | "to_sq_ft" | "to_sq_m" | "to_cu_ft"
                | "to_cu_yd" | "to_cu_m" | "strip" | "capitalize" | "first" | "last" | "compact",
                0,
            ) => method(base, name, args),
            ("round" | "ceil" | "floor", 0 | 1) => method(base, name, args),
            ("inch" | "inches", 0) => method(base, "in", args),
            ("feet" | "foot", 0) => method(base, "ft", args),
            ("upcase", 0) => method(base, "upper", args),
            ("downcase", 0) => method(base, "lower", args),
            ("empty?", 0) => method(base, "empty", args),
            ("zero?", 0) => Ok(Expr::binary(Op::Same, base, Expr::Number(0.))),
            ("length" | "size", 0) if text_like(&base) => method(base, "length", args),
            ("start_with?", 1) => method(base, "starts_with", args),
            ("end_with?", 1) => method(base, "ends_with", args),
            ("include?", 1) => Ok(match base {
                Expr::List(list) if !list.is_empty() => {
                    Expr::call("one_of", args.into_iter().chain(list).collect())
                }
                base => base.member("contains", args),
            }),
            ("gsub", 2) => method(base, "replace", args),
            ("divmod", 1) => {
                let by = args.into_iter().next().unwrap_or(Expr::Number(1.));
                let whole = Expr::binary(Op::Divide, base.clone(), by.clone());
                Ok(Expr::List(vec![
                    Expr::call("floor", vec![whole]),
                    Expr::call("mod", vec![base, by]),
                ]))
            }
            ("join", 0 | 1) => {
                let between = args.into_iter().next().unwrap_or_else(empty);
                match base {
                    Expr::Call(kind, mut parts) if kind == MAPPED && parts.len() == 2 => {
                        let before = parts.remove(1);
                        Ok(Expr::call("join", vec![parts.remove(0), between, before]))
                    }
                    Expr::List(list) if list.iter().any(|item| is_call(item, MAYBE)) => {
                        // Lines that do not apply are left out.
                        let list = list
                            .into_iter()
                            .map(|item| match item {
                                Expr::Call(kind, mut parts) if kind == MAYBE && parts.len() == 2 => {
                                    let value = parts.remove(1);
                                    choose(parts.remove(0), value, empty())
                                }
                                item => item,
                            })
                            .collect();
                        let list = Expr::call("compact", vec![Expr::List(list)]);
                        Ok(Expr::call("join", vec![list, between]))
                    }
                    base => Ok(match (fixed_list(&base), &between) {
                        (Some(list), Expr::Text(between)) => Expr::text(list.join(between)),
                        _ => base.member("join", vec![between]),
                    }),
                }
            }
            ("send" | "public_send", 1) => match &args[0] {
                Expr::Text(property) if canonical(property).is_none() && property != "object_type" => {
                    Ok(Expr::call(MISSING, vec![Expr::text(property.as_str())]))
                }
                Expr::Text(property) => self.property(base, property),
                _ => Err("a property name is worked out by the script".into()),
            },
            // A material record stands for the layer that holds it.
            ("material_data" | "material", 0) if !matches!(base, Expr::List(_)) => Ok(base),
            ("description" | "name", 0) if layer_like(&base) => {
                Ok(base.member("material", Vec::new()))
            }
            (_, 0) => self.property(base, name),
            _ => Err(format!("the script method {name} is not supported")),
        }
    }

    fn property(&mut self, base: Expr, name: &str) -> Read<Expr> {
        if name == "names" {
            return Err("it lists the names of all properties".into());
        }
        if name == "object_type" && base == object() {
            // Furniture and cabinets go by the category in the library.
            let [category, kind] = ["category", "kind"].map(|n| Expr::Name(n.into()));
            return Ok(Expr::call("try", vec![category, kind]));
        }
        let Some(name) = canonical(name) else {
            return Err(format!("the property {name} has no match in HomeCraft"));
        };
        // A property of the attached object needs no owner in front of it.
        Ok(if base == object() {
            Expr::Name(name.into())
        } else {
            base.member(name, Vec::new())
        })
    }

    /// `list.map { |item| text }`, `reject { |item| item.empty? }` and the
    /// short forms of both.
    fn list_block(&mut self, base: Expr, name: &str, block: Vec<Expr>) -> Read<Expr> {
        let [Expr::Text(item), body] = block.as_slice() else {
            return Err("it uses a script block".into());
        };
        let mut apply = |value: Expr| {
            let old = self
                .names
                .insert(item.clone(), Variable::Value(value));
            let result = self.translate(body.clone());
            match old {
                Some(old) => self.names.insert(item.clone(), old),
                None => self.names.remove(item),
            };
            result
        };
        match (name, base) {
            ("map" | "collect", base) if is_call(&base, NAMES) => Ok(base),
            ("map" | "collect", Expr::List(list)) => {
                list.into_iter().map(apply).collect::<Read<_>>().map(Expr::List)
            }
            ("map" | "collect", base) => {
                let marker = Expr::Name(ITEM.into());
                let layer = marker.clone().member("material", Vec::new());
                let before = match apply(marker.clone())? {
                    value if value == layer || value == marker => empty(),
                    Expr::Join(mut parts)
                        if parts.len() == 2
                            && matches!(parts[0], Expr::Text(_))
                            && (parts[1] == layer || parts[1] == marker) =>
                    {
                        parts.remove(0)
                    }
                    _ => return Err("a list is changed item by item".into()),
                };
                Ok(Expr::call(MAPPED, vec![base, before]))
            }
            ("reject", base) => {
                let test = apply(Expr::Name(ITEM.into()))?;
                let blank = |e: &Expr| matches!(e, Expr::Member(_, name, _) if name == "empty");
                let nothing = matches!(&test, Expr::Binary(Op::Same, _, b) if **b == Expr::Nothing);
                if blank(&test) || nothing || test.any(&blank) {
                    Ok(if fixed_list(&base).is_some() {
                        Expr::List(without_blanks(base))
                    } else {
                        base.member("compact", Vec::new())
                    })
                } else {
                    Err("a list is filtered by the script".into())
                }
            }
            ("each" | "each_with_index" | "times", _) => Err("it uses a loop".into()),
            _ => Err(format!("the script method {name} is not supported")),
        }
    }
}

/// The items of a list that holds nothing but fixed text.
fn fixed_list(list: &Expr) -> Option<Vec<&str>> {
    let Expr::List(list) = list else {
        return None;
    };
    list.iter()
        .map(|item| match item {
            Expr::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn without_blanks(list: Expr) -> Vec<Expr> {
    let Expr::List(mut list) = list else {
        return Vec::new();
    };
    list.retain(|item| !matches!(item, Expr::Text(text) if text.trim().is_empty()));
    list
}

/// Text without spaces around it.
fn is_trimmed(expr: &Expr) -> bool {
    match expr {
        Expr::Text(text) => {
            text.trim() == text
                && !text.contains(['\n', '\t'])
                && !text.contains("  ")
                && !text.to_lowercase().starts_with("default:")
        }
        Expr::Member(_, name, args) if args.is_empty() && name == "strip" => true,
        Expr::Member(base, name, _) if matches!(name.as_str(), "upper" | "lower") => {
            is_trimmed(base)
        }
        _ => false,
    }
}

fn text_like(expr: &Expr) -> bool {
    match expr {
        Expr::Text(_) | Expr::Join(_) | Expr::List(_) => true,
        Expr::Member(_, name, _) => {
            matches!(
                name.as_str(),
                "to_s" | "strip" | "upper" | "lower" | "replace" | "layers" | "compact"
            )
        }
        Expr::Name(name) => name == "layers",
        _ => false,
    }
}

fn layer_like(expr: &Expr) -> bool {
    match expr {
        Expr::Name(name) => name == ITEM,
        Expr::Index(base, _) => matches!(&**base, Expr::Name(n) if n == "layers")
            || matches!(&**base, Expr::Member(_, n, _) if n == "layers"),
        Expr::Member(base, name, _) => {
            matches!(name.as_str(), "first" | "last")
                && (matches!(&**base, Expr::Name(n) if n == "layers")
                    || matches!(&**base, Expr::Member(_, n, _) if n == "layers"))
        }
        _ => false,
    }
}

/// Only the plainest patterns: fixed text, or fixed text at the start.
fn replaced(base: Expr, method: &str, pattern: &str, to: &str) -> Read<Expr> {
    // Names in HomeCraft have no such prefix and no repeated spaces.
    let tidy = matches!((pattern, to), (r"\Adefault:\s*" | r"(?i)\Adefault:\s*", "") | (r"\s+", " "));
    if tidy && is_trimmed(&base) {
        return Ok(base);
    }
    let (start, fixed) = match pattern.strip_prefix('^') {
        Some(rest) => (true, rest),
        None => (false, pattern),
    };
    let plain = !fixed.is_empty()
        && fixed
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '"' | '\''));
    if plain && start && to.is_empty() {
        Ok(base.member("trim_start", vec![Expr::text(fixed)]))
    } else if plain && !start && method == "gsub" {
        Ok(base.member("replace", vec![Expr::text(fixed), Expr::text(to)]))
    } else {
        Err("it uses a text pattern".into())
    }
}

/// `%s`, `%d` and `%.2f`.
fn printf(format: &str, args: Vec<Expr>) -> Read<Expr> {
    let bad = || "a number format could not be read".to_owned();
    let mut args = args.into_iter();
    let mut parts = Vec::new();
    let mut rest = format;
    while let Some(start) = rest.find('%') {
        parts.push(Expr::text(&rest[..start]));
        rest = &rest[start + 1..];
        let kind = rest.find(|c: char| c.is_ascii_alphabetic() || c == '%');
        let (spec, tail) = rest.split_at(kind.ok_or_else(bad)?);
        rest = &tail[1..];
        if tail.starts_with('%') {
            parts.push(Expr::text("%"));
            continue;
        }
        let value = args.next().ok_or_else(bad)?;
        parts.push(match (tail.as_bytes()[0], spec) {
            (b's', "") => value,
            (b'd' | b'i', "") => value.member("to_i", Vec::new()),
            (b'f', spec) => {
                let places: f64 = match spec.strip_prefix('.') {
                    Some(places) => places.parse().map_err(|_| bad())?,
                    None if spec.is_empty() => 6.,
                    None => return Err(bad()),
                };
                Expr::call("fixed", vec![value, Expr::Number(places)])
            }
            _ => return Err(bad()),
        });
    }
    parts.push(Expr::text(rest));
    Ok(Expr::joined(parts))
}

impl Formatter {
    fn apply(&self, value: Expr) -> Read<Expr> {
        let mut args = vec![value];
        let unit = self.unit.as_deref().unwrap_or("").trim();
        if self.fractions {
            args.extend(self.denominator.map(Expr::Number));
            return match unit {
                "'-\"" | "'-" | "' \"" | "'\"" | "ft-in" => Ok(Expr::call("feet_inches", args)),
                "\"" | "in" | "" if self.hide_unit || unit.is_empty() => {
                    Ok(Expr::call("fraction", args))
                }
                "\"" | "in" => Ok(Expr::call("inches", args)),
                _ => Err(format!("the unit {unit} cannot show fractions")),
            };
        }
        let unit = match unit {
            "'-\"" => return Ok(Expr::call("feet_inches", args)),
            "" => "in",
            "ft\u{b2}" | "sqft" => "sq ft",
            "m\u{b2}" => "sq m",
            "ft\u{b3}" | "cuft" => "cu ft",
            "yd\u{b3}" => "cu yd",
            "m\u{b3}" => "cu m",
            "\"" | "in" | "'" | "ft" | "mm" | "cm" | "m" | "sq ft" | "cu ft" | "sq in"
            | "cu yd" => unit,
            _ => return Err(format!("the unit {unit} is not supported")),
        };
        let places = Expr::Number(self.places.unwrap_or(2.));
        if self.hide_unit {
            let method = match unit {
                "\"" | "in" => "to_in",
                "'" | "ft" => "to_ft",
                "mm" => "to_mm",
                "cm" => "to_cm",
                "m" => "to_m",
                "sq ft" => "to_sq_ft",
                "cu ft" => "to_cu_ft",
                "cu yd" => "to_cu_yd",
                _ => return Err(format!("the unit {unit} is not supported")),
            };
            let value = args.remove(0).member(method, Vec::new());
            return Ok(value.member("round", vec![places]));
        }
        args.extend([Expr::text(unit), places]);
        Ok(Expr::call("format", args))
    }
}

/// Text and references only, so the macro does not need to be live.
fn plain_text(expr: &Expr) -> Option<String> {
    let parts = match expr {
        Expr::Join(parts) => parts.as_slice(),
        other => std::slice::from_ref(other),
    };
    let mut out = String::new();
    for part in parts {
        match part {
            // Fixed text that looks like a reference would change its meaning.
            Expr::Text(text) if !has_macro_token(text.as_bytes()) => out.push_str(text),
            Expr::Macro(name) => out.push_str(&format!("%{name}%")),
            _ => return None,
        }
    }
    (!has_macro_token(out.as_bytes()) || parts.iter().any(|p| matches!(p, Expr::Macro(_))))
        .then_some(out)
}

fn find_missing(expr: &Expr, found: &mut Option<String>) {
    match expr {
        Expr::Call(kind, args) if kind == MISSING => {
            if let [Expr::Text(name)] = args.as_slice() {
                found.get_or_insert_with(|| name.clone());
            }
        }
        _ => expr.children().into_iter().for_each(|e| find_missing(e, found)),
    }
}

fn finished(expr: Expr) -> Read<Translated> {
    if let Some(text) = plain_text(&expr) {
        return Ok(Translated::Text(text));
    }
    let mut missing = None;
    find_missing(&expr, &mut missing);
    if let Some(name) = missing {
        return Err(format!("the property {name} has no match in HomeCraft"));
    }
    if expr.any(&|e| is_call(e, NAMES)) {
        return Err("it lists the names of all properties".into());
    }
    if expr.any(&|e| {
        matches!(e, Expr::Call(name, _) | Expr::Name(name) if name.starts_with('\u{1}'))
    }) {
        return Err("a check in the script could not be translated".into());
    }
    let source = expr.source();
    if source.len() > MAX_SOURCE {
        return Err("the macro is too large".into());
    }
    // The stored text must mean exactly what was translated.
    let same = read(&source).is_ok_and(|again| again.source() == source);
    if !same {
        return Err("the macro is too complex".into());
    }
    check(&expr).map_err(|e| lower_first(e.trim_end_matches('.')))?;
    Ok(Translated::Live(source))
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Translate one Chief macro, or say why it cannot follow the plan.
pub(crate) fn translate(source: &str, evaluated: bool) -> Read<Translated> {
    let body = source.trim();
    if body.is_empty() {
        return Err("the macro is empty".into());
    }
    if source.len() > MAX_IMPORT {
        return Err("the macro is too large".into());
    }
    let source = source.replace("\r\n", "\n");
    if !evaluated {
        if source.contains("#{") {
            return Err("it mixes text and script".into());
        }
        return template(&source).and_then(finished);
    }
    let script = Script::new(&source).and_then(|mut script| {
        let value = script.block(&[])?.unwrap_or(Expr::Nothing);
        finished(value)
    });
    let reason = match script {
        Ok(result) => return Ok(result),
        Err(reason) => reason,
    };
    // Some macros are marked as scripts but only hold text with names.
    let lines: Vec<&str> = source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .skip_while(|line| *line == "begin")
        .take_while(|line| !line.starts_with("rescue") && *line != "end")
        .collect();
    let names_only = lines.iter().any(|line| has_macro_token(line.as_bytes()))
        && !lines
            .iter()
            .any(|line| line.contains(['=', '$', '|', '{', '"']) && !line.contains('%'))
        && !source.contains("#{");
    if names_only {
        if let Ok(result) = template(&lines.join("\n")).and_then(finished) {
            return Ok(result);
        }
    }
    if let Some(text) = channel(&lines, &source) {
        return Ok(Translated::Manual(
            text,
            "reads a schedule add-on, so type its value once",
        ));
    }
    // Trouble while reading means the macro is a longer program.
    let reason = lower_first(reason.trim_end_matches('.'));
    let unread = ["understood here", "is missing", "is not complete", "more than one step"];
    Err(if unread.iter().any(|end| reason.ends_with(end)) {
        "it is a longer script, and scripts are never run".into()
    } else {
        reason
    })
}

/// Readers of a schedule add-on name one channel. Its values are not in the
/// export, so the macro keeps a name to fill in.
fn channel(lines: &[&str], source: &str) -> Option<String> {
    if !source.contains("$mados_schedule_values") {
        return None;
    }
    lines.iter().find_map(|line| {
        if let Some(key) = line
            .strip_prefix("macros.")
            .filter(|s| s.starts_with("MADOS_TOP_") && valid_macro_name(s.as_bytes()))
        {
            return Some(format!("%{key}%"));
        }
        let (name, value) = line.split_once('=')?;
        let value = value.trim().trim_matches('"');
        let named = matches!(name.trim(), "channel" | "c")
            && (2..=16).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
        named.then(|| format!("%schedule.{value}%"))
    })
}
