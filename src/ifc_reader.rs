//! Decode STEP records and build a private drawing from the caller's catalog.
#![forbid(unsafe_code)]
use super::*;
use std::ffi::OsString;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;

/// Offsets into the original file and the value table. A STEP file is
/// limited to 32 MiB and three million tokens. Each descriptor is 12 bytes
/// and owns no pointer into either allocation.
#[derive(Copy, Clone, Debug, Default)]
struct Token {
    start: u32,
    end: u32,
    span: u32,
}
impl Token {
    fn new(start: usize, end: usize, span: usize) -> Option<Self> {
        Some(Self {
            start: u32::try_from(start).ok()?,
            end: u32::try_from(end).ok()?,
            span: u32::try_from(span).ok()?,
        })
    }
    fn text(self, source: &[u8]) -> &[u8] {
        source
            .get(self.start as usize..self.end as usize)
            .unwrap_or_default()
    }
}

/// A value is a checked span of the token table, including its descendants.
#[derive(Copy, Clone, Default)]
struct Value<'file> {
    source: &'file [u8],
    tokens: &'file [Token],
}

impl<'file> Value<'file> {
    fn at(source: &'file [u8], tokens: &'file [Token], i: usize) -> Self {
        let Some(tail) = tokens.get(i..) else {
            return Self::default();
        };
        let Some(first) = tail.first() else {
            return Self::default();
        };
        let Some(tokens) = tail.get(..first.span as usize) else {
            return Self::default();
        };
        Self { source, tokens }
    }
    fn is_null(self) -> bool {
        self.tokens.is_empty()
    }
    fn text(self) -> &'file [u8] {
        self.tokens
            .first()
            .map_or(&[], |token| token.text(self.source))
    }
    fn children(self) -> impl Iterator<Item = Self> + 'file {
        part21::children(self.tokens).map(move |i| Self::at(self.source, self.tokens, i))
    }
}

#[derive(Clone, Copy)]
enum Relation {
    Level,
    Parent,
    Wall,
    Fill,
    Opening,
    Material,
    InstanceType,
}

/// Only these append-only collections receive back references. Reopen
/// the row through the drawing at use time, never retain its address.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum ImportTarget {
    #[default]
    Missing,
    Level(usize),
    Wall(i32),
    Assembly(i32),
}

/// Entity links are one-based positions in the sorted table. Zero denotes
/// no link. The table never grows during conversion. Only each row's
/// relationship and conversion state are mutable.
#[derive(Default, Debug)]
struct Item {
    ref_: i32,
    index: usize,
    type_: Token,
    links: [std::cell::Cell<u32>; 7],
    associations: std::cell::Cell<i32>,
    contained: std::cell::Cell<bool>,
    consumed: std::cell::Cell<bool>,
    target: std::cell::Cell<ImportTarget>,
}

#[derive(Copy, Clone, Default)]
struct Entity<'file> {
    file: Option<&'file part21::Index<'file>>,
    slot: usize,
}

impl std::fmt::Debug for Entity<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Entity").field(&self.number()).finish()
    }
}

impl PartialEq for Entity<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self.file, other.file) {
            (None, None) => true,
            (Some(a), Some(b)) => std::ptr::eq(a, b) && self.slot == other.slot,
            _ => false,
        }
    }
}
impl Eq for Entity<'_> {}

impl<'file> Entity<'file> {
    fn at(file: &'file part21::Index<'file>, slot: usize) -> Self {
        if slot < file.items.len() {
            Self {
                file: Some(file),
                slot,
            }
        } else {
            Self::default()
        }
    }
    fn is_null(self) -> bool {
        self.file.is_none()
    }
    fn row(self) -> Option<&'file Item> {
        self.file?.items.get(self.slot)
    }
    fn number(self) -> i32 {
        self.row().map_or(0, |row| row.ref_)
    }
    fn kind(self) -> &'file [u8] {
        self.file
            .zip(self.row())
            .map_or(&[], |(file, row)| row.type_.text(file.source))
    }
    fn arguments(self) -> Value<'file> {
        self.file
            .zip(self.row())
            .map_or_else(Value::default, |(file, row)| {
                Value::at(file.source, &file.values, row.index)
            })
    }
    fn link(self, kind: Relation) -> Self {
        let Some((file, row)) = self.file.zip(self.row()) else {
            return Self::default();
        };
        let Some(i) = row.links[kind as usize].get().checked_sub(1) else {
            return Self::default();
        };
        Self::at(file, i as usize)
    }
    fn connect(self, kind: Relation, to: Self) {
        let Some(row) = self.row() else { return };
        let slot = match (self.file, to.file) {
            (Some(a), Some(b)) if std::ptr::eq(a, b) => u32::try_from(to.slot + 1).unwrap_or(0),
            _ => 0,
        };
        row.links[kind as usize].set(slot);
    }
    fn associations(self) -> i32 {
        self.row().map_or(0, |r| r.associations.get())
    }
    fn set_associations(self, n: i32) {
        if let Some(row) = self.row() {
            row.associations.set(n)
        }
    }
    fn consumed(self) -> bool {
        self.row().is_some_and(|r| r.consumed.get())
    }
    fn set_consumed(self, value: bool) {
        if let Some(row) = self.row() {
            row.consumed.set(value)
        }
    }
    fn contained(self) -> bool {
        self.row().is_some_and(|r| r.contained.get())
    }
    fn mark_contained(self) {
        if let Some(row) = self.row() {
            row.contained.set(true)
        }
    }
    fn target(self) -> ImportTarget {
        self.row().map_or(ImportTarget::Missing, |r| r.target.get())
    }
    fn bind(self, target: ImportTarget) {
        if let Some(row) = self.row() {
            row.target.set(target)
        }
    }
}

/// Links are numbered from one, and zero ends the chain.
#[derive(Copy, Clone, Default)]
struct Association<'file> {
    set: Entity<'file>,
    next: i32,
}

/// Geometry traversal shares one limit across references and coordinates.
/// Linked entities remain read-only while visits consume the same budget.
#[derive(Default)]
struct VisitBudget(std::cell::Cell<i32>);
impl VisitBudget {
    fn exhausted(&self) -> bool {
        self.0.get() <= 0
    }
    fn charge(&self) {
        self.0.set((self.0.get() - 1).max(0))
    }
}

#[derive(Default)]
struct Step<'file> {
    file: Option<&'file part21::Index<'file>>,
    budget: VisitBudget,
    links: Vec<Association<'file>>,
    rejected: i32,
    vertices: i32,
    project: Entity<'file>,
    site: Entity<'file>,
    application: Entity<'file>,
    omissions: Vec<(String, i32)>,
    scale: f64,
    angle_scale: f64,
    units: &'static str,
    shift: V,
    assumed: bool,
}

impl<'file> Step<'file> {
    fn start(file: &'file part21::Index<'file>, budget: i32) -> Self {
        Self {
            file: Some(file),
            budget: VisitBudget(std::cell::Cell::new(budget.max(0))),
            ..Default::default()
        }
    }
    fn is_native_export(&self) -> bool {
        let name = arg(self.application, 2);
        eq(name, c"'HomeCraft'") || eq(name, c"'Open Architect'")
    }
    fn entities(&self) -> impl Iterator<Item = Entity<'file>> + 'file {
        self.file
            .into_iter()
            .flat_map(|file| (0..file.items.len()).map(move |i| Entity::at(file, i)))
    }
    fn item(&self, i: i32) -> Entity<'file> {
        self.file
            .zip(usize::try_from(i).ok())
            .map_or_else(Entity::default, |(file, i)| Entity::at(file, i))
    }
    fn header(&self, schema: bool) -> Value<'file> {
        let Some(file) = self.file else {
            return Value::default();
        };
        let index = if schema { file.schema } else { file.header };
        index.map_or_else(Value::default, |i| Value::at(file.source, &file.values, i))
    }
}

/// Reading STEP physical files (ISO 10303-21), with no access to raw memory.
mod part21 {
    use super::{Item, Token, MAX_ENTITIES};

    const MAX_VALUES: usize = 3_000_000;
    const MAX_DEPTH: usize = 48;
    /// Labels stop here, which leaves room for one more character and a NUL in
    /// the buffers that receive them.
    const LABEL_LIMIT: usize = 1018;

    /// The values and items of a file. Items are sorted by their number.
    pub struct Index<'file> {
        pub source: &'file [u8],
        pub items: Vec<Item>,
        pub values: Vec<Token>,
        pub header: Option<usize>,
        pub schema: Option<usize>,
    }

    /// White space in the C locale. Unlike the Rust test for ASCII white space
    /// this includes the vertical tab.
    fn is_space(b: u8) -> bool {
        matches!(b, b' ' | 9..=13)
    }

    struct Scanner<'a> {
        src: &'a [u8],
        pos: usize,
        values: Vec<Token>,
    }

    impl<'a> Scanner<'a> {
        fn rest(&self) -> &'a [u8] {
            &self.src[self.pos..]
        }

        fn peek(&self) -> Option<u8> {
            self.src.get(self.pos).copied()
        }

        fn eat(&mut self, b: u8) -> Option<()> {
            (self.peek()? == b).then(|| self.pos += 1)
        }

        /// Keywords are matched in any case.
        fn eat_word(&mut self, word: &[u8]) -> Option<()> {
            let start = self.rest().get(..word.len())?;
            start
                .eq_ignore_ascii_case(word)
                .then(|| self.pos += word.len())
        }

        /// Consume the bytes that satisfy `test`.
        fn take_while(&mut self, test: impl Fn(u8) -> bool) -> &'a [u8] {
            let rest = self.rest();
            let len = rest.iter().position(|&b| !test(b)).unwrap_or(rest.len());
            self.pos += len;
            &rest[..len]
        }

        /// Skip white space and comments. An open comment runs to the end.
        fn space(&mut self) {
            loop {
                self.take_while(is_space);
                if !self.rest().starts_with(b"/*") {
                    return;
                }
                let body = self.pos + 2;
                self.pos = self.src[body..]
                    .windows(2)
                    .position(|pair| pair == b"*/")
                    .map_or(self.src.len(), |len| body + len + 2);
            }
        }

        /// Consume a string, in which a doubled quote stands for a quote.
        fn string(&mut self) -> Option<()> {
            self.eat(b'\'')?;
            loop {
                self.take_while(|b| b != b'\'');
                self.eat(b'\'')?;
                if self.eat(b'\'').is_none() {
                    return Some(());
                }
            }
        }

        /// Scan a word, string, list or typed value, and any space after it.
        fn value(&mut self, depth: usize) -> Option<()> {
            if depth > MAX_DEPTH || self.values.len() >= MAX_VALUES {
                return None;
            }
            let index = self.values.len();
            self.values.push(Token::default());
            self.space();
            let start = self.pos;
            if self.peek() == Some(b'\'') {
                self.string()?;
            } else {
                self.take_while(|b| !is_space(b) && !b"(),/;".contains(&b));
            }
            let text = &self.src[start..self.pos];
            self.space();
            if self.eat(b'(').is_some() {
                self.space();
                if self.peek() != Some(b')') {
                    self.value(depth + 1)?;
                    while self.eat(b',').is_some() {
                        self.value(depth + 1)?;
                    }
                }
                self.eat(b')')?;
                self.space();
            } else if text.is_empty() {
                return None;
            }
            self.values[index] = Token::new(start, start + text.len(), self.values.len() - index)?;
            Some(())
        }

        /// Scan the parameters that end a statement, and return their index.
        fn parameters(&mut self) -> Option<usize> {
            self.space();
            if self.peek()? != b'(' {
                return None;
            }
            let index = self.values.len();
            self.value(0)?;
            self.eat(b';')?;
            Some(index)
        }

        /// Skip a header statement that the importer does not use.
        fn statement(&mut self) -> Option<()> {
            loop {
                match self.peek()? {
                    b';' => return self.eat(b';'),
                    b'\'' => self.string()?,
                    _ => {
                        self.pos += 1;
                        self.space();
                    }
                }
            }
        }

        /// Skip an item that combines several types, after its first bracket.
        fn combined(&mut self) -> Option<()> {
            let mut depth = 1;
            while depth != 0 {
                let b = self.peek()?;
                if b == b'\'' {
                    self.string()?;
                    continue;
                }
                match b {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
                if depth > MAX_DEPTH || b == b';' {
                    return None;
                }
                self.pos += 1;
                self.space();
            }
            self.space();
            self.eat(b';')
        }

        /// The number of an item.
        fn number(&mut self) -> Option<i32> {
            self.take_while(is_space);
            let _ = self.eat(b'+');
            let digits = self.take_while(|b| b.is_ascii_digit());
            item_number(digits.iter().fold(0u64, |number, b| {
                number.saturating_mul(10).saturating_add((b - b'0').into())
            }))
        }
    }

    /// Zero and the largest integer are not valid item numbers.
    fn item_number(number: u64) -> Option<i32> {
        i32::try_from(number)
            .ok()
            .filter(|&number| number > 0 && number != i32::MAX)
    }

    pub fn parse(src: &[u8]) -> Option<Index<'_>> {
        if src.len() > super::MAX_FILE_BYTES as usize {
            return None;
        }
        let mut scan = Scanner {
            src,
            pos: 0,
            values: Vec::new(),
        };
        scan.space();
        if scan.eat_word(b"\xef\xbb\xbf").is_some() {
            scan.space();
        }
        scan.eat_word(b"ISO-10303-21;")?;
        let (mut header, mut schema) = (None, None);
        loop {
            scan.space();
            if scan.eat_word(b"DATA;").is_some() {
                break;
            } else if scan.eat_word(b"FILE_NAME").is_some() {
                header = Some(scan.parameters()?);
            } else if scan.eat_word(b"FILE_SCHEMA").is_some() {
                schema = Some(scan.parameters()?);
            } else {
                scan.statement()?;
            }
        }
        let mut items: Vec<Item> = Vec::new();
        loop {
            scan.space();
            if scan.eat_word(b"ENDSEC;").is_some() {
                break;
            }
            if items.len() >= MAX_ENTITIES as usize {
                return None;
            }
            scan.eat(b'#')?;
            let ref_ = scan.number()?;
            scan.space();
            scan.eat(b'=')?;
            scan.space();
            let start = scan.pos;
            let name = scan.take_while(|b| b.is_ascii_alphanumeric() || b == b'_');
            if name.is_empty() {
                scan.eat(b'(')?;
                scan.combined()?;
                continue;
            }
            items.push(Item {
                ref_,
                index: scan.parameters()?,
                type_: Token::new(start, start + name.len(), 1)?,
                ..Default::default()
            });
        }
        items.sort_unstable_by_key(|item| item.ref_);
        if items.is_empty() || items.windows(2).any(|pair| pair[0].ref_ == pair[1].ref_) {
            return None;
        }
        Some(Index {
            source: src,
            items,
            values: scan.values,
            header,
            schema,
        })
    }

    /// The position of each child in a value and its descendants.
    pub fn children(list: &[Token]) -> impl Iterator<Item = usize> + '_ {
        let mut next = 1usize;
        std::iter::from_fn(move || {
            let index = next;
            next = next.checked_add(list.get(index)?.span.max(1) as usize)?;
            Some(index)
        })
    }

    /// The item number in the digits of a reference.
    pub fn reference(digits: &[u8]) -> Option<i32> {
        if !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        item_number(std::str::from_utf8(digits).ok()?.parse().ok()?)
    }

    /// Malformed and unreasonably large numbers read as zero.
    pub fn real(text: &[u8]) -> f64 {
        std::str::from_utf8(text)
            .ok()
            .and_then(|text| text.parse::<f64>().ok())
            .filter(|x| x.abs() <= 1e12)
            .unwrap_or(0.0)
    }

    fn hex(digits: &[u8]) -> Option<u32> {
        digits.iter().try_fold(0u32, |value, &b| {
            Some((value << 4) | char::from(b).to_digit(16)?)
        })
    }

    fn push(out: &mut Vec<u8>, c: char) {
        out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }

    /// Decode a quoted string. Other values have no label. A decoded label is
    /// empty if it is not valid UTF-8, and a broken escape ends the label early.
    pub fn label(text: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let [b'\'', body @ .., _] = text else {
            return out;
        };
        let _ = decode(body, &mut out);
        if std::str::from_utf8(&out).is_err() {
            out.clear();
        }
        out
    }

    fn decode(mut rest: &[u8], out: &mut Vec<u8>) -> Option<()> {
        while !rest.is_empty() && out.len() < LABEL_LIMIT {
            rest = match rest {
                // The code page used by \S\ is always taken to be Latin-1.
                [b'\\', b'P', _, b'\\', rest @ ..] => rest,
                [b'\\', b'X', b'\\', a, b, rest @ ..] => {
                    let c = hex(&[*a, *b]).filter(|&c| c != 0)?;
                    push(out, char::from(c as u8));
                    rest
                }
                [b'\\', b'S', b'\\', c, rest @ ..] => {
                    push(out, char::from(c.checked_add(128)?));
                    rest
                }
                [b'\\', b'X', b'2', b'\\', rest @ ..] => wide(rest, 4, out)?,
                [b'\\', b'X', b'4', b'\\', rest @ ..] => wide(rest, 8, out)?,
                [b'\'', b'\'', rest @ ..] => {
                    out.push(b'\'');
                    rest
                }
                [b'\\', b'\\', rest @ ..] => {
                    out.push(b'\\');
                    rest
                }
                [b, rest @ ..] => {
                    out.push(*b);
                    rest
                }
                [] => return Some(()),
            };
        }
        Some(())
    }

    /// Decode UTF-16 or UTF-32 digits up to their end mark, and return the text
    /// after it. Surrogates without a partner are left out.
    fn wide<'a>(mut rest: &'a [u8], digits: usize, out: &mut Vec<u8>) -> Option<&'a [u8]> {
        const END: &[u8] = b"\\X0\\";
        while rest.len() >= digits && !rest.starts_with(END) {
            let (unit, tail) = rest.split_at(digits);
            if digits == 8 && !unit.starts_with(b"00") {
                return None;
            }
            let unit = hex(unit).filter(|unit| (1..=0x10ffff).contains(unit))?;
            if out.len() >= LABEL_LIMIT {
                return None;
            }
            rest = tail;
            let c = if digits == 4 && (0xd800..0xdc00).contains(&unit) && rest.len() >= 4 {
                let (low, tail) = rest.split_at(4);
                rest = tail;
                let pair = [unit as u16, hex(low).unwrap_or(0xffff) as u16];
                char::decode_utf16(pair).next().and_then(Result::ok)
            } else {
                char::from_u32(unit)
            };
            if let Some(c) = c {
                push(out, c);
            }
        }
        rest.strip_prefix(END)
    }
}

fn eq(t: Value<'_>, key: &CStr) -> bool {
    !t.is_null() && t.text().eq_ignore_ascii_case(key.to_bytes())
}
fn isa(e: Entity<'_>, key: &CStr) -> bool {
    !e.is_null() && e.kind().eq_ignore_ascii_case(key.to_bytes())
}
fn item_count(s: &Step<'_>) -> i32 {
    s.file.map_or(0, |file| file.items.len() as i32)
}
fn item_at<'file>(s: &Step<'file>, i: i32) -> Entity<'file> {
    s.item(i)
}
fn association<'file>(s: &Step<'file>, link: i32) -> Association<'file> {
    link.checked_sub(1)
        .and_then(|n| usize::try_from(n).ok())
        .and_then(|i| s.links.get(i))
        .copied()
        .unwrap_or_default()
}

fn nth(list: Value<'_>, index: i32) -> Value<'_> {
    usize::try_from(index)
        .ok()
        .and_then(|i| list.children().nth(i))
        .unwrap_or_default()
}

fn child_tokens<'file>(list: Value<'file>) -> impl Iterator<Item = Value<'file>> + 'file {
    list.children()
}

fn arg(e: Entity<'_>, index: i32) -> Value<'_> {
    nth(e.arguments(), index)
}

fn real(mut t: Value<'_>) -> f64 {
    while !t.is_null() && t.text().len() <= 64 {
        if t.tokens.len() == 1 {
            return part21::real(t.text());
        }
        t = nth(t, 0);
    }
    0.
}

fn lookup<'file>(s: &Step<'file>, t: Value<'_>) -> Entity<'file> {
    let [b'#', digits @ ..] = t.text() else {
        return Entity::default();
    };
    if !(1..=10).contains(&digits.len()) || s.budget.exhausted() {
        return Entity::default();
    }
    s.budget.charge();
    let Some(file) = s.file else {
        return Entity::default();
    };
    part21::reference(digits)
        .and_then(|id| file.items.binary_search_by_key(&id, |item| item.ref_).ok())
        .map_or_else(Entity::default, |i| Entity::at(file, i))
}

fn link_to<'file>(s: &Step<'file>, e: Entity<'file>, index: i32) -> Entity<'file> {
    lookup(s, arg(e, index))
}

fn label(t: Value<'_>, out: &mut [i8; 1024]) {
    out.fill(0);
    for (to, from) in out[..1023].iter_mut().zip(part21::label(t.text())) {
        *to = from as i8
    }
}

fn read_entity_id(obj: &mut PlanEdit<'_>, e: Entity<'_>, key: &CStr) {
    let mut guid = [0; 1024];
    label(arg(e, 0), &mut guid);
    let name = fixed_cstr(&guid);
    if parse_guid(name.to_bytes()).is_some() {
        obj.set_text(key, name)
    }
}

fn unpack(t: Value<'_>) -> Value<'_> {
    if t.tokens.len() > 1 {
        nth(t, 0)
    } else {
        t
    }
}

fn specification<'file>(
    s: &Step<'file>,
    mut e: Entity<'file>,
    set: Option<&CStr>,
    key: &CStr,
) -> Value<'file> {
    for _ in 0..2 {
        if e.is_null() {
            break;
        }
        let mut link = e.associations();
        while link != 0 && !s.budget.exhausted() {
            s.budget.charge();
            let Association {
                set: definition,
                next,
            } = association(s, link);
            link = next;
            if set.is_some_and(|wanted| !eq(arg(definition, 2), wanted)) {
                continue;
            }
            let quantity = isa(definition, c"IFCELEMENTQUANTITY");
            let list = arg(definition, if quantity { 5 } else { 4 });
            for value in list.children() {
                if s.budget.exhausted() {
                    return Value::default();
                }
                let entry = lookup(s, value);
                if eq(arg(entry, 0), key) && (quantity || isa(entry, c"IFCPROPERTYSINGLEVALUE")) {
                    return arg(entry, if quantity { 3 } else { 2 });
                }
            }
        }
        e = e.link(Relation::InstanceType);
    }
    Value::default()
}

fn unit_factor(s: &Step<'_>, e: Entity<'_>, angle: bool, depth: i32) -> f64 {
    if depth > 4
        || !eq(
            arg(e, 1),
            if angle {
                c".PLANEANGLEUNIT."
            } else {
                c".LENGTHUNIT."
            },
        )
    {
        return 0.;
    }
    if isa(e, c"IFCSIUNIT") && eq(arg(e, 3), if angle { c".RADIAN." } else { c".METRE." }) {
        let prefix = arg(e, 2);
        return [
            (c"$", 1.),
            (c".MILLI.", 0.001),
            (c".CENTI.", 0.01),
            (c".DECI.", 0.1),
            (c".KILO.", 1000.),
            (c".MICRO.", 1e-6),
            (c".DECA.", 10.),
            (c".HECTO.", 100.),
            (c".NANO.", 1e-9),
        ]
        .into_iter()
        .find(|(name, _)| eq(prefix, name))
        .map_or(0., |(_, scale)| scale);
    }
    if !isa(e, c"IFCCONVERSIONBASEDUNIT") && !isa(e, c"IFCCONVERSIONBASEDUNITWITHOFFSET") {
        return 0.;
    }
    let factor = link_to(s, e, 3);
    let x = real(arg(factor, 0)) * unit_factor(s, link_to(s, factor, 1), angle, depth + 1);
    if x > 0. {
        return x;
    }
    let mut name = [0i8; 1024];
    label(arg(e, 2), &mut name);
    let name = fixed_cstr(&name).to_bytes();
    if angle {
        if contains_term(name, b"degree") || name.eq_ignore_ascii_case(b"deg") {
            return std::f64::consts::PI / 180.;
        }
        if contains_term(name, b"gradian") || name.eq_ignore_ascii_case(b"gon") {
            return std::f64::consts::PI / 200.;
        }
    } else {
        if contains_term(name, b"feet|foot") || name.eq_ignore_ascii_case(b"ft") {
            return 12. * 0.0254;
        }
        if contains_term(name, b"inch") {
            return 0.0254;
        }
    }
    0.
}

fn read_angle(cfg: &mut PlanEdit<'_>, key: &CStr, angles: Value<'_>, limit: f64) {
    if nth(angles, 2).is_null() {
        return;
    }
    let [d, m, sec, fraction] = std::array::from_fn(|i| real(nth(angles, i as i32)));
    let x = d.abs() + (m.abs() + (sec.abs() + fraction.abs() * 1e-6) / 60.) / 60.;
    if x <= limit && m.abs() < 60. && sec.abs() < 60. && fraction.abs() < 1e6 {
        let negative = [d, m, sec, fraction].into_iter().any(|x| x < 0.);
        cfg.set_number(key, if negative { -x } else { x });
    }
}

fn container_of(mut e: Entity<'_>) -> Entity<'_> {
    for _ in 0..32 {
        if e.is_null() {
            break;
        }
        let level = e.link(Relation::Level);
        if !level.is_null() {
            return level;
        }
        if isa(e, c"IFCBUILDINGSTOREY") {
            return e;
        }
        e = e.link(Relation::Parent);
    }
    Entity::default()
}

fn relationships<'file>(s: &mut Step<'file>, mut plan: PlanEdit<'_>) -> bool {
    let mut units0 = Entity::default();
    let mut context = Entity::default();
    let mut u = Entity::default();
    let mut angle = Entity::default();
    // Keep the original order of inserted plan members.
    plan.ensure_object(c"settings");
    for i in 0..item_count(s) {
        let e = item_at(s, i);
        if isa(e, c"IFCPROJECT") && s.project.is_null() {
            s.project = e;
            let mut guid = [0; 1024];
            label(arg(e, 0), &mut guid);
            expand_project(&mut plan, fixed_cstr(&guid));
            let assignment = link_to(s, e, 8);
            if !assignment.is_null() {
                units0 = assignment
            }
        } else if isa(e, c"IFCUNITASSIGNMENT") && units0.is_null() {
            units0 = e;
        } else if isa(e, c"IFCAPPLICATION") && s.application.is_null() {
            s.application = e;
        } else if isa(e, c"IFCSITE") && s.site.is_null() {
            s.site = e;
        } else if isa(e, c"IFCGEOMETRICREPRESENTATIONCONTEXT")
            && (context.is_null() || eq(arg(e, 1), c"'Model'"))
        {
            context = e;
        } else if isa(e, c"IFCRELVOIDSELEMENT") {
            let opening = link_to(s, e, 5);
            if !opening.is_null() {
                opening.connect(Relation::Wall, link_to(s, e, 4))
            }
        } else if isa(e, c"IFCRELFILLSELEMENT") {
            let opening = link_to(s, e, 4);
            let fill = link_to(s, e, 5);
            opening.connect(Relation::Fill, fill);
            fill.connect(Relation::Opening, opening);
        } else {
            let contained = isa(e, c"IFCRELCONTAINEDINSPATIALSTRUCTURE");
            let aggregate = isa(e, c"IFCRELAGGREGATES") || isa(e, c"IFCRELNESTS");
            let bytype = isa(e, c"IFCRELDEFINESBYTYPE");
            let material = isa(e, c"IFCRELASSOCIATESMATERIAL");
            let props = isa(e, c"IFCRELDEFINESBYPROPERTIES");
            if !contained && !aggregate && !bytype && !material && !props {
                continue;
            }
            let parent = link_to(s, e, if aggregate { 4 } else { 5 });
            if parent.is_null() {
                continue;
            }
            for t in arg(e, if aggregate { 5 } else { 4 }).children() {
                let obj = lookup(s, t);
                if s.budget.exhausted() {
                    return false;
                }
                if obj.is_null() || obj == parent {
                    continue;
                }
                if material {
                    obj.connect(Relation::Material, parent)
                } else if bytype {
                    obj.connect(Relation::InstanceType, parent)
                } else if props {
                    if s.links.len() >= MAX_ENTITIES as usize {
                        return false;
                    }
                    s.links.push(Association {
                        set: parent,
                        next: obj.associations(),
                    });
                    obj.set_associations(s.links.len() as i32);
                } else {
                    if aggregate || obj.link(Relation::Parent).is_null() {
                        obj.connect(Relation::Parent, parent)
                    }
                    if isa(parent, c"IFCBUILDINGSTOREY") {
                        obj.connect(Relation::Level, parent)
                    }
                    if contained {
                        obj.mark_contained()
                    }
                }
            }
        }
    }
    for i in 0..item_count(s) {
        let e = item_at(s, i);
        if !e.link(Relation::Parent).is_null() && e.link(Relation::Level).is_null() {
            e.connect(Relation::Level, container_of(e));
        }
    }
    for t in arg(units0, 0).children() {
        let entry = lookup(s, t);
        if u.is_null() && eq(arg(entry, 1), c".LENGTHUNIT.") {
            u = entry
        }
        if angle.is_null() && eq(arg(entry, 1), c".PLANEANGLEUNIT.") {
            angle = entry
        }
    }
    if u.is_null() || units0.is_null() {
        for i in 0..item_count(s) {
            let entry = item_at(s, i);
            if eq(arg(entry, 1), c".LENGTHUNIT.") && (u.is_null() || !isa(entry, c"IFCSIUNIT")) {
                u = entry
            }
            if units0.is_null()
                && eq(arg(entry, 1), c".PLANEANGLEUNIT.")
                && (angle.is_null() || !isa(entry, c"IFCSIUNIT"))
            {
                angle = entry
            }
        }
    }
    s.angle_scale = unit_factor(s, angle, true, 0);
    if (s.angle_scale > 1000.0f64
        || !(fpclassify(2, 1, -1i32, -2i32, 0, s.angle_scale as f64) <= 0))
    {
        s.angle_scale = 0.0f64;
    }
    s.assumed = u.is_null();
    let m: f64 = if !u.is_null() {
        unit_factor(s, u, false, 0)
    } else {
        1.0f64
    };
    s.scale = m / 0.0254f64;
    if s.scale <= 0.0f64 || s.scale >= 1000000.0f64 {
        return false;
    }
    s.units = [
        (1.0, "metres"),
        (0.001, "millimetres"),
        (0.01, "centimetres"),
        (0.0254, "inches"),
        (12. * 0.0254, "feet"),
    ]
    .into_iter()
    .find(|(size, _)| (m - size).abs() < 1e-9)
    .map_or("custom length units", |(_, name)| name);
    let marked = unpack(specification(s, s.project, None, c"'PlanUnits'"));
    let imperial = eq(marked, c"'imperial'")
        || (!eq(marked, c"'metric'") && matches!(s.units, "feet" | "inches"));
    plan.set_text(c"units", if imperial { c"imperial" } else { c"metric" });
    let mut cfg = plan.ensure_object(c"settings");
    let grade = specification(s, s.project, Some(c"'O3HD_Plan'"), c"'Grade'");
    let height = real(grade) * s.scale;
    if eq(grade, c"IFCLENGTHMEASURE") && height.abs() < 1e6 {
        cfg.set_number(c"grade", height);
    }
    read_angle(&mut cfg, c"latitude", arg(s.site, 9), 90.);
    read_angle(&mut cfg, c"longitude", arg(s.site, 10), 180.);
    let north = arg(link_to(s, context, 5), 0);
    let x = real(nth(north, 0));
    let y = real(nth(north, 1));
    if hypot(x, y) > 0.0001 {
        cfg.set_number(c"northAngle", atan2(x, y) * 180. / std::f64::consts::PI);
    }
    !s.budget.exhausted()
}

#[derive(Copy, Clone, Default)]
struct Frame {
    pub start: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}
const IDENTITY: Frame = Frame {
    start: V3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    },
    x: V3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    },
    y: V3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    },
    z: V3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    },
};
fn flat(q: V3) -> V {
    return v(q.x, -q.y);
}

fn vector_at(f: Frame, q: V3) -> V3 {
    return plus(plus(times(f.x, q.x), times(f.y, q.y)), times(f.z, q.z));
}

fn transform(f: Frame, q: V3) -> V3 {
    return plus(f.start, vector_at(f, q));
}

fn coords<'file>(list: Value<'file>, scale: f64) -> V3 {
    return V3 {
        x: real(nth(list, 0)) * scale,
        y: real(nth(list, 1)) * scale,
        z: real(nth(list, 2)) * scale,
    };
}

fn direction<'file>(e: Entity<'file>, fallback: V3) -> V3 {
    return if (isa(e, c"IFCDIRECTION") as i32) != 0 {
        normalized(coords(arg(e, 0), 1.0f64))
    } else {
        fallback
    };
}

fn axes<'file>(s: &Step<'file>, parent: &mut Frame, e: Entity<'file>) -> bool {
    let two: bool = isa(e, c"IFCAXIS2PLACEMENT2D");
    if !two && !isa(e, c"IFCAXIS2PLACEMENT3D") {
        return false;
    }
    let loc: Entity<'file> = link_to(s, e, 0);
    if !isa(loc, c"IFCCARTESIANPOINT") {
        return false;
    }
    let start: V3 = coords(arg(loc, 0), s.scale);
    let z: V3 = if (two as i32) != 0 {
        IDENTITY.z
    } else {
        direction(link_to(s, e, 1), IDENTITY.z)
    };
    let mut x: V3 = direction(
        link_to(s, e, if (two as i32) != 0 { 1 } else { 2 }),
        IDENTITY.x,
    );
    let y: V3 = normalized(normal3(z, x));
    if hypot(y.x, y.y) + fabs(y.z) < 0.1f64 {
        return false;
    }
    x = normal3(y, z);
    *parent = Frame {
        start: transform(*parent, start),
        x: vector_at(*parent, x),
        y: vector_at(*parent, y),
        z: vector_at(*parent, z),
    };
    return true;
}

fn placement<'file>(s: &Step<'file>, parent: &mut Frame, e: Entity<'file>, depth: i32) -> bool {
    if e.is_null() || !isa(e, c"IFCLOCALPLACEMENT") || depth > 48 {
        return false;
    }
    if !eq(arg(e, 0), c"$") && !placement(s, parent, link_to(s, e, 0), depth + 1) {
        return false;
    }
    return axes(s, parent, link_to(s, e, 1));
}

fn compose_frame(f: Frame, d: Frame) -> Frame {
    return Frame {
        start: transform(f, d.start),
        x: vector_at(f, d.x),
        y: vector_at(f, d.y),
        z: vector_at(f, d.z),
    };
}

fn mapping<'file>(s: &Step<'file>, f: &mut Frame, op: Entity<'file>) -> bool {
    let two: bool = (isa(op, c"IFCCARTESIANTRANSFORMATIONOPERATOR2D") as i32) != 0
        || (isa(op, c"IFCCARTESIANTRANSFORMATIONOPERATOR2DNONUNIFORM") as i32) != 0;
    if !two
        && !isa(op, c"IFCCARTESIANTRANSFORMATIONOPERATOR3D")
        && !isa(op, c"IFCCARTESIANTRANSFORMATIONOPERATOR3DNONUNIFORM")
    {
        return false;
    }
    let x: V3 = direction(link_to(s, op, 0), IDENTITY.x);
    let z: V3 = if (two as i32) != 0 {
        IDENTITY.z
    } else {
        direction(link_to(s, op, 4), IDENTITY.z)
    };
    let y: V3 = direction(link_to(s, op, 1), normalized(normal3(z, x)));
    let a: f64 = if (eq(arg(op, 3), c"$") as i32) != 0 {
        1.0f64
    } else {
        real(arg(op, 3))
    };
    let mut b: f64 = real(arg(op, if (two as i32) != 0 { 4 } else { 5 }));
    let mut c: f64 = if (two as i32) != 0 {
        1.0f64
    } else {
        real(arg(op, 6))
    };
    if b == 0.0 {
        b = a;
    }
    if c == 0.0 {
        c = a;
    }
    if a <= 0.0f64 || b <= 0.0f64 || c <= 0.0f64 || fmax(a, fmax(b, c)) > 1000000.0f64 {
        return false;
    }
    let origin: V3 = coords(arg(link_to(s, op, 2), 0), s.scale);
    *f = compose_frame(
        *f,
        Frame {
            start: origin,
            x: times(x, a),
            y: times(y, b),
            z: times(z, c),
        },
    );
    return true;
}

fn valid_coord(p: V3) -> bool {
    return (p.x + p.y + p.z).is_finite()
        && fabs(p.x) < 1000000000.0f64
        && fabs(p.y) < 1000000000.0f64
        && fabs(p.z) < 100000000.0f64;
}

/// The points of a path or profile. Reading stops at the first failure.
#[derive(Default)]
struct Curve {
    points: Vec<V3>,
    failed: bool,
}
impl Curve {
    /// Add a point unless it repeats the last one. Each call costs one unit of
    /// the budget.
    fn add(&mut self, budget: &VisitBudget, q: V3) {
        if self.failed {
            return;
        }
        if budget.exhausted() || !valid_coord(q) {
            self.failed = true;
            return;
        }
        budget.charge();
        if let Some(&last) = self.points.last() {
            let d: V3 = plus(q, times(last, -1.0));
            if dot3(d, d) < 1e-12f64 {
                return;
            }
        }
        if self.points.len() >= MAX_POINTS as usize {
            self.failed = true;
            return;
        }
        self.points.push(q);
    }

    /// The path on the floor plan, without points closer than `gap`.
    fn plan(&self, gap: f64) -> Vec<V> {
        let mut out: Vec<V> = Vec::with_capacity(self.points.len());
        for &p in &self.points {
            let q: V = flat(p);
            if out.last().map_or(true, |&last| dist(q, last) > gap) {
                out.push(q);
            }
        }
        out
    }
}
fn curve_point<'file>(s: &Step<'file>, out: &mut Curve, q: V3) {
    out.add(&s.budget, q);
}

/// A point number that counts from 1.
fn point_index(pos: f64, n: usize) -> Option<usize> {
    (pos >= 1.0 && pos <= n as f64 && floor(pos) == pos).then(|| pos as usize - 1)
}

/// Points along the arc through `a`, or its corners if they are in line. The
/// height changes evenly from the first point to the last.
fn arc_points(a: [V3; 3]) -> Vec<V3> {
    let Some((center, sweep)) = arc_through(flat(a[0]), flat(a[1]), flat(a[2])) else {
        return a.to_vec();
    };
    let radial: V = sub(flat(a[0]), center);
    let steps = clamp(
        ceil((fabs(sweep) * 12.0f64) / 3.141592653589793f64),
        2.0f64,
        48.0f64,
    ) as i32;
    (0..=steps)
        .map(|i| {
            let fraction: f64 = (i as f64) / (steps as f64);
            let q: V = add(center, rotate(radial, sweep * fraction));
            V3 {
                x: q.x,
                y: -q.y,
                z: a[0].z + (a[2].z - a[0].z) * fraction,
            }
        })
        .collect()
}

fn index_curve<'file>(s: &Step<'file>, e: Entity<'file>, f: Frame, out: &mut Curve) {
    let mut points: Vec<V3> = Vec::new();
    for t in child_tokens(arg(link_to(s, e, 0), 0)) {
        if s.budget.exhausted() || points.len() >= MAX_POINTS as usize || nth(t, 1).is_null() {
            out.failed = true;
            break;
        }
        s.budget.charge();
        points.push(coords(t, s.scale));
    }
    let segments: Value<'file> = arg(e, 1);
    if nth(segments, 0).is_null() {
        for &p in &points {
            curve_point(s, out, transform(f, p));
        }
        return;
    }
    for t in child_tokens(segments) {
        if s.budget.exhausted() || out.failed {
            break;
        }
        s.budget.charge();
        let arc: bool = eq(t, c"IFCARCINDEX");
        let mut a: [V3; 3] = [V3::default(); 3];
        let mut k = 0;
        for j in child_tokens(nth(t, 0)) {
            let Some(index) = point_index(real(j), points.len()) else {
                out.failed = true;
                break;
            };
            if !arc {
                curve_point(s, out, transform(f, points[index]));
            } else if k < 3 {
                a[k] = points[index];
                k += 1;
            }
            if out.failed {
                break;
            }
        }
        if arc && k == 3 {
            for p in arc_points(a) {
                curve_point(s, out, transform(f, p));
            }
        } else if arc {
            out.failed = true;
        }
    }
}

fn ellipse_points<'file>(
    s: &Step<'file>,
    out: &mut Curve,
    f: Frame,
    x: f64,
    y: f64,
    a: f64,
    sweep: f64,
) {
    if x <= 0.0f64 || y <= 0.0f64 {
        return;
    }
    let steps: i32 = clamp(
        ceil((fabs(sweep) * 12.0f64) / 3.141592653589793f64),
        2.0f64,
        96.0f64,
    ) as i32;
    {
        let mut i: i32 = 0;
        while i <= steps && !out.failed {
            {
                let angle: f64 = a + (sweep * (i as f64)) / (steps as f64);
                curve_point(
                    s,
                    out,
                    transform(
                        f,
                        V3 {
                            x: cos(angle) * x,
                            y: sin(angle) * y,
                            z: 0.0f64,
                        },
                    ),
                );
            }
            i += 1;
        }
    }
}

fn curve_items<'file>(s: &Step<'file>, e: Entity<'file>, f: Frame, out: &mut Curve, depth: i32) {
    if e.is_null() || (out.failed as i32) != 0 {
        return;
    }
    if depth > 10 || s.budget.exhausted() {
        out.failed = true;
        return;
    }
    s.budget.charge();
    if (isa(e, c"IFCPOLYLINE") as i32) != 0 || (isa(e, c"IFCPOLYLOOP") as i32) != 0 {
        let list: Value<'file> = arg(e, 0);
        'cycle1: for t in child_tokens(list) {
            if s.budget.exhausted() || (out.failed as i32) != 0 {
                break 'cycle1;
            }
            let point0: Entity<'file> = lookup(s, t);
            if !isa(point0, c"IFCCARTESIANPOINT") || nth(arg(point0, 0), 1).is_null() {
                out.failed = true;
                break 'cycle1;
            }
            curve_point(s, out, transform(f, coords(arg(point0, 0), s.scale)));
        }
    } else if isa(e, c"IFCINDEXEDPOLYCURVE") {
        index_curve(s, e, f, out);
    } else if (isa(e, c"IFCCOMPOSITECURVE") as i32) != 0
        || (isa(e, c"IFCCOMPOSITECURVEONSURFACE") as i32) != 0
    {
        let list: Value<'file> = arg(e, 0);
        'cycle2: for t in child_tokens(list) {
            if s.budget.exhausted() || (out.failed as i32) != 0 {
                break 'cycle2;
            }
            let part: Entity<'file> = lookup(s, t);
            let mut segment: Curve = Curve::default();
            curve_items(s, link_to(s, part, 2), f, &mut segment, depth + 1);
            if eq(arg(part, 1), c".F.") {
                segment.points.reverse();
            }
            if segment.failed || segment.points.len() < 2 {
                out.failed = true;
            }
            for &q in &segment.points {
                curve_point(s, out, q);
            }
        }
    } else {
        let trimmed: bool = isa(e, c"IFCTRIMMEDCURVE");
        let basis: Entity<'file> = if (trimmed as i32) != 0 {
            link_to(s, e, 0)
        } else {
            e
        };
        let mut param: [f64; 2] = [0.0f64, 2.0f64 * 3.141592653589793f64];
        let mut has: [bool; 2] = [false; 2];
        let mut numbered: [bool; 2] = [false; 2];
        let mut p: [V3; 2] = [V3::default(); 2];
        if trimmed {
            {
                let mut i: i32 = 0;
                while i < 2 {
                    {
                        let trim: Value<'file> = arg(e, 1 + i);
                        for t in child_tokens(trim) {
                            if s.budget.exhausted() {
                                return;
                            }
                            s.budget.charge();
                            let pt0: Entity<'file> = lookup(s, t);
                            if isa(pt0, c"IFCCARTESIANPOINT") {
                                p[i as usize] = coords(arg(pt0, 0), s.scale);
                                has[i as usize] = true;
                            } else if unpack(t)
                                .text()
                                .first()
                                .is_some_and(|b| b"+-0123456789.".contains(b))
                            {
                                param[i as usize] = real(t);
                                numbered[i as usize] = true;
                            }
                        }
                    }
                    i += 1;
                }
            }
        }
        if (isa(basis, c"IFCCIRCLE") as i32) != 0 || (isa(basis, c"IFCELLIPSE") as i32) != 0 {
            let mut pos: Frame = IDENTITY;
            if !axes(s, &mut pos, link_to(s, basis, 0)) {
                return;
            }
            let rx: f64 = real(arg(basis, 1)) * s.scale;
            let ry: f64 = if (isa(basis, c"IFCELLIPSE") as i32) != 0 {
                (real(arg(basis, 2)) * s.scale)
            } else {
                rx
            };
            if rx <= 0.0f64 || ry <= 0.0f64 {
                return;
            }
            let mut factor: f64 = s.angle_scale;
            if factor == 0.0 {
                factor = if fabs(param[1] - param[0]) > 2.0f64 * 3.141592653589793f64 + 1e-06f64 {
                    (3.141592653589793f64 / 180.0f64)
                } else {
                    1.0f64
                };
            }
            {
                let mut i: i32 = 0;
                while ((trimmed as i32) != 0 && i < 2) {
                    {
                        if (has[i as usize] as i32) != 0
                            && (!numbered[i as usize]
                                || (eq(arg(e, 4), c".CARTESIAN.") as i32) != 0)
                        {
                            let d: V3 = plus(p[i as usize], times(pos.start, -1i32 as f64));
                            param[i as usize] = atan2(dot3(d, pos.y) / ry, dot3(d, pos.x) / rx);
                        } else if numbered[i as usize] {
                            param[i as usize] *= factor;
                        } else {
                            out.failed = true;
                            return;
                        }
                    }
                    i += 1;
                }
            }
            let sign: f64 = (if (trimmed as i32) != 0 && (eq(arg(e, 3), c".F.") as i32) != 0 {
                (-1i32)
            } else {
                1
            }) as f64;
            let mut sweep: f64 = fmod((param[1] - param[0]) * sign, 2.0f64 * 3.141592653589793f64);
            if sweep < 1e-09f64 {
                sweep += 2.0f64 * 3.141592653589793f64;
            }
            ellipse_points(
                s,
                out,
                compose_frame(f, pos),
                rx,
                ry,
                param[0],
                sweep * sign,
            );
        } else if trimmed {
            if isa(basis, c"IFCLINE") {
                let origin: V3 = coords(arg(link_to(s, basis, 0), 0), s.scale);
                let b: Entity<'file> = link_to(s, basis, 1);
                let vector: V3 = times(
                    direction(link_to(s, b, 0), IDENTITY.x),
                    real(arg(b, 1)) * s.scale,
                );
                {
                    let mut i: i32 = 0;
                    while i < 2 {
                        {
                            if !has[i as usize] && (numbered[i as usize] as i32) != 0 {
                                p[i as usize] = plus(origin, times(vector, param[i as usize]));
                                has[i as usize] = true;
                            }
                        }
                        i += 1;
                    }
                }
            }
            if (has[0] as i32) != 0 && (has[1] as i32) != 0 {
                curve_point(s, out, transform(f, p[0]));
                curve_point(s, out, transform(f, p[1]));
            } else {
                curve_items(s, basis, f, out, depth + 1);
            }
        }
    }
}

fn curve<'file>(s: &Step<'file>, e: Entity<'file>, f: Frame) -> Vec<V> {
    let mut out: Curve = Curve::default();
    curve_items(s, e, f, &mut out, 0);
    if out.failed {
        return Vec::new();
    }
    let mut points = out.plan(1e-06f64);
    if points.len() > 2 && dist(points[0], points[points.len() - 1]) < 1e-05f64 {
        points.pop();
    }
    return points;
}

fn profile_points<'file>(
    s: &Step<'file>,
    profile: Entity<'file>,
    mut f: Frame,
    out: &mut Curve,
    depth: i32,
) {
    if profile.is_null() || depth > 8 || (out.failed as i32) != 0 || s.budget.exhausted() {
        return;
    }
    s.budget.charge();
    if (isa(profile, c"IFCDERIVEDPROFILEDEF") as i32) != 0
        || (isa(profile, c"IFCMIRROREDPROFILEDEF") as i32) != 0
    {
        if mapping(s, &mut f, link_to(s, profile, 3)) {
            profile_points(s, link_to(s, profile, 2), f, out, depth + 1);
        }
    } else if isa(profile, c"IFCCOMPOSITEPROFILEDEF") {
        let list: Value<'file> = arg(profile, 2);
        'cycle1: for t in child_tokens(list) {
            if s.budget.exhausted() || (out.failed as i32) != 0 {
                break 'cycle1;
            }
            profile_points(s, lookup(s, t), f, out, depth + 1);
        }
    } else if (isa(profile, c"IFCARBITRARYCLOSEDPROFILEDEF") as i32) != 0
        || (isa(profile, c"IFCARBITRARYPROFILEDEFWITHVOIDS") as i32) != 0
    {
        curve_items(s, link_to(s, profile, 2), f, out, 0);
    } else {
        if !eq(arg(profile, 2), c"$") && !axes(s, &mut f, link_to(s, profile, 2)) {
            return;
        }
        let mut x: f64 = real(arg(profile, 3)) * s.scale;
        let mut y: f64 = real(arg(profile, 4)) * s.scale;
        if (isa(profile, c"IFCCIRCLEPROFILEDEF") as i32) != 0
            || (isa(profile, c"IFCCIRCLEHOLLOWPROFILEDEF") as i32) != 0
            || (isa(profile, c"IFCELLIPSEPROFILEDEF") as i32) != 0
        {
            ellipse_points(
                s,
                out,
                f,
                x,
                if (isa(profile, c"IFCELLIPSEPROFILEDEF") as i32) != 0 {
                    y
                } else {
                    x
                },
                0.0f64,
                2.0f64 * 3.141592653589793f64,
            );
            return;
        }
        if (isa(profile, c"IFCLSHAPEPROFILEDEF") as i32) != 0
            || (isa(profile, c"IFCUSHAPEPROFILEDEF") as i32) != 0
            || (isa(profile, c"IFCCSHAPEPROFILEDEF") as i32) != 0
            || (isa(profile, c"IFCZSHAPEPROFILEDEF") as i32) != 0
            || (isa(profile, c"IFCTSHAPEPROFILEDEF") as i32) != 0
        {
            let w: f64 = y;
            y = x;
            if w > 0.0f64 {
                x = w;
            }
        } else if !isa(profile, c"IFCRECTANGLEPROFILEDEF")
            && !isa(profile, c"IFCROUNDEDRECTANGLEPROFILEDEF")
            && !isa(profile, c"IFCRECTANGLEHOLLOWPROFILEDEF")
            && !isa(profile, c"IFCISHAPEPROFILEDEF")
            && !isa(profile, c"IFCASYMMETRICISHAPEPROFILEDEF")
        {
            return;
        }
        if x <= 0.0f64 || y <= 0.0f64 || x > 10000000.0f64 || y > 10000000.0f64 {
            return;
        }
        {
            let mut i: i32 = 0;
            while i < 4 {
                curve_point(
                    s,
                    out,
                    transform(
                        f,
                        V3 {
                            x: (if i == 1 || i == 2 { 0.5f64 } else { (-0.5f64) }) * x,
                            y: (if i >= 2 { 0.5f64 } else { (-0.5f64) }) * y,
                            z: 0.0f64,
                        },
                    ),
                );
                i += 1;
            }
        }
    }
}

/// Replace points with their convex outline. Duplicate points and points along
/// an edge are dropped.
fn convex_outline(points: &mut Vec<V>) {
    if points.len() < 3 {
        return;
    }
    // Adding zero makes both zeros compare equal.
    points.sort_by(|a, b| {
        let x = (a.x + 0.0).total_cmp(&(b.x + 0.0));
        x.then_with(|| (a.y + 0.0).total_cmp(&(b.y + 0.0)))
    });
    let n = points.len();
    let mut h: Vec<V> = Vec::with_capacity(n + 2);
    for side in 0..2 {
        let start = h.len();
        for i in 0..n {
            let p: V = points[if side != 0 { n - 1 - i } else { i }];
            if h.len() > start && dist(h[h.len() - 1], p) < 1e-06f64 {
                continue;
            }
            while h.len() >= start + 2 {
                let last: V = h[h.len() - 1];
                if cross(sub(last, h[h.len() - 2]), sub(p, last)) > 1e-09f64 {
                    break;
                }
                h.pop();
            }
            h.push(p);
        }
        if h.len() > start {
            h.pop();
        }
    }
    if h.is_empty() {
        h.push(points[n - 1]);
    }
    h.truncate(n);
    *points = h;
}

fn shape_reps<'file>(s: &Step<'file>, e: Entity<'file>) -> Value<'file> {
    let q: Entity<'file> = link_to(s, e, 6);
    return arg(q, 2);
}

fn geometry<'file>(s: &Step<'file>, e: Entity<'file>, name: &CStr) -> Entity<'file> {
    let list: Value<'file> = shape_reps(s, e);
    'cycle1: for t in child_tokens(list) {
        if s.budget.exhausted() {
            break 'cycle1;
        }
        let rep: Entity<'file> = lookup(s, t);
        if eq(arg(rep, 1), name) {
            return lookup(s, nth(arg(rep, 3), 0));
        }
    }
    return Entity::default();
}

#[derive(Clone, Default)]
struct Geometry<'file> {
    pub f: Frame,
    pub body: Frame,
    pub points: Vec<V>,
    pub height: f64,
    pub holes: Value<'file>,
    pub profile: bool,
    pub curved: bool,
}
impl Geometry<'_> {
    fn n(&self) -> i32 {
        self.points.len() as i32
    }
}
/// Compare the two flat faces of a slab. Returns the matching start in `b` and
/// the height of `a` above it if both have the same outline on the plan.
fn match_rings(a: &[V3], b: &[V3]) -> Option<(usize, f64)> {
    let n = a.len();
    if n < 3 || b.len() != n {
        return None;
    }
    let near = |p: V3, q: V3| dist(flat(p), flat(q)) < 0.001f64;
    let start = b.iter().position(|&p| near(a[0], p))?;
    let forward = near(a[1], b[(start + 1) % n]);
    let height: f64 = a[0].z - b[start].z;
    if fabs(height) < 0.01f64 || fabs(height) > 100000.0f64 {
        return None;
    }
    for (k, &p) in a.iter().enumerate() {
        let other = b[(start + if forward { k } else { n - k }) % n];
        if dist(flat(p), flat(other)) > 0.001f64 || fabs(p.z - other.z - height) > 0.001f64 {
            return None;
        }
    }
    Some((start, height))
}

/// The direction a face points in, following its corners.
fn ring_normal(ring: &[V3]) -> V3 {
    let next = ring.iter().cycle().skip(1);
    normalized(
        ring.iter()
            .zip(next)
            .fold(V3::default(), |sum, (&a, &b)| plus(sum, normal3(a, b))),
    )
}

/// The outer boundary of a face, or its first one.
fn face_border<'file>(s: &Step<'file>, bounds: Value<'file>) -> Option<Entity<'file>> {
    let mut border: Entity<'file> = Entity::default();
    for bound in child_tokens(bounds) {
        let item: Entity<'file> = lookup(s, bound);
        if s.budget.exhausted() {
            return None;
        }
        if isa(item, c"IFCFACEOUTERBOUND") {
            return Some(item);
        }
        if border.is_null() {
            border = item;
        }
    }
    Some(border)
}

fn loop_points<'file>(s: &Step<'file>, border: Entity<'file>, f: Frame) -> Option<Vec<V3>> {
    let loop_: Entity<'file> = link_to(s, border, 0);
    if !isa(loop_, c"IFCPOLYLOOP") {
        return None;
    }
    let mut ring: Vec<V3> = Vec::new();
    for p in child_tokens(arg(loop_, 0)) {
        let spot: Entity<'file> = lookup(s, p);
        if ring.len() >= MAX_POINTS as usize || !isa(spot, c"IFCCARTESIANPOINT") {
            return None;
        }
        let a: V3 = transform(f, coords(arg(spot, 0), s.scale));
        if [a.x, a.y, a.z].iter().any(|&x| fabs(x) > 10000000.0f64) {
            return None;
        }
        ring.push(a);
    }
    (ring.len() >= 3).then_some(ring)
}

/// One of the two flat faces of a slab.
struct SlabFace<'file> {
    ring: Vec<V3>,
    normal: V3,
    bounds: Value<'file>,
}

/// The original exporter also writes sloped slabs as a faceted solid with
/// vertical edges. Only accept a pair of parallel, matching plan outlines.
fn faceted_slab<'file>(
    s: &Step<'file>,
    solid0: Entity<'file>,
    g: &mut Geometry<'file>,
) -> Option<()> {
    let mut found: Vec<SlabFace<'file>> = Vec::with_capacity(2);
    for t in child_tokens(arg(link_to(s, solid0, 0), 0)) {
        if s.budget.exhausted() {
            return None;
        }
        let bounds: Value<'file> = arg(lookup(s, t), 0);
        let border: Entity<'file> = face_border(s, bounds)?;
        let ring = loop_points(s, border, g.f)?;
        let normal: V3 = ring_normal(&ring);
        if fabs(normal.z) < 1e-06f64 {
            continue;
        }
        let normal = if normal.z > 0.0f64 {
            normal
        } else {
            times(normal, -1.0f64)
        };
        found.push(SlabFace {
            ring,
            normal,
            bounds,
        });
        if found.len() == 2 {
            break;
        }
    }
    let [a, b] = found.as_slice() else {
        return None;
    };
    if dot3(a.normal, b.normal) < 0.99999f64 {
        return None;
    }
    let (start, height) = match_rings(&a.ring, &b.ring)?;
    let mut points: Vec<V> = a.ring.iter().map(|&p| flat(p)).collect();
    if outline_area(&points) < 0.0f64 {
        reverse_ring(&mut points);
    }
    let above = height > 0.0f64;
    g.body.start = if above { b.ring[start] } else { a.ring[0] };
    g.body.z = a.normal;
    g.holes = if above { a.bounds } else { b.bounds };
    g.profile = true;
    g.points = points;
    g.height = fabs(height);
    Some(())
}

/// What a solid covers while it is read. Points beyond the limit only count
/// towards `total` and the box.
struct Body<'a, 'file> {
    pub g: &'a mut Geometry<'file>,
    /// The size of a plain extruded profile, which may describe the solid.
    pub flat: usize,
    pub u: V,
    pub box_: Bounds,
    pub bottom: f64,
    pub top: f64,
    pub total: i32,
    pub failed: bool,
}
fn body_point<'file>(s: &Step<'file>, b: &mut Body<'_, 'file>, a: V3) {
    b.add(&s.budget, a);
}

impl Body<'_, '_> {
    fn add(&mut self, budget: &VisitBudget, a: V3) {
        if self.failed {
            return;
        }
        if budget.exhausted() || !valid_coord(a) {
            self.failed = true;
            return;
        }
        budget.charge();
        if self.total == 0 {
            self.bottom = a.z;
            self.top = a.z;
        } else {
            self.bottom = fmin(a.z, self.bottom);
            self.top = fmax(a.z, self.top);
        }
        let q: V = flat(a);
        grow(&mut self.box_, v(dot(q, self.u), cross(self.u, q)));
        if self.total < MAX_POINTS {
            self.g.points.push(q);
        }
        self.total += 1;
    }
}

fn sweep_shape<'file>(s: &Step<'file>, e: Entity<'file>, mut f: Frame, b: &mut Body<'_, 'file>) {
    if !eq(arg(e, 1), c"$") && !axes(s, &mut f, link_to(s, e, 1)) {
        return;
    }
    let profile: Entity<'file> = link_to(s, e, 0);
    let mut outline: Curve = Curve::default();
    profile_points(s, profile, IDENTITY, &mut outline, 0);
    let mut ring: Vec<V3> = outline.points;
    if outline.failed || ring.len() < 3 {
        return;
    }
    if ring.len() > 3 && dist(flat(ring[0]), flat(ring[ring.len() - 1])) < 1e-06f64 {
        ring.pop();
    }
    if isa(e, c"IFCREVOLVEDAREASOLID") {
        let op: Entity<'file> = link_to(s, e, 2);
        let pivot: V3 = coords(arg(link_to(s, op, 0), 0), s.scale);
        let axis: V3 = direction(link_to(s, op, 1), IDENTITY.z);
        let mut angle: f64 = real(arg(e, 3));
        if s.angle_scale != 0.0 {
            angle *= s.angle_scale;
        } else if fabs(angle) > 2.0f64 * 3.141592653589793f64 + 1e-06f64 {
            angle *= 3.141592653589793f64 / 180.0f64;
        }
        for &corner in &ring {
            for p in revolve(corner, pivot, axis, angle) {
                body_point(s, b, transform(f, p));
            }
        }
        return;
    }
    let len: f64 = real(arg(e, 3)) * s.scale;
    if len <= 0.0f64 || len > 10000000.0f64 {
        return;
    }
    let dir: V3 = times(vector_at(f, direction(link_to(s, e, 2), IDENTITY.z)), len);
    let tapered: bool = isa(e, c"IFCEXTRUDEDAREASOLIDTAPERED");
    let flatbase: bool = b.total == 0
        && !tapered
        && fabs(f.x.z) < 1e-07f64
        && fabs(f.y.z) < 1e-07f64
        && hypot(dir.x, dir.y) < 1e-06f64
        && fabs(dir.z) > 0.001f64
        && !isa(profile, c"IFCCOMPOSITEPROFILEDEF");
    for &p in &ring {
        body_point(s, b, transform(f, p));
    }
    if flatbase {
        b.g.profile = true;
        b.g.body = f;
        if isa(profile, c"IFCARBITRARYPROFILEDEFWITHVOIDS") {
            b.g.holes = arg(profile, 3);
        }
        b.flat = ring.len();
        b.top = fmax(b.top, b.top + dir.z);
        b.bottom = fmin(b.bottom, b.bottom + dir.z);
        return;
    }
    if tapered {
        let mut outline: Curve = Curve::default();
        profile_points(s, link_to(s, e, 4), IDENTITY, &mut outline, 0);
        ring = outline.points;
    }
    for &p in &ring {
        body_point(s, b, plus(transform(f, p), dir));
    }
}

/// Points along the path of `corner` as it turns around an axis.
fn revolve(corner: V3, pivot: V3, axis: V3, angle: f64) -> [V3; 25] {
    let p: V3 = plus(corner, times(pivot, -1.0f64));
    let h: V3 = times(axis, dot3(p, axis));
    let d: V3 = plus(p, times(h, -1.0f64));
    let y: V3 = normal3(axis, d);
    std::array::from_fn(|j| {
        let a: f64 = (angle * (j as f64)) / 24.0f64;
        plus(plus(pivot, h), plus(times(d, cos(a)), times(y, sin(a))))
    })
}

fn body_item<'file>(
    s: &Step<'file>,
    e: Entity<'file>,
    mut f: Frame,
    b: &mut Body<'_, 'file>,
    depth: i32,
) {
    if e.is_null() || (b.failed as i32) != 0 || s.budget.exhausted() || depth > 14 {
        return;
    }
    s.budget.charge();
    let mut parts: Value<'file> = Value::default();
    if (isa(e, c"IFCEXTRUDEDAREASOLID") as i32) != 0
        || (isa(e, c"IFCEXTRUDEDAREASOLIDTAPERED") as i32) != 0
        || (isa(e, c"IFCREVOLVEDAREASOLID") as i32) != 0
    {
        sweep_shape(s, e, f, b);
    } else if (isa(e, c"IFCBOOLEANCLIPPINGRESULT") as i32) != 0
        || (isa(e, c"IFCBOOLEANRESULT") as i32) != 0
    {
        body_item(s, link_to(s, e, 1), f, b, depth + 1);
        if eq(arg(e, 0), c".UNION.") {
            body_item(s, link_to(s, e, 2), f, b, depth + 1);
        }
    } else if isa(e, c"IFCMAPPEDITEM") {
        let src: Entity<'file> = link_to(s, e, 0);
        if !isa(src, c"IFCREPRESENTATIONMAP") || !mapping(s, &mut f, link_to(s, e, 1)) {
            return;
        }
        if !eq(arg(src, 0), c"$") && !axes(s, &mut f, link_to(s, src, 0)) {
            return;
        }
        parts = arg(link_to(s, src, 1), 3);
    } else if (isa(e, c"IFCFACETEDBREP") as i32) != 0
        || (isa(e, c"IFCFACETEDBREPWITHVOIDS") as i32) != 0
        || (isa(e, c"IFCADVANCEDBREP") as i32) != 0
        || (isa(e, c"IFCADVANCEDBREPWITHVOIDS") as i32) != 0
        || (isa(e, c"IFCCSGSOLID") as i32) != 0
        || (isa(e, c"IFCFACEOUTERBOUND") as i32) != 0
        || (isa(e, c"IFCFACEBOUND") as i32) != 0
        || (isa(e, c"IFCVERTEXPOINT") as i32) != 0
    {
        body_item(s, link_to(s, e, 0), f, b, depth + 1);
    } else if (isa(e, c"IFCCLOSEDSHELL") as i32) != 0
        || (isa(e, c"IFCOPENSHELL") as i32) != 0
        || (isa(e, c"IFCCONNECTEDFACESET") as i32) != 0
        || (isa(e, c"IFCFACE") as i32) != 0
        || (isa(e, c"IFCFACESURFACE") as i32) != 0
        || (isa(e, c"IFCADVANCEDFACE") as i32) != 0
        || (isa(e, c"IFCEDGELOOP") as i32) != 0
        || (isa(e, c"IFCPOLYLOOP") as i32) != 0
        || (isa(e, c"IFCSHELLBASEDSURFACEMODEL") as i32) != 0
        || (isa(e, c"IFCFACEBASEDSURFACEMODEL") as i32) != 0
        || (isa(e, c"IFCGEOMETRICSET") as i32) != 0
        || (isa(e, c"IFCGEOMETRICCURVESET") as i32) != 0
        || (isa(e, c"IFCPOLYLINE") as i32) != 0
    {
        parts = arg(e, 0);
    } else if isa(e, c"IFCORIENTEDEDGE") {
        body_item(s, link_to(s, e, 2), f, b, depth + 1);
    } else if (isa(e, c"IFCEDGE") as i32) != 0 || (isa(e, c"IFCEDGECURVE") as i32) != 0 {
        body_item(s, link_to(s, e, 0), f, b, depth + 1);
        body_item(s, link_to(s, e, 1), f, b, depth + 1);
    } else if isa(e, c"IFCCARTESIANPOINT") {
        body_point(s, b, transform(f, coords(arg(e, 0), s.scale)));
    } else if (isa(e, c"IFCTRIANGULATEDFACESET") as i32) != 0
        || (isa(e, c"IFCPOLYGONALFACESET") as i32) != 0
    {
        let list: Value<'file> = arg(link_to(s, e, 0), 0);
        'cycle1: for t in child_tokens(list) {
            if (b.failed as i32) != 0 || s.budget.exhausted() {
                break 'cycle1;
            }
            body_point(s, b, transform(f, coords(t, s.scale)));
        }
    } else if (isa(e, c"IFCBOUNDINGBOX") as i32) != 0 || (isa(e, c"IFCBLOCK") as i32) != 0 {
        if isa(e, c"IFCBLOCK") {
            if !axes(s, &mut f, link_to(s, e, 0)) {
                return;
            }
        } else {
            f.start = transform(f, coords(arg(link_to(s, e, 0), 0), s.scale));
        }
        let x: f64 = real(arg(e, 1)) * s.scale;
        let y: f64 = real(arg(e, 2)) * s.scale;
        let z: f64 = real(arg(e, 3)) * s.scale;
        {
            let mut i: i32 = 0;
            while i < 8 {
                body_point(
                    s,
                    b,
                    transform(
                        f,
                        V3 {
                            x: if (i & 1) != 0 { x } else { 0.0f64 },
                            y: if (i & 2) != 0 { y } else { 0.0f64 },
                            z: if (i & 4) != 0 { z } else { 0.0f64 },
                        },
                    ),
                );
                i += 1;
            }
        }
    }
    'cycle3: for t in child_tokens(parts) {
        if s.budget.exhausted() || (b.failed as i32) != 0 {
            break 'cycle3;
        }
        body_item(s, lookup(s, t), f, b, depth + 1);
    }
}

fn rep_priority<'file>(rep: Entity<'file>) -> i32 {
    let name: Value<'file> = arg(rep, 1);
    if (eq(name, c"'Body'") as i32) != 0
        || (eq(name, c"'Facetation'") as i32) != 0
        || (eq(name, c"'Brep'") as i32) != 0
        || (eq(name, c"'Mesh'") as i32) != 0
        || (eq(name, c"'Surface'") as i32) != 0
    {
        return 0;
    }
    if eq(name, c"'Box'") {
        return 1;
    }
    if (eq(name, c"'Axis'") as i32) != 0
        || (eq(name, c"'FootPrint'") as i32) != 0
        || (eq(name, c"'Plan'") as i32) != 0
        || (eq(name, c"'Annotation'") as i32) != 0
        || (eq(name, c"'Profile'") as i32) != 0
    {
        return -1i32;
    }
    return 2;
}

fn slab_type<'file>(e: Entity<'file>) -> bool {
    return (isa(e, c"IFCSLAB") as i32) != 0
        || (isa(e, c"IFCSLABSTANDARDCASE") as i32) != 0
        || (isa(e, c"IFCSLABELEMENTEDCASE") as i32) != 0;
}

fn pad_type<'file>(e: Entity<'file>) -> bool {
    return ((isa(e, c"IFCFOOTING") as i32) != 0 && (eq(arg(e, 8), c".PAD_FOOTING.") as i32) != 0)
        || (isa(e, c"IFCPILE") as i32) != 0;
}

fn read_geometry<'file>(s: &Step<'file>, e: Entity<'file>, g: &mut Geometry<'file>) -> bool {
    *g = Geometry {
        f: IDENTITY,
        ..Default::default()
    };
    if !eq(arg(e, 5), c"$") && !placement(s, &mut g.f, link_to(s, e, 5), 0) {
        return false;
    }
    if !valid_coord(g.f.start) {
        return false;
    }
    g.f.start.x -= s.shift.x;
    g.f.start.y += s.shift.y;
    g.body = g.f;
    if slab_type(e) {
        let solid0: Entity<'file> = geometry(s, e, c"'Body'");
        if isa(solid0, c"IFCFACETEDBREP") && faceted_slab(s, solid0, g).is_some() {
            return true;
        }
    }
    let frame: Frame = g.f;
    let mut b: Body = Body {
        u: unit(flat(frame.x)),
        g,
        flat: 0,
        box_: Bounds::default(),
        bottom: 0.0f64,
        top: 0.0f64,
        total: 0,
        failed: false,
    };
    if length(b.u) < 0.5f64 {
        b.u = v(1.0f64, 0.0f64);
    }
    let reps: Value<'file> = shape_reps(s, e);
    let mut pass: i32 = 0;
    'read: while pass < 3 && b.total == 0 {
        for t in child_tokens(reps) {
            if s.budget.exhausted() || b.failed {
                break 'read;
            }
            let rep: Entity<'file> = lookup(s, t);
            if rep_priority(rep) != pass {
                continue;
            }
            for item in child_tokens(arg(rep, 3)) {
                if s.budget.exhausted() || b.failed {
                    break 'read;
                }
                body_item(s, lookup(s, item), frame, &mut b, 0);
            }
        }
        pass += 1;
    }
    let valid = !b.failed && !s.budget.exhausted();
    b.finish(valid)
}

impl Body<'_, '_> {
    /// Settle the outline. Anything but one plain profile becomes the convex
    /// outline of its points, or their box if there are too many.
    fn finish(self, valid: bool) -> bool {
        let g = self.g;
        if !valid {
            g.points.resize(self.flat, V::default());
            return false;
        }
        if self.total == 0 {
            return true;
        }
        if !g.profile || self.flat != self.total as usize {
            g.profile = false;
            g.holes = Value::default();
            g.body = g.f;
            if self.total > MAX_POINTS {
                let Bounds { lo, hi, .. } = self.box_;
                let corners = [lo, v(hi.x, lo.y), hi, v(lo.x, hi.y)];
                let side: V = perp(self.u);
                g.points = corners
                    .map(|c| add(mul(self.u, c.x), mul(side, c.y)))
                    .to_vec();
            } else {
                convex_outline(&mut g.points);
            }
        }
        g.height = self.top - self.bottom;
        g.body.start.z = self.bottom;
        return g.height <= 100000.0f64;
    }
}

#[derive(Default)]
struct Floor<'file> {
    source: Entity<'file>,
    id: std::ffi::CString,
    elevation: f64,
    relative: f64,
    attribute: f64,
    height: f64,
    slab: f64,
    has_placement: bool,
}

/// Storeys are sorted and merged before product import. The first one
/// provides the same fallback when no storey is at or below a product.
struct Storeys<'file>(Vec<Floor<'file>>);
impl<'file> Storeys<'file> {
    fn locate(&self, e: Entity<'file>, z: f64) -> usize {
        if let ImportTarget::Level(i) = e.link(Relation::Level).target() {
            if i < self.0.len() {
                return i;
            }
        }
        self.0
            .iter()
            .rposition(|l| l.elevation <= z + 6.)
            .unwrap_or(0)
    }
    fn floor(&self, e: Entity<'file>, z: f64) -> &Floor<'file> {
        &self.0[self.locate(e, z)]
    }
    fn floor_mut(&mut self, e: Entity<'file>, z: f64) -> &mut Floor<'file> {
        let i = self.locate(e, z);
        &mut self.0[i]
    }
}

fn door_item<'file>(e: Entity<'file>) -> bool {
    return (isa(e, c"IFCDOOR") as i32) != 0 || (isa(e, c"IFCDOORSTANDARDCASE") as i32) != 0;
}

fn window_item<'file>(e: Entity<'file>) -> bool {
    return (isa(e, c"IFCWINDOW") as i32) != 0 || (isa(e, c"IFCWINDOWSTANDARDCASE") as i32) != 0;
}

fn uses_storey(e: Entity<'_>) -> bool {
    wall_entity(e)
        || isa(e, c"IFCSPACE")
        || door_item(e)
        || window_item(e)
        || (furnishing(e) && !eq(arg(e, 6), c"$"))
        || isa(e, c"IFCSTAIR")
        || isa(e, c"IFCRAMP")
        || isa(e, c"IFCROOF")
        || pad_type(e)
        || (slab_type(e) && (!eq(arg(e, 4), c"$") || eq(arg(e, 8), c".BASESLAB.")))
}

fn storeys<'file>(s: &Step<'file>, mut plan: PlanEdit<'_>) -> Option<Storeys<'file>> {
    let mut floors = Vec::<Floor>::new();
    let mut used = false;
    let mut distinct = false;
    for i in 0..item_count(s) {
        let e = item_at(s, i);
        let level = e.link(Relation::Level);
        if !level.is_null() && !level.consumed() && uses_storey(e) {
            level.set_consumed(true);
            used = true;
        }
        if !isa(e, c"IFCBUILDINGSTOREY") {
            continue;
        }
        if floors.len() >= 256 {
            return None;
        }
        let z = real(arg(e, 9)) * s.scale;
        let mut f = IDENTITY;
        let placed = placement(s, &mut f, link_to(s, e, 5), 0);
        if !valid_coord(f.start) || z.abs() > 1e8 {
            return None;
        }
        if floors
            .first()
            .is_some_and(|first| (f.start.z - first.elevation).abs() > 0.5)
        {
            distinct = true
        }
        let h = real(specification(s, e, None, c"'NetHeight'")) * s.scale;
        floors.push(Floor {
            source: e,
            elevation: f.start.z,
            attribute: z,
            height: if h > 0. && h <= 1e5 { h } else { 0. },
            has_placement: placed,
            ..Default::default()
        });
    }
    if floors.is_empty() {
        floors.push(Floor::default())
    }
    for floor in &mut floors {
        if !floor.has_placement || (!distinct && !eq(arg(floor.source, 9), c"$")) {
            floor.elevation = floor.attribute;
        }
    }
    crt_sort(&mut floors, |a, b| {
        compare_measure(a.elevation, b.elevation)
    });
    let own = s.is_native_export()
        || !specification(s, s.project, Some(c"'O3HD_Plan'"), c"'PlanUnits'").is_null();
    let mut kept = Vec::<Floor>::with_capacity(floors.len());
    let mut base = 0;
    for mut floor in floors {
        if !own && used && !floor.source.is_null() && !floor.source.consumed() {
            continue;
        }
        if kept
            .last()
            .is_some_and(|prev| floor.elevation - prev.elevation < if own { 0.01 } else { 12. })
        {
            floor.source.bind(ImportTarget::Level(kept.len() - 1));
            continue;
        }
        let mut row = plan.append_entity(c"levels", None);
        if row.view().is_null() {
            return None;
        }
        floor.id = row.view().id().to_owned();
        let mut name = [0; 1024];
        label(arg(floor.source, 2), &mut name);
        if name[0] == 0 {
            label(arg(floor.source, 7), &mut name)
        }
        if name[0] == 0 {
            let title = std::ffi::CString::new(format!("Floor {}", kept.len() + 1)).ok()?;
            row.set_text(c"name", &title);
        } else {
            row.set_text(c"name", fixed_cstr(&name));
        }
        read_entity_id(&mut row, floor.source, c"ifcGuid");
        floor.source.bind(ImportTarget::Level(kept.len()));
        if !kept.is_empty() && floor.elevation.abs() < kept[base].elevation.abs() - 1e-6 {
            base = kept.len()
        }
        kept.push(floor);
    }
    let origin = kept.get(base)?.elevation;
    let mut levels = plan.field(c"levels");
    for (i, floor) in kept.iter_mut().enumerate() {
        let mut row = levels.at(i as i32);
        floor.relative = floor.elevation - origin;
        row.set_text(c"kind", if i < base { c"basement" } else { c"floor" });
        row.set_number(c"elevation", floor.relative);
    }
    Some(Storeys(kept))
}

/// The most common value, taking the lowest one on a tie. Sorts the values.
fn common_measure(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let mut value: f64 = 0.0f64;
    let mut best = 0;
    let mut rest: &[f64] = values;
    while let Some(&first) = rest.first() {
        let same = rest
            .iter()
            .position(|&x| !(fabs(x - first) < 0.001f64))
            .unwrap_or(rest.len())
            .max(1);
        if same > best {
            best = same;
            value = first;
        }
        rest = &rest[same..];
    }
    return value;
}

fn heights(mut plan: PlanEdit<'_>, floors: &mut [Floor<'_>]) {
    let mut values = Vec::with_capacity(plan.view().field(c"walls").count() as usize);
    for i in 0..floors.len() {
        let floor = &floors[i];
        values.clear();
        for wall in plan.view().field(c"walls").children() {
            if wall.is(c"levelId", &floor.id)
                && !wall.is(c"kind", c"railing")
                && wall.num(c"height") > 6.
            {
                values.push(wall.num(c"height"));
            }
        }
        let specified = floor.height > 0.;
        let mut h = if specified {
            floor.height
        } else {
            common_measure(&mut values)
        };
        if h < 1. {
            h = 96.
        }
        let elevation = floor.elevation;
        let slab = if floor.slab > 0. || i != 0 {
            floor.slab
        } else {
            12.
        };
        if let Some(above) = floors.get_mut(i + 1) {
            let delta = above.elevation - elevation;
            if delta > 1. && delta <= 1e5 {
                if specified && h <= delta {
                    above.slab = delta - h
                } else if above.slab <= 0. || above.slab >= delta {
                    above.slab = if h <= delta && delta - h <= 36. {
                        delta - h
                    } else {
                        12f64.min(delta * 0.12)
                    }
                }
                h = delta - above.slab;
            }
        }
        let mut row = plan.field(c"levels").into_at(i as i32);
        row.set_number(c"height", h);
        row.set_number(c"floorThickness", slab);
        if row.view().is(c"kind", c"floor") && !plan.view().settings().has(c"ceilingHeight") {
            plan.field(c"settings").set_number(c"ceilingHeight", h);
        }
    }
    stack_levels(&mut plan.field(c"levels"));
    for (ext, thickness, kind) in [
        (false, c"interiorWallThickness", c"interiorWallType"),
        (true, c"exteriorWallThickness", c"exteriorWallType"),
    ] {
        values.clear();
        let mut walls = plan.field(c"walls");
        for wall in walls
            .view()
            .children()
            .filter(|w| w.has(c"_external") && w.flag(c"_external") == ext)
        {
            values.push(wall.num(c"thickness"));
        }
        let width = common_measure(&mut values);
        let mut selected = None;
        for i in 0..walls.view().count() {
            let mut wall = walls.at(i);
            let w = wall.view();
            if !w.has(c"_external") || w.flag(c"_external") != ext {
                continue;
            }
            if !w.text(c"typeId").is_empty() && (width - w.num(c"thickness")).abs() < 0.001 {
                selected = Some(w.text(c"typeId").to_owned());
            }
            wall.unset(c"_external");
        }
        let mut cfg = plan.field(c"settings");
        if width > 0. {
            cfg.set_number(thickness, width)
        }
        if let Some(id) = selected {
            cfg.set_text(kind, &id)
        }
    }
}

#[derive(Copy, Clone)]
struct Extents {
    pub center: V,
    pub u: V,
    pub width: f64,
    pub depth: f64,
}
/// A good place for a label inside an outline.
fn outline_label(points: &[V]) -> V {
    label_point(points, outline_area(points))
}

fn extents(points: &[V], u: V) -> Extents {
    let side: V = perp(u);
    let mut b: Bounds = Bounds::default();
    for &p in points {
        grow(&mut b, v(dot(p, u), dot(p, side)));
    }
    let c: V = mul(add(b.lo, b.hi), 0.5f64);
    return Extents {
        center: add(mul(u, c.x), mul(side, c.y)),
        u: u,
        width: b.hi.x - b.lo.x,
        depth: b.hi.y - b.lo.y,
    };
}

fn wall_entity<'file>(e: Entity<'file>) -> bool {
    return (isa(e, c"IFCWALL") as i32) != 0
        || (isa(e, c"IFCWALLSTANDARDCASE") as i32) != 0
        || (isa(e, c"IFCWALLELEMENTEDCASE") as i32) != 0
        || ((isa(e, c"IFCRAILING") as i32) != 0
            && !eq(arg(e, 8), c".HANDRAIL.")
            && !eq(arg(e, 4), c"'Deck Rail'")
            && !eq(arg(e, 4), c"'FENCE'"));
}

fn read_control_points(s: &mut Step<'_>, list: Value<'_>, survey: bool) -> Option<json::Owned> {
    let size = if survey { 3 } else { 2 };
    let mut points = json::Owned::empty_array();
    let mut sample = [0.; 3];
    let mut k = 0;
    for value in list.children() {
        if s.budget.exhausted() || s.vertices > 100_000 || !eq(value, c"IFCLENGTHMEASURE") {
            return None;
        }
        s.budget.charge();
        sample[k] = real(value) * s.scale;
        k += 1;
        if k < size {
            continue;
        }
        if points.view().count() >= MAX_POINTS {
            return None;
        }
        let q = sub(v(sample[0], sample[1]), s.shift);
        if q.x.abs() > 1e7 || q.y.abs() > 1e7 || sample[2].abs() > 1e7 {
            return None;
        }
        if survey {
            let mut sample_row = json::Owned::empty_object();
            let mut row = sample_row.edit();
            row.set_text(c"id", &entity_name(b'p'));
            row.set_point(c"p", q);
            row.set_number(c"z", sample[2]);
            points.edit().append_owned(sample_row);
        } else {
            points.edit().append_owned(owned_point(q));
        }
        k = 0;
        s.vertices += 1;
    }
    (k == 0 && points.view().count() > 0).then_some(points)
}

fn read_design_value(
    s: &Step<'_>,
    key: &CStr,
    kind: DesignKind,
    data: Value<'_>,
) -> Option<json::Owned> {
    match kind {
        DesignKind::Length | DesignKind::Real => {
            let mut x = match kind {
                DesignKind::Length if eq(data, c"IFCLENGTHMEASURE") => real(data) * s.scale,
                DesignKind::Real if eq(data, c"IFCREAL") => real(data),
                _ => return None,
            };
            match key.to_bytes() {
                b"x" | b"baseA.x" | b"baseB.x" => x -= s.shift.x,
                b"y" | b"baseA.y" | b"baseB.y" => x -= s.shift.y,
                _ => {}
            }
            (x.abs() <= 1e7).then(|| json::Owned::number(x))
        }
        DesignKind::Flag if eq(data, c"IFCBOOLEAN") => {
            Some(json::Owned::boolean(eq(unpack(data), c".T.")))
        }
        DesignKind::Label if eq(data, c"IFCLABEL") => {
            let mut caption = [0; 1024];
            label(unpack(data), &mut caption);
            Some(json::Owned::text(fixed_cstr(&caption)))
        }
        _ => None,
    }
}

fn read_design<'file>(
    s: &mut Step<'file>,
    e: Entity<'file>,
    mut row: PlanEdit<'_>,
    spec: Design,
) -> bool {
    let mut name = [0; 1024];
    let mut index = e.associations();
    while index != 0 && !s.budget.exhausted() {
        s.budget.charge();
        let Association { set, next } = association(s, index);
        index = next;
        if !isa(set, c"IFCPROPERTYSET") {
            continue;
        }
        label(arg(set, 2), &mut name);
        if fixed_cstr(&name) != spec.name {
            continue;
        }
        for value in arg(set, 4).children().take(64) {
            if s.budget.exhausted() {
                break;
            }
            let prop = lookup(s, value);
            label(arg(prop, 0), &mut name);
            let title = fixed_cstr(&name);
            let data = arg(prop, 2);
            if isa(prop, c"IFCPROPERTYLISTVALUE") {
                let (key, minimum) = match (spec.name.to_bytes(), title.to_bytes()) {
                    (b"O3HD_Terrain", b"Perimeter") => (c"perimeter", 3),
                    (b"O3HD_Terrain", b"Survey") => (c"points", 1),
                    (b"O3HD_Paving" | b"O3HD_Fence", b"Path") => (c"pts", 2),
                    _ => continue,
                };
                if let Some(points) = read_control_points(s, data, minimum == 1) {
                    if points.view().count() >= minimum {
                        row.replace(key, points)
                    }
                }
                continue;
            }
            if !isa(prop, c"IFCPROPERTYSINGLEVALUE") {
                continue;
            }
            let name = if spec.name == PAVING_DESIGN.name && title == c"smooth" {
                c"spline"
            } else {
                title
            };
            if let Some(&(key, kind)) = spec.fields.iter().find(|(key, _)| *key == name) {
                if let Some(v) = read_design_value(s, key, kind, data) {
                    row.replace_property(key, Some(v));
                }
            }
        }
        return true;
    }
    false
}

fn label_text(value: Value<'_>) -> CString {
    let mut bytes = [0; 1024];
    label(value, &mut bytes);
    fixed_cstr(&bytes).to_owned()
}

fn read_layer<'file>(
    s: &Step<'file>,
    library: PlanRef<'_>,
    layer: Entity<'file>,
    index: usize,
    width: f64,
) -> json::Owned {
    const RULES:[(&[u8],&CStr,&CStr);13]=[
        (b" air |cavity|air gap|airspace",c"default",c"air"),
        (b"brick",c"brick-red",c"cladding"),
        (b"stone|veneer",c"stone-ledgestone",c"cladding"),
        (b"stucco|render",c"stucco-white",c"cladding"),
        (b"siding|cladding|clapboard|weatherboard|shingle",c"siding-lap-white",c"cladding"),
        (b"gypsum|drywall|plasterboard|gyp|sheetrock|plaster",c"drywall",c"standard"),
        (b"insul|mineral wool|rockwool|rock wool|glass wool|glasswool|batt|eps|xps|polystyrene|foam",c"insulation",c"standard"),
        (b"osb|oriented strand",c"osb",c"standard"),
        (b"plywood|sheathing",c"plywood",c"standard"),
        (b"membrane|wrap|vapor|vapour|barrier|tyvek",c"house-wrap",c"standard"),
        (b"stud|timber|wood|lumber|framing|softwood",c"lumber-spf",c"framing"),
        (b"cmu|concrete block|masonry|block",c"block-concrete",c"framing"),
        (b"concrete|cement",c"concrete",c"framing"),
    ];
    let material = label_text(arg(link_to(s, layer, 0), 0));
    let mut name = label_text(arg(layer, 3));
    let role = label_text(arg(layer, 5));
    if name.is_empty() {
        name = if material.is_empty() {
            CString::new(format!("Layer {}", index + 1)).unwrap()
        } else {
            material.clone()
        };
    }
    let key = [b" ", name.to_bytes(), b" ", material.to_bytes(), b" "].concat();
    let (_, mut finish, mut usage) = RULES
        .into_iter()
        .find(|(terms, _, _)| contains_term(&key, terms))
        .unwrap_or((b"", c"default", c"standard"));
    if !material.is_empty() {
        if let Some(found) = library
            .field(c"materials")
            .children()
            .find(|m| !m.id().is_empty() && compare_names(m.text(c"name"), &material).is_eq())
        {
            finish = found.id()
        }
    }
    if matches!(
        role.to_bytes(),
        b"framing" | b"cladding" | b"air" | b"standard"
    ) {
        usage = &role
    }
    if eq(arg(layer, 2), c".T.") {
        usage = c"air"
    }
    if index != 0 && usage == c"cladding" {
        usage = c"standard"
    }
    let mut result = json::Owned::empty_object();
    let mut row = result.edit();
    row.set_text(c"name", &name);
    row.set_text(c"material", finish);
    row.set_text(c"role", usage);
    row.set_number(c"thickness", width);
    if finish == c"insulation" {
        row.set_flag(c"insulation", true)
    }
    if usage == c"framing" && finish == c"lumber-spf" {
        row.set_text(c"stud", if width > 4.5 { c"2x6" } else { c"2x4" });
        row.set_number(c"spacing", 16.0);
    }
    result
}

/// A single layer can still supply a width and axis offset even when
/// it doesn't produce a reusable multi-layer wall type.
#[derive(Default)]
struct ImportedAssembly<'file> {
    usage: Entity<'file>,
    width: f64,
    kind: Option<i32>,
}

fn read_assembly<'file>(
    s: &mut Step<'file>,
    library: PlanRef<'_>,
    mut plan: PlanEdit<'_>,
    e: Entity<'file>,
) -> ImportedAssembly<'file> {
    let mut result = ImportedAssembly::default();
    let mut set = e.link(Relation::Material);
    if set.is_null() {
        set = e.link(Relation::InstanceType).link(Relation::Material)
    }
    if isa(set, c"IFCMATERIALLAYERSETUSAGE") || isa(set, c"IFCMATERIALLAYERSETUSAGETAPERING") {
        result.usage = set;
        set = link_to(s, set, 0);
    }
    if !isa(set, c"IFCMATERIALLAYERSET") {
        return result;
    }
    let mut types = plan.field(c"wallTypes");
    if let ImportTarget::Assembly(index) = set.target() {
        let row = types.view().at(index);
        if !row.is_null() {
            result.width = wall_width(row);
            result.kind = Some(index);
        }
        return result;
    }
    let mut layers = Vec::new();
    let mut total = 0.;
    for t in child_tokens(arg(set, 0)) {
        if s.budget.exhausted() || layers.len() >= 128 {
            return result;
        }
        let layer = lookup(s, t);
        if !isa(layer, c"IFCMATERIALLAYER") && !isa(layer, c"IFCMATERIALLAYERWITHOFFSETS") {
            continue;
        }
        let width = real(arg(layer, 1)) * s.scale;
        if !(0.0..=2000.0).contains(&width) {
            return result;
        }
        layers.push((layer, width));
        total += width;
    }
    if !(0.01..=2000.0).contains(&total) {
        return result;
    }
    result.width = total;
    let count = layers.len() as i32;
    if count < 2 || types.view().count() >= 1024 || s.vertices > 100000 - count {
        return result;
    }
    s.vertices += count;
    let mut name = label_text(arg(set, 1));
    if name.is_empty() {
        name = CString::new(format!("Imported Wall {:.0} mm", total * 25.4)).unwrap()
    }
    let mut draft = json::Owned::empty_object();
    let mut row = draft.edit();
    let mut stack = row.ensure_array(c"layers");
    let mut main = None;
    let mut widest = 0;
    for (i, &(layer, width)) in layers.iter().enumerate() {
        let item = read_layer(s, library, layer, i, width);
        if main.is_none() && item.view().is(c"role", c"framing") {
            main = Some(i as i32);
        }
        if width > layers[widest].1 {
            widest = i
        }
        stack.append_owned(item);
    }
    let primary = main.unwrap_or(widest as i32);
    if main.is_none() && stack.view().at(primary).is(c"role", c"standard") {
        stack.at(primary).set_text(c"role", c"framing")
    }
    row.set_number(c"main", primary as f64);
    row.set_text(c"name", &name);
    let key = CString::new(format!("ifc-{:016x}", row.view().stamp(0))).unwrap();
    let index = if let Some(existing) = types.view().id_index(&key) {
        existing
    } else {
        row.set_text(c"id", &key);
        let index = types.view().count();
        if !types.append_owned(draft) {
            return result;
        }
        index
    };
    set.bind(ImportTarget::Assembly(index));
    result.kind = Some(index);
    result
}

/// The long side of the smallest box around an outline. It points along the
/// product's own axes where they agree.
fn long_direction(points: &[V], f: Frame) -> V {
    if points.len() < 2 {
        return v(1.0f64, 0.0f64);
    }
    let mut h: Vec<V> = points.to_vec();
    convex_outline(&mut h);
    let mut best: f64 = f64::INFINITY;
    let mut d: V = unit(sub(points[1], points[0]));
    for i in 0..h.len() {
        let u: V = unit(sub(h[(i + 1) % h.len()], h[i]));
        let b: Extents = extents(points, u);
        if b.width * b.depth >= best - 1e-07f64 {
            continue;
        }
        best = b.width * b.depth;
        d = if b.depth > b.width { perp(u) } else { u };
    }
    if dot(d, flat(f.x)) < (-1e-06f64)
        || (fabs(dot(d, flat(f.x))) < 1e-06f64 && dot(d, flat(f.y)) < 0.0f64)
    {
        d = mul(d, -1i32 as f64);
    }
    return d;
}

/// Both ends of the middle line through an outline. A shape that is not a plain
/// profile uses its full extent.
fn mid_span(points: &[V], profile: bool, u: V) -> (V, V) {
    let box0: Extents = extents(points, u);
    let mut lo: f64 = f64::INFINITY;
    let mut hi: f64 = -f64::INFINITY;
    let next = points.iter().cycle().skip(1);
    for (&a, &b) in points.iter().zip(next).filter(|_| profile) {
        let first: V = sub(a, box0.center);
        let last: V = sub(b, box0.center);
        let x: f64 = cross(u, first);
        let y: f64 = cross(u, last);
        if (x > 1e-07f64 && y > 1e-07f64)
            || (x < (-1e-07f64) && y < (-1e-07f64))
            || fabs(x - y) < 1e-09f64
        {
            continue;
        }
        let spot: f64 = dot(add(first, mul(sub(last, first), x / (x - y))), u);
        lo = fmin(lo, spot);
        hi = fmax(hi, spot);
    }
    if hi <= lo {
        lo = (-box0.width) * 0.5f64;
        hi = box0.width * 0.5f64;
    }
    return (add(box0.center, mul(u, lo)), add(box0.center, mul(u, hi)));
}

fn wall_path<'file>(s: &mut Step<'file>, e: Entity<'file>, f: Frame) -> Vec<V> {
    let mut path: Curve = Curve::default();
    for t in child_tokens(shape_reps(s, e)) {
        if s.budget.exhausted() {
            break;
        }
        let rep: Entity<'file> = lookup(s, t);
        if !eq(arg(rep, 1), c"'Axis'") {
            continue;
        }
        for part in child_tokens(arg(rep, 3)) {
            if s.budget.exhausted() || path.failed {
                break;
            }
            curve_items(s, lookup(s, part), f, &mut path, 0);
        }
        break;
    }
    if path.failed {
        return Vec::new();
    }
    return path.plan(1e-05f64);
}

fn import_wall<'file>(
    s: &mut Step<'file>,
    library: PlanRef<'_>,
    mut plan: PlanEdit<'_>,
    e: Entity<'file>,
    g: &Geometry<'file>,
    floor: &Floor<'file>,
) -> bool {
    let mut axis = wall_path(s, e, g.f);
    let has_axis = axis.len() >= 2;
    let path = if has_axis { &axis } else { &g.points };
    if path.len() < 2 {
        return false;
    }
    let mut a = path[0];
    let mut b = path[path.len() - 1];
    let ImportedAssembly {
        usage,
        width: total,
        kind,
    } = read_assembly(s, library, plan.reborrow(), e);
    let sign = if eq(arg(usage, 2), c".NEGATIVE.") {
        -1.
    } else {
        1.
    };
    let mut u = if has_axis {
        unit(sub(b, a))
    } else {
        long_direction(&g.points, g.f)
    };
    let bend = axis.len() > 2
        && axis[1..axis.len() - 1]
            .iter()
            .any(|&point| cross(u, sub(point, a)).abs() > 0.05);
    let mut measured = 0.;
    let arc = if bend {
        u = unit(sub(axis[1], axis[0]));
        arc_through(a, axis[axis.len() / 2], b).and_then(|(center, _)| {
            let radius = dist(center, a);
            if !axis
                .iter()
                .all(|&point| (dist(center, point) - radius).abs() <= 0.05)
            {
                return None;
            }
            if g.points.len() >= 3 {
                let mut min = f64::INFINITY;
                let mut max = 0.0_f64;
                for &point in &g.points {
                    let r = dist(center, point);
                    min = min.min(r);
                    max = max.max(r);
                }
                if max - min < radius {
                    measured = max - min
                }
            }
            let id = CString::new(format!("ifc-curve-{}", e.number())).unwrap();
            Some((id, center, radius))
        })
    } else {
        let bounds = extents(&g.points, u);
        let offset = if g.points.len() >= 3 && bounds.depth > 0.001 {
            measured = bounds.depth;
            cross(u, sub(bounds.center, a))
        } else if !usage.is_null() && total > 0.0 {
            (real(arg(usage, 3)) * s.scale + sign * total * 0.5) * dot(flat(g.f.y), perp(u))
        } else {
            0.
        };
        if has_axis && (offset.abs() < 0.75 || g.points.len() < 3) {
            a = add(a, mul(perp(u), offset));
            b = add(b, mul(perp(u), offset));
        } else {
            (a, b) = mid_span(&g.points, g.profile, u)
        }
        if dist(a, b) < 1. {
            return false;
        }
        axis = vec![a, b];
        None
    };
    let use_layers =
        total > 0. && (measured == 0. || (total > measured * 0.5 && total < measured * 2.));
    let thickness = if use_layers {
        total
    } else if measured > 0. {
        measured
    } else {
        6.
    };
    let mut next = plan.view().field(c"walls").count();
    if !(0.01..=2000.).contains(&thickness) || axis.len() as i32 > MAX_PRODUCTS - next + 1 {
        return false;
    }
    let ext = unpack(specification(
        s,
        e,
        Some(c"'Pset_WallCommon'"),
        c"'IsExternal'",
    ));
    let exterior = if eq(ext, c".T.") {
        Some(true)
    } else if eq(ext, c".F.") {
        Some(false)
    } else {
        None
    };
    let type_id = kind.filter(|_| use_layers).map(|index| {
        let mut row = plan.field(c"wallTypes").into_at(index);
        if let Some(outside) = exterior.filter(|_| !row.view().has(c"use")) {
            row.set_text(c"use", if outside { c"exterior" } else { c"interior" })
        }
        row.view().id().to_owned()
    });
    let reverse = !usage.is_null() && dot(flat(g.f.y), perp(u)) * sign > 0.;
    let height = if g.height > 0. {
        g.height
    } else if floor.height > 0. {
        floor.height
    } else {
        96.
    };
    for segment in axis.windows(2) {
        let (start, end) = (segment[0], segment[1]);
        let length = dist(start, end);
        if length < 1. {
            continue;
        }
        let mut wall = plan.append_entity(c"walls", Some(&floor.id));
        if wall.view().is_null() {
            return false;
        }
        if !matches!(e.target(), ImportTarget::Wall(_)) {
            e.bind(ImportTarget::Wall(next));
            read_entity_id(&mut wall, e, c"ifcGuid");
        }
        next += 1;
        wall.set_point(c"a", start);
        wall.set_point(c"b", end);
        wall.set_number(c"thickness", thickness);
        wall.set_number(c"height", height);
        if let Some(id) = &type_id {
            wall.set_text(c"typeId", id);
            if reverse {
                wall.set_flag(c"reverseLayers", true)
            }
        }
        if let Some(outside) = exterior {
            wall.set_flag(c"_external", outside)
        }
        if isa(e, c"IFCRAILING") {
            wall.set_text(c"kind", c"railing")
        }
        read_design(s, e, wall.reborrow(), WALL_DESIGN);
        if wall.view().is(c"kind", c"deck-railing") {
            read_design(s, e, wall.reborrow(), DECK_EDGE_DESIGN);
        }
        if let Some((id, center, radius)) = &arc {
            let mut curve = wall.ensure_object(c"curve");
            curve.set_text(c"id", id);
            curve.set_number(c"cx", center.x);
            curve.set_number(c"cy", center.y);
            curve.set_number(c"r", *radius);
            curve.set_number(c"facet", length);
        }
    }
    matches!(e.target(), ImportTarget::Wall(_))
}

#[derive(Clone, Copy)]
struct Joint {
    index: i32,
    a: V,
    b: V,
    u: V,
    length: f64,
    width: f64,
}

/// Move one end of a wall to where it meets a wall nearby. An end that already
/// touches a wall stays where it is.
fn heal_end(all: &mut [Joint], index: usize, second: bool) {
    let j: Joint = all[index];
    let (end, other) = if second { (j.b, j.a) } else { (j.a, j.b) };
    let mut q: V = end;
    let mut nearest: f64 = f64::INFINITY;
    for (i, k) in all.iter().enumerate() {
        if i == index {
            continue;
        }
        let d: V = sub(end, k.a);
        let dx: f64 = dot(d, k.u);
        let dy: f64 = cross(k.u, d);
        let reach: f64 = 0.75f64 * fmax(j.width, k.width) + 1.0f64;
        if fabs(dy) > reach || dx < -2.0f64 * reach || dx > k.length + 2.0f64 * reach {
            continue;
        }
        if fabs(dy) < 0.5f64 && dist(end, closest(end, k.a, k.b)) < 0.5f64 {
            return;
        }
        let det: f64 = cross(j.u, k.u);
        if fabs(det) < 0.15f64 {
            continue;
        }
        let t: f64 = dy / det;
        if fabs(t) > reach || fabs(t) >= nearest || fabs(t) < 1e-06f64 {
            continue;
        }
        let spot: V = add(end, mul(j.u, t));
        let pos: f64 = dot(sub(spot, k.a), k.u);
        let over: f64 = 0.75f64 * j.width + 1.0f64;
        if pos < (-over) || pos > k.length + over || dist(spot, other) < 1.0f64 {
            continue;
        }
        q = spot;
        nearest = fabs(t);
    }
    let j = &mut all[index];
    *(if second { &mut j.b } else { &mut j.a }) = q;
    j.length = dist(j.a, j.b);
    j.u = unit(sub(j.b, j.a));
}

fn heal_walls(s: &mut Step<'_>, mut plan: PlanEdit<'_>) -> bool {
    let (mut walls, levels) = plan.field_with(c"walls", c"levels");
    if walls.view().count() == 0 {
        return true;
    }
    let mut bounds = Bounds::default();
    for wall in walls.view().children() {
        grow(&mut bounds, wall.point(c"a"));
        grow(&mut bounds, wall.point(c"b"));
    }
    let center = mul(add(bounds.lo, bounds.hi), 0.5);
    if center.x.abs() > 12000. || center.y.abs() > 12000. {
        s.shift = v(
            (bounds.lo.x / 12.).round() * 12.,
            (bounds.lo.y / 12.).round() * 12.,
        );
    }
    let mut joints = Vec::new();
    for level in levels.children() {
        joints.clear();
        for index in 0..walls.view().count() {
            let mut wall = walls.at(index);
            if !wall.view().is(c"levelId", level.id()) {
                continue;
            }
            if joints.len() >= 8192 {
                return false;
            }
            let a = sub(wall.view().point(c"a"), s.shift);
            let b = sub(wall.view().point(c"b"), s.shift);
            if ![a.x, a.y, b.x, b.y].iter().all(|x| x.abs() < 1e7) {
                return false;
            }
            if wall.view().has(c"curve") {
                let mut curve = wall.field(c"curve");
                curve.set_number(c"cx", curve.view().num(c"cx") - s.shift.x);
                curve.set_number(c"cy", curve.view().num(c"cy") - s.shift.y);
            }
            joints.push(Joint {
                index,
                a,
                b,
                u: unit(sub(b, a)),
                length: dist(a, b),
                width: wall.view().num(c"thickness"),
            });
        }
        for k in 0..joints.len() {
            let mut wall = walls.at(joints[k].index);
            if !wall.view().has(c"curve") {
                heal_end(&mut joints, k, false);
                heal_end(&mut joints, k, true);
            }
            wall.set_point(c"a", joints[k].a);
            wall.set_point(c"b", joints[k].b);
        }
    }
    true
}

fn room_style<'a>(library: PlanRef<'a>, candidates: [&CStr; 3]) -> Option<&'a CStr> {
    const ROOMS: [(&[u8], &CStr); 13] = [
        (b"bed|bdrm| br |sleep|nursery", c"bedroom"),
        (
            b"bathroom|bath| wc |toilet|lav|powder|ensuite|shower",
            c"bath",
        ),
        (b"kitchen| kit ", c"kitchen"),
        (b"dining", c"dining"),
        (b"living|lounge|great room|sitting", c"living"),
        (b"family| den |recreation| rec |media", c"family"),
        (
            b"hall|corridor|entry|foyer|vestibule|lobby|landing|stair",
            c"hall",
        ),
        (b"closet|wardrobe|storage|pantry| wic ", c"closet"),
        (b"laundry|mudroom|mud room", c"laundry"),
        (b"office|study|library", c"office"),
        (b"garage|carport", c"garage"),
        (b"porch|deck|patio|terrace|balcony|veranda", c"porch"),
        (b"utility|mech|plant room|boiler|furnace", c"utility"),
    ];
    let types = library.field(c"rooms");
    // Exact matches in any of the three fields take priority over guesses.
    for name in candidates {
        if name.is_empty() {
            continue;
        }
        if let Some(row) = types.children().find(|row| {
            compare_names(name, row.id()).is_eq() || compare_names(name, row.text(c"label")).is_eq()
        }) {
            if !row.id().is_empty() {
                return Some(row.id());
            }
        }
    }
    for name in candidates {
        let key = [b" ", name.to_bytes(), b" "].concat();
        for (terms, id) in ROOMS {
            if contains_term(&key, terms) && !types.find_id(id).is_null() {
                return Some(id);
            }
        }
    }
    None
}

fn import_space<'file>(
    s: &Step<'file>,
    library: PlanRef<'_>,
    mut plan: PlanEdit<'_>,
    e: Entity<'file>,
    g: &Geometry<'file>,
    level: &Floor<'file>,
    rooms: &mut DetectedFaces,
) -> bool {
    let outline = g.points.len() >= 3;
    let mut pos = if outline {
        outline_label(&g.points)
    } else {
        flat(g.f.start)
    };
    let tags = plan.view().field(c"roomTags");
    let target = rooms.room_at(pos).and_then(|i| {
        let identity = rooms.rooms().get(i)?.tag;
        if identity.is_null() {
            return Some((i, None));
        }
        // A deck may already have a tag. Resolve it in the current drawing
        // and attach the space once, without replacing the platform type.
        let index = tags.child_index(identity)?;
        let tag = tags.at(index);
        (tag.has(c"ifcPlatformGuid") && !tag.has(c"ifcGuid")).then_some((i, Some(index)))
    });
    let (i, platform) = if let Some(target) = target {
        target
    } else {
        if !outline {
            return false;
        }
        let Some((i, room)) = rooms
            .rooms()
            .iter()
            .enumerate()
            .find(|(_, r)| r.tag.is_null() && contains(&g.points, r.label))
        else {
            return false;
        };
        pos = room.label;
        (i, None)
    };
    let mut name = label_text(arg(e, 7));
    if name.is_empty() {
        name = label_text(arg(e, 2))
    }
    let kind = label_text(arg(e, 4));
    let reference = label_text(unpack(specification(
        s,
        e,
        Some(c"'Pset_SpaceCommon'"),
        c"'Reference'",
    )));
    let mut tag = match platform {
        Some(index) => plan.field(c"roomTags").into_at(index),
        None => plan.append_entity(c"roomTags", Some(&level.id)),
    };
    if tag.view().is_null() {
        return false;
    }
    rooms.set_tag(i, &mut tag);
    tag.set_point(c"at", pos);
    if !name.is_empty() {
        tag.set_text(c"name", &name)
    }
    if platform.is_none() {
        if let Some(id) = room_style(library, [&kind, &reference, &name]) {
            tag.set_text(c"type", id)
        }
    }
    read_entity_id(&mut tag, e, c"ifcGuid");
    true
}

fn import_stair<'file>(
    s: &mut Step<'file>,
    mut plan: PlanEdit<'_>,
    e: Entity<'file>,
    floor: &Floor<'file>,
) -> bool {
    let mut stair = json::Owned::empty_object();
    if !read_design(s, e, stair.edit(), STAIR_DESIGN) {
        return false;
    }
    let data = stair.view();
    if !stair_types.iter().any(|name| data.is(c"type", name.text()))
        || !data.has(c"x")
        || !data.has(c"y")
    {
        return false;
    }
    let mut row = stair.edit();
    row.set_text(c"levelId", &floor.id);
    row.set_text(c"id", &entity_name(b's'));
    read_entity_id(&mut row, e, c"ifcGuid");
    plan.ensure_array(c"stairs").append_owned(stair)
}

fn import_finish<'file>(
    s: &Step<'file>,
    plan: PlanEdit<'_>,
    e: Entity<'file>,
    key: Option<CString>,
) {
    let finish = label_text(unpack(specification(
        s,
        e,
        Some(c"'O3HD_Surface'"),
        c"'Finish'",
    )));
    if let Some(key) = key.filter(|_| !finish.is_empty()) {
        set_surface(plan, &key, Some(&finish));
    }
}

fn import_pier<'file>(
    s: &Step<'file>,
    mut plan: PlanEdit<'_>,
    e: Entity<'file>,
    g: &Geometry<'file>,
    level: &Floor<'file>,
) -> bool {
    if !g.profile
        || !g.holes.is_null()
        || !(0.01..=12000.).contains(&g.height)
        || (g.points.len() != 4 && g.points.len() < 8)
    {
        return false;
    }
    let square = g.points.len() == 4;
    let mut axis = unit(flat(g.f.x));
    if square {
        let edge = sub(g.points[1], g.points[0]);
        if length(edge) > 0.01 && dot(unit(edge), axis).abs() < 0.999999 {
            axis = unit(edge)
        }
    }
    let size = extents(&g.points, axis);
    if !(0.1..=12000.).contains(&size.width) || (size.width - size.depth).abs() > 0.001 {
        return false;
    }
    for &point in &g.points {
        let delta = sub(point, size.center);
        if square {
            if (dot(delta, axis).abs() - size.width / 2.).abs() > 0.001
                || (cross(delta, axis).abs() - size.depth / 2.).abs() > 0.001
            {
                return false;
            }
        } else if (length(delta) - size.width / 2.).abs() > 0.001 {
            return false;
        }
    }
    let mut pier = plan.append_entity(c"piers", Some(&level.id));
    pier.set_xy(size.center);
    pier.set_text(c"shape", if square { c"square" } else { c"round" });
    pier.set_number(c"width", size.width);
    pier.set_number(c"height", g.height);
    pier.set_number(c"top", g.body.start.z + g.height - level.elevation);
    pier.set_number(c"rotation", size.u.y.atan2(size.u.x));
    read_entity_id(&mut pier, e, c"ifcGuid");
    let key = paint_key(pier.view().id(), c"body");
    import_finish(s, plan, e, key);
    true
}

/// A hole belongs to the floor. Overlapping slabs share a single editable cut.
fn duplicate_slab_cut(s: &Step<'_>, plan: PlanRef<'_>, level: &CStr, points: &[V]) -> bool {
    for slab in plan.field(c"slabs").children() {
        if s.budget.exhausted() {
            return true;
        }
        s.budget.charge();
        let ring = slab.field(c"pts");
        if !slab.flag(c"hole")
            || !slab.is(c"levelId", level)
            || ring.count() as usize != points.len()
        {
            continue;
        }
        if points.iter().enumerate().all(|(i, &point)| {
            if s.budget.exhausted() || dist(ring.at(i as i32).xy(), point) >= 1e-5 {
                return false;
            }
            s.budget.charge();
            true
        }) {
            return true;
        }
    }
    false
}

enum CutTarget<'a> {
    Roof(PlanEdit<'a>),
    Slab(PlanEdit<'a>, &'a CStr),
}

fn profile_cuts<'file>(s: &mut Step<'file>, g: &Geometry<'file>, mut target: CutTarget<'_>) {
    if nth(g.holes, 0).is_null() {
        return;
    }
    let mut found = 0;
    let mut vertices = g.points.len();
    for t in child_tokens(g.holes) {
        if s.budget.exhausted() || found >= 256 {
            break;
        }
        let bound = lookup(s, t);
        if isa(bound, c"IFCFACEOUTERBOUND") {
            continue;
        }
        let points = if isa(bound, c"IFCFACEBOUND") {
            curve(s, link_to(s, bound, 0), g.f)
        } else {
            curve(s, bound, g.body)
        };
        if points.len() < 3 || outline_area(&points).abs() < 0.01 {
            continue;
        }
        s.vertices += points.len() as i32;
        if s.vertices > 100000 {
            break;
        }
        match &mut target {
            CutTarget::Slab(plan, level) => {
                if vertices + points.len() > 2048
                    || duplicate_slab_cut(s, plan.view(), level, &points)
                {
                    continue;
                }
                vertices += points.len();
                let mut hole = plan.append_entity(c"slabs", Some(level));
                hole.set_flag(c"hole", true);
                hole.replace(c"pts", owned_ring(points));
            }
            CutTarget::Roof(row) => {
                row.ensure_array(c"cutouts")
                    .append_owned(owned_ring(points));
            }
        }
        found += 1;
    }
}

fn import_slab<'file>(
    s: &mut Step<'file>,
    mut plan: PlanEdit<'_>,
    e: Entity<'file>,
    g: &Geometry<'file>,
    level: &mut Floor<'file>,
) -> bool {
    let kind = arg(e, 4);
    let parent = e.link(Relation::Parent);
    let roof = eq(arg(e, 8), c".ROOF.") || isa(parent, c"IFCROOF");
    let deck = eq(kind, c"'Deck'") || eq(kind, c"'Porch'") || eq(kind, c"'Patio'");
    let top = g.body.start.z + g.height;
    if !roof && (eq(kind, c"'Deck Room'") || eq(kind, c"'Porch Room'")) {
        let mut tag = plan.append_entity(c"roomTags", Some(&level.id));
        tag.ensure_object(c"deck");
        tag.set_point(c"at", outline_label(&g.points));
        tag.set_text(
            c"type",
            if eq(kind, c"'Porch Room'") {
                c"porch"
            } else {
                c"deck"
            },
        );
        read_entity_id(&mut tag, e, c"ifcPlatformGuid");
        let mut cfg = tag.field(c"deck");
        read_design(s, e, cfg.reborrow(), DECK_DESIGN);
        cfg.set_number(c"height", top - level.elevation);
        let key = paint_key(tag.view().id(), c"floor");
        import_finish(s, plan, e, key);
        return true;
    }
    let paved = eq(kind, c"'PAVING'");
    let foundation = eq(arg(e, 8), c".BASESLAB.") && !roof && !deck && !paved;
    if foundation && (!g.profile || g.points.len() > 2048 || !(0.01..=12000.).contains(&g.height)) {
        return false;
    }
    let group = if roof {
        c"roofPlanes"
    } else if deck {
        c"decks"
    } else if foundation {
        c"slabs"
    } else if paved {
        c"paved"
    } else {
        if !eq(arg(e, 8), c".FLOOR.") {
            return false;
        }
        if level.slab == 0. {
            level.slab = g.height
        }
        return true;
    };
    if roof && !g.profile && isa(geometry(s, e, c"'Body'"), c"IFCFACETEDBREP") {
        return false;
    }
    if roof && isa(parent, c"IFCROOF") {
        parent.set_consumed(true)
    }
    let grade = if paved { site_grade(plan.view()) } else { 0. };
    let mut obj = plan.append_entity(group, (!paved).then_some(&level.id));
    read_entity_id(&mut obj, e, c"ifcGuid");
    obj.replace(
        if roof { c"outline" } else { c"pts" },
        owned_ring(g.points.iter().copied()),
    );
    obj.set_number(c"thickness", g.height);
    if roof {
        let up = mul(flat(g.body.z), -1.);
        let pitch = 12. * length(up) / g.body.z.z.abs().max(0.001);
        let up = unit(up);
        let size = extents(&g.points, perp(up));
        let base = sub(size.center, mul(up, size.depth / 2.));
        obj.set_point(c"up", up);
        let half = mul(size.u, size.width / 2.);
        obj.set_point(c"baseA", add(base, half));
        obj.set_point(c"baseB", sub(base, half));
        obj.set_number(
            c"baseHeight",
            top + dot(sub(base, flat(g.body.start)), up) * pitch / 12. + level.relative
                - level.elevation,
        );
        obj.set_number(c"pitch", pitch);
        obj.set_text(c"material", c"roof-shingle-charcoal");
        read_design(s, e, obj.reborrow(), PLANE_DESIGN);
        profile_cuts(s, g, CutTarget::Roof(obj));
    } else if foundation {
        obj.set_number(c"top", top - level.elevation);
        read_design(s, e, obj.reborrow(), SLAB_DESIGN);
        let key = paint_key(obj.view().id(), c"surface");
        import_finish(s, plan.reborrow(), e, key);
        profile_cuts(s, g, CutTarget::Slab(plan, &level.id));
    } else if deck {
        obj.set_number(c"height", top - level.elevation);
        obj.set_text(
            c"kind",
            if eq(kind, c"'Patio'") {
                c"patio"
            } else if eq(kind, c"'Porch'") {
                c"porch"
            } else {
                c"deck"
            },
        );
        read_design(s, e, obj.reborrow(), DECK_DESIGN);
        let key = paint_key(
            obj.view().id(),
            if obj.view().is(c"kind", c"patio") {
                c"surface"
            } else {
                c"decking"
            },
        );
        import_finish(s, plan, e, key);
    } else {
        obj.set_text(c"shape", c"polygon");
        obj.set_text(c"kind", c"patio");
        if !read_design(s, e, obj.reborrow(), PAVING_DESIGN) {
            obj.set_number(c"raise", top - grade)
        }
    }
    true
}

fn import_object<'file>(
    library: PlanRef<'_>,
    mut plan: PlanEdit<'_>,
    e: Entity<'file>,
    g: &Geometry<'file>,
    level: &Floor<'file>,
) -> bool {
    let mut size = extents(&g.points, unit(flat(g.f.x)));
    if size.width <= 0.
        || size.depth <= 0.
        || g.height <= 0.
        || size.width > 1e6
        || size.depth > 1e6
    {
        return false;
    }
    if isa(e, c"IFCBEAM") || isa(e, c"IFCBEAMSTANDARDCASE") {
        let mut beam = plan.append_entity(c"beams", Some(&level.id));
        if size.depth > size.width {
            size = extents(&g.points, perp(size.u))
        }
        let half = mul(size.u, size.width / 2.);
        beam.set_point(c"a", sub(size.center, half));
        beam.set_point(c"b", add(size.center, half));
        beam.set_number(c"depth", g.height);
        beam.set_number(c"top", g.body.start.z + g.height - level.elevation);
        beam.set_number(c"width", size.depth);
        read_entity_id(&mut beam, e, c"ifcGuid");
        return true;
    }
    let tag = label_text(arg(e, 7));
    let name = label_text(arg(e, 2));
    let def = library.field(c"items").field(&tag);
    let plant = isa(e, c"IFCGEOGRAPHICELEMENT")
        && def
            .text(c"category")
            .to_bytes()
            .get(..6)
            .is_some_and(|p| p.eq_ignore_ascii_case(b"Plants"));
    let floor = if plant {
        first_site_floor(plan.view()).id().to_owned()
    } else {
        level.id.clone()
    };
    let mut obj = plan.append_entity(c"objects", Some(&floor));
    obj.set_text(
        c"catalogId",
        if def.is_null() { c"shape-box" } else { &tag },
    );
    if !name.is_empty() && !def.is(c"name", &name) {
        obj.set_text(c"label", &name)
    }
    obj.set_xy(size.center);
    obj.set_number(c"width", size.width);
    obj.set_number(c"depth", size.depth);
    obj.set_number(c"height", g.height);
    obj.set_number(c"rotation", size.u.y.atan2(size.u.x));
    obj.set_number(
        c"elevation",
        if plant {
            0.
        } else {
            g.body.start.z - level.elevation
        },
    );
    read_entity_id(&mut obj, e, c"ifcGuid");
    true
}

fn import_fence<'file>(s: &mut Step<'file>, mut plan: PlanEdit<'_>, e: Entity<'file>) -> bool {
    let mut fence = json::Owned::empty_object();
    let mut row = fence.edit();
    row.set_text(c"style", c"privacy");
    row.set_number(c"height", 72.);
    row.set_number(c"postSpacing", 96.);
    if !read_design(s, e, row.reborrow(), FENCE_DESIGN) || row.view().field(c"pts").count() < 2 {
        return false;
    }
    row.set_text(c"id", &entity_name(b'f'));
    read_entity_id(&mut row, e, c"ifcGuid");
    plan.ensure_array(c"fences").append_owned(fence)
}

fn import_site<'file>(s: &mut Step<'file>, mut plan: PlanEdit<'_>) {
    let e = s.site;
    if e.is_null() {
        return;
    }
    let mut f = IDENTITY;
    if !eq(arg(e, 5), c"$") && !placement(s, &mut f, link_to(s, e, 5), 0) {
        return;
    }
    f.start.x -= s.shift.x;
    f.start.y += s.shift.y;
    let mut terrain = json::Owned::empty_object();
    if read_design(s, e, terrain.edit(), TERRAIN_DESIGN)
        && terrain.view().field(c"perimeter").count() >= 3
    {
        plan.replace(c"terrain", terrain);
    }
    for t in shape_reps(s, e).children() {
        if s.budget.exhausted() {
            break;
        }
        let rep = lookup(s, t);
        if !eq(arg(rep, 1), c"'FootPrint'") {
            continue;
        }
        for point in arg(rep, 3).children() {
            if s.budget.exhausted()
                || s.vertices > 100000
                || plan.view().field(c"propertyLines").count() >= MAX_PRODUCTS
            {
                break;
            }
            let mut path = Curve::default();
            curve_items(s, lookup(s, point), f, &mut path, 0);
            if path.failed || path.points.len() < 2 {
                continue;
            }
            let pts = &path.points;
            let closed = pts.len() >= 4 && dist(flat(pts[0]), flat(pts[pts.len() - 1])) < 0.001;
            let corners = &pts[..pts.len() - usize::from(closed)];
            let mut line = plan.append_entity(c"propertyLines", None);
            line.replace(c"pts", owned_ring(corners.iter().copied().map(flat)));
            line.set_flag(c"closed", closed);
            s.vertices += pts.len() as i32;
        }
    }
}

/// Prefer the explicit void geometry. Some writers supply only a placement
/// for that void and leave the dimensions on the door or window.
fn opening_geometry<'file>(
    s: &Step<'file>,
    opening: Entity<'file>,
    fill: Entity<'file>,
) -> Option<Geometry<'file>> {
    let mut g = Geometry::default();
    let placed = !opening.is_null() && read_geometry(s, opening, &mut g);
    if fill.is_null() || (placed && !g.points.is_empty()) {
        return placed.then_some(g);
    }
    let old = g.f;
    if read_geometry(s, fill, &mut g) {
        if placed && g.points.is_empty() && eq(arg(fill, 5), c"$") {
            g.f = old;
            g.body = old;
        }
        Some(g)
    } else {
        placed.then_some(Geometry {
            f: old,
            body: old,
            ..Default::default()
        })
    }
}

fn nearest_wall<'plan>(
    walls: PlanRef<'plan>,
    level: &CStr,
    center: V,
    axis: Option<V>,
) -> Option<PlanRef<'plan>> {
    let mut nearest = f64::INFINITY;
    let mut best = None;
    for wall in walls.children() {
        if !wall.is(c"levelId", level)
            || axis.is_some_and(|u| dot(u, unit(wall.direction())).abs() < 0.9)
        {
            continue;
        }
        let d = dist(center, closest(center, wall.point(c"a"), wall.point(c"b")));
        if d <= wall.num(c"thickness") * 0.5 + 4.0 && d < nearest {
            nearest = d;
            best = Some(wall)
        }
    }
    best
}

fn door_handing<'file>(s: &Step<'file>, fill: Entity<'file>, direction: V, mut row: PlanEdit<'_>) {
    let mut frame = IDENTITY;
    placement(s, &mut frame, link_to(s, fill, 5), 0);
    row.set_flag(c"swingRight", dot(flat(frame.y), perp(direction)) < 0.);
    let unspecified = |op: Value<'_>| op.is_null() || eq(op, c"$") || eq(op, c".NOTDEFINED.");
    let mut op = arg(fill, 11);
    if unspecified(op) {
        op = arg(fill, 10)
    }
    let kind = fill.link(Relation::InstanceType);
    if unspecified(op) && !kind.is_null() {
        op = arg(kind, if isa(kind, c"IFCDOORSTYLE") { 8 } else { 10 });
    }
    let name = op.text();
    if name.len() < 128 && contains_term(name, b"LEFT|RIGHT") {
        let sign = if contains_term(name, b"LEFT") {
            -1.
        } else {
            1.
        };
        row.set_flag(c"hingeAtB", dot(flat(frame.x), direction) * sign > 0.);
    }
}

fn import_opening<'file>(
    s: &mut Step<'file>,
    library: PlanRef<'_>,
    mut plan: PlanEdit<'_>,
    e: Entity<'file>,
    floors: &Storeys<'file>,
) -> bool {
    let door = door_item(e);
    let window = window_item(e);
    let (fill, opening) = if door || window {
        (e, e.link(Relation::Opening))
    } else {
        (Entity::default(), e)
    };
    let anchor = opening.link(Relation::Wall);
    let walls = plan.view().field(c"walls");
    let mut wall = match anchor.target() {
        ImportTarget::Wall(i) if wall_entity(anchor) => walls.at(i),
        _ => PlanRef::empty(),
    };
    if fill.is_null() && wall.is_null() {
        return false;
    }
    let Some(g) = opening_geometry(s, opening, fill) else {
        return false;
    };
    s.vertices += g.n();
    if s.vertices > 100000 {
        return false;
    }
    let level = floors.floor(if wall.is_null() { e } else { anchor }, g.body.start.z);
    let seek = wall.is_null() && g.points.len() >= 2;
    let mut direction = if !wall.is_null() {
        unit(wall.direction())
    } else if seek {
        long_direction(&g.points, g.f)
    } else {
        unit(flat(g.f.x))
    };
    let size = extents(&g.points, direction);
    let mut width = real(arg(fill, 9)) * s.scale;
    let mut height = real(arg(fill, 8)) * s.scale;
    if width <= 0. {
        width = size.width
    }
    if height <= 0. {
        height = g.height
    }
    if !(0.1..=100000.).contains(&width) || !(0.1..=100000.).contains(&height) {
        return false;
    }
    let mut sill = g.body.start.z - level.elevation;
    let native = s.is_native_export();
    if fill.is_null() && (height < 60. || sill >= 6.) && !native {
        return false;
    }
    let center = if g.points.len() >= 2 {
        size.center
    } else {
        flat(g.f.start)
    };
    if wall.is_null() || wall.has(c"curve") {
        let Some(found) = nearest_wall(walls, &level.id, center, seek.then_some(direction)) else {
            return false;
        };
        wall = found;
        direction = unit(wall.direction());
    }
    let offset = dot(sub(center, wall.point(c"a")), direction);
    let span = length(wall.direction());
    if offset < -0.1 || offset > span + 0.1 || width > span + 1. {
        return false;
    }
    let id = wall.id().to_owned();
    let mut row = plan.append_entity(c"openings", None);
    let kind = if door {
        c"door"
    } else if window {
        c"window"
    } else {
        c"opening"
    };
    row.set_text(c"kind", kind);
    row.set_text(c"wallId", &id);
    row.set_number(c"width", width);
    row.set_number(c"height", height);
    row.set_number(c"offset", clamp(offset, 0., span));
    if !window && sill.abs() < 3. && !native {
        sill = 0.
    }
    row.set_number(c"sill", sill.max(0.));
    let style = label_text(arg(fill, 7));
    if !style.is_empty() && library.field(c"styles").find_id(&style).is(c"kind", kind) {
        row.set_text(c"style", &style)
    }
    read_entity_id(&mut row, e, c"ifcGuid");
    if door {
        door_handing(s, fill, direction, row.reborrow())
    }
    read_design(s, e, row, OPENING_DESIGN);
    if !opening.is_null() {
        opening.set_consumed(true)
    }
    true
}

fn furnishing<'file>(e: Entity<'file>) -> bool {
    if (isa(e, c"IFCFLOWTERMINAL") as i32) != 0
        || (isa(e, c"IFCBEAM") as i32) != 0
        || (isa(e, c"IFCBEAMSTANDARDCASE") as i32) != 0
        || (isa(e, c"IFCSYSTEMFURNITUREELEMENT") as i32) != 0
    {
        return true;
    }
    CLASSES.iter().any(|rule| isa(e, rule.entity))
}

fn omit_item<'file>(s: &mut Step<'file>, e: Entity<'file>) {
    if e.consumed() {
        return;
    }
    e.set_consumed(true);
    let name = e.kind();
    record_omission(&mut s.omissions, name);
    s.rejected += 1;
}

fn record_omission(omissions: &mut Vec<(String, i32)>, name: &[u8]) {
    // Entity names are ASCII. Maintain encounter order and the historical
    // cutoff, including grouping every subsequent occurrence under Other.
    let key = if (3..72).contains(&name.len()) && omissions.len() < 24 {
        String::from_utf8_lossy(name).to_ascii_uppercase()
    } else {
        "Other".to_owned()
    };
    if let Some((_, quantity)) = omissions.iter_mut().find(|(label, _)| label == &key) {
        *quantity += 1;
    } else {
        omissions.push((key, 1))
    }
}

fn is_opening<'file>(e: Entity<'file>) -> bool {
    return (isa(e, c"IFCOPENINGELEMENT") as i32) != 0
        || (isa(e, c"IFCOPENINGSTANDARDCASE") as i32) != 0;
}

fn convert<'file>(
    s: &mut Step<'file>,
    library: PlanRef<'_>,
    mut plan: PlanEdit<'_>,
    skipped: &mut i32,
) -> bool {
    plan.set_number(c"version", 2.);
    plan.ensure_array(c"walls");
    plan.ensure_array(c"wallTypes");
    if !relationships(s, plan.reborrow()) {
        return false;
    }
    let Some(mut floors) = storeys(s, plan.reborrow()) else {
        return false;
    };
    let mut products = 0;

    // Walls provide the anchors for openings and the boundaries for rooms.
    for e in s.entities().filter(|&e| wall_entity(e)) {
        products += 1;
        if products > MAX_PRODUCTS || s.budget.exhausted() {
            return false;
        }
        let mut g = Geometry::default();
        if read_geometry(s, e, &mut g)
            && import_wall(
                s,
                library,
                plan.reborrow(),
                e,
                &g,
                floors.floor(e, g.f.start.z),
            )
        {
            e.set_consumed(true);
        } else {
            omit_item(s, e);
            *skipped += 1;
        }
        s.vertices += g.n();
        if s.vertices > 100000 {
            return false;
        }
    }
    if !heal_walls(s, plan.reborrow()) {
        return false;
    }
    import_site(s, plan.reborrow());

    // Finish platforms before matching their spaces. Imported slab heights
    // contribute to the final storey elevations used for opening sills.
    for e in s.entities() {
        let parent = e.link(Relation::Parent);
        let slab = slab_type(e);
        let stair = isa(e, c"IFCSTAIR")
            || isa(e, c"IFCRAMP")
            || (slab && eq(arg(e, 8), c".LANDING.") && !isa(parent, c"IFCSTAIR"));
        let fence = isa(e, c"IFCRAILING") && eq(arg(e, 4), c"'FENCE'");
        if e.consumed() || !(slab || stair || fence || pad_type(e) || furnishing(e)) {
            continue;
        }
        products += 1;
        if products > MAX_PRODUCTS || s.budget.exhausted() || s.vertices > 100000 {
            return false;
        }
        if isa(parent, c"IFCSTAIR") || isa(parent, c"IFCRAMP") {
            continue;
        }
        if fence {
            e.set_consumed(import_fence(s, plan.reborrow(), e));
            continue;
        }
        let mut g = Geometry::default();
        if !read_geometry(s, e, &mut g) {
            continue;
        }
        s.vertices += g.n();
        if s.vertices > 100000 {
            return false;
        }
        let floor = floors.floor_mut(e, g.body.start.z);
        if stair {
            e.set_consumed(import_stair(s, plan.reborrow(), e, floor));
        } else if g.points.len() >= 3 {
            e.set_consumed(if slab {
                import_slab(s, plan.reborrow(), e, &g, floor)
            } else if pad_type(e) {
                import_pier(s, plan.reborrow(), e, &g, floor)
            } else {
                import_object(library, plan.reborrow(), e, &g, floor)
            });
        }
        if !e.consumed() && !e.contained() && !isa(parent, c"IFCROOF") {
            omit_item(s, e)
        }
    }
    heights(plan.reborrow(), &mut floors.0);
    let mut rooms: Vec<Option<DetectedFaces>> = floors.0.iter().map(|_| None).collect();
    for e in s.entities() {
        let space = isa(e, c"IFCSPACE");
        if !space
            && !door_item(e)
            && !window_item(e)
            && !(is_opening(e) && e.link(Relation::Fill).is_null())
        {
            continue;
        }
        products += 1;
        if products > MAX_PRODUCTS || s.budget.exhausted() || s.vertices > 100000 {
            return false;
        }
        if space {
            let mut g = Geometry::default();
            if read_geometry(s, e, &mut g) {
                let i = floors.locate(e, g.f.start.z);
                let level = &floors.0[i];
                let found =
                    rooms[i].get_or_insert_with(|| DetectedFaces::new(plan.view(), &level.id));
                s.vertices += g.n();
                e.set_consumed(import_space(
                    s,
                    library,
                    plan.reborrow(),
                    e,
                    &g,
                    level,
                    found,
                ));
            }
        } else {
            e.set_consumed(import_opening(s, library, plan.reborrow(), e, &floors));
            if !e.consumed() {
                *skipped += 1
            }
        }
        if !e.consumed() {
            omit_item(s, e)
        }
    }
    std::mem::drop(rooms);
    if s.budget.exhausted() || s.vertices > 100000 {
        return false;
    }

    let tags = plan.view().field(c"roomTags");
    let has_decks = plan.view().field(c"decks").count() != 0
        || tags.children().any(|tag| tag.has(c"ifcPlatformGuid"));
    for e in s.entities() {
        if e.consumed()
            || !e.contained()
            || isa(e, c"IFCBUILDINGSTOREY")
            || isa(e, c"IFCSITE")
            || isa(e, c"IFCBUILDING")
            || is_opening(e)
        {
            continue;
        }
        if has_decks
            && ((isa(e, c"IFCRAILING") && eq(arg(e, 4), c"'Deck Rail'"))
                || (isa(e, c"IFCSTAIR") && eq(arg(e, 2), c"'Deck Steps'")))
        {
            continue;
        }
        omit_item(s, e);
    }
    if tags.count() != 0 {
        normalize_rooms(library, plan.reborrow())
    }
    let drawing = plan.view();
    [
        c"slabs",
        c"piers",
        c"walls",
        c"objects",
        c"beams",
        c"roofPlanes",
        c"decks",
        c"paved",
        c"propertyLines",
        c"fences",
        c"stairs",
    ]
    .iter()
    .any(|name| drawing.field(name).count() != 0)
        || drawing.has(c"terrain")
}

fn omit_reason(name: &str) -> &'static str {
    match name {
        "IFCSPACE" => "no enclosing room",
        "IFCDOOR" | "IFCWINDOW" => "missing size or matching wall",
        "IFCOPENINGELEMENT" => "unmatched void or recess",
        "IFCSTAIR" | "IFCRAMP" => "no editable run dimensions",
        "IFCROOF" => "no usable roof planes",
        "IFCSLAB" => "unrecognised slab",
        _ => "unsupported shape or missing geometry",
    }
}

#[derive(Default)]
struct ImportHeading {
    title: String,
    source: String,
    schema: String,
    version: String,
}

fn import_text<const N: usize>(value: &CStr, fallback: &CStr) -> String {
    let mut buffer = [0u16; N];
    write_wide(&mut buffer, if value.is_empty() { fallback } else { value });
    String::from_utf16_lossy(wide_content(&buffer))
}

/// Copy display labels before releasing the input file.
fn import_heading(s: &Step<'_>) -> ImportHeading {
    let mut schema = [0i8; 1024];
    let mut name = [0i8; 1024];
    let mut program = [0i8; 1024];
    let mut version = [0i8; 1024];
    {
        label(nth(nth(s.header(true), 0), 0), &mut schema);
        label(arg(s.project, 5), &mut name);
        if name[0] == 0 {
            label(arg(s.project, 2), &mut name)
        }
        label(arg(s.application, 2), &mut program);
        label(arg(s.application, 1), &mut version);
        if program[0] == 0 {
            let names = s.header(false);
            label(nth(names, 5), &mut program);
            if program[0] == 0 {
                label(nth(names, 4), &mut program)
            }
        }
    }
    let source = fixed_cstr(&program);
    let revision = fixed_cstr(&version);
    let version = if revision.is_empty()
        || source
            .to_bytes()
            .windows(revision.count_bytes())
            .any(|part| part == revision.to_bytes())
    {
        String::new()
    } else {
        import_text::<96>(revision, c"")
    };
    ImportHeading {
        title: import_text::<192>(fixed_cstr(&name), c"Untitled project"),
        source: import_text::<192>(source, c"Unknown application"),
        schema: import_text::<64>(fixed_cstr(&schema), c"IFC"),
        version,
    }
}

fn import_report(
    s: &Step<'_>,
    drawing: PlanRef<'_>,
    heading: ImportHeading,
    out: &mut [u16; 2048],
) {
    use std::fmt::Write as _;
    let ImportHeading {
        title,
        schema,
        source,
        version,
    } = heading;
    let count = |key: &CStr| drawing.field(key).count();
    let openings = drawing.field(c"openings");
    let doors = openings
        .children()
        .filter(|row| row.is(c"kind", c"door"))
        .count();
    let windows = openings
        .children()
        .filter(|row| row.is(c"kind", c"window"))
        .count();
    let cased = openings.count() as usize - doors - windows;
    let decks = count(c"decks") as usize
        + drawing
            .field(c"roomTags")
            .children()
            .filter(|row| row.has(c"ifcPlatformGuid"))
            .count();
    let mut msg = format!(
        "Import {title} as a new plan?\n{schema}, {}, {source} {version}\n\n\
        Floors {}    Walls {}    Wall types {}    Rooms {}\n\
        Doors {doors}    Windows {windows}    Cased openings {cased}\n\
        Roof planes {}    Beams {}    Stairs {}    Decks {decks}\n\
        Objects and plants {}    Property lines {}    Fences {}    Paved areas {}",
        s.units,
        count(c"levels"),
        count(c"walls"),
        count(c"wallTypes"),
        count(c"roomTags"),
        count(c"roofPlanes"),
        count(c"beams"),
        count(c"stairs"),
        count(c"objects"),
        count(c"propertyLines"),
        count(c"fences"),
        count(c"paved")
    );
    let (slabs, piers) = (drawing.field(c"slabs"), count(c"piers"));
    if slabs.count() != 0 || piers != 0 {
        let holes = slabs.children().filter(|row| row.flag(c"hole")).count();
        let _ = write!(
            msg,
            "\nConcrete slabs {}    Holes {holes}    Piers and pads {piers}",
            slabs.count() as usize - holes
        );
    }
    if count(c"walls") == 0 {
        msg.push_str("\nNo walls were found.")
    }
    if s.assumed {
        msg.push_str("\nThe file has no length unit. Metres were assumed.")
    }
    if length(s.shift) > 0. {
        msg.push_str("\nThe building was moved near the plan origin.")
    }
    if s.rejected != 0 {
        let _ = write!(msg, "\n\nItems omitted {}", s.rejected);
        for (i, (name, n)) in s.omissions.iter().enumerate() {
            if i >= 6 {
                msg.push_str("\nOther types omitted.");
                break;
            }
            if msg.encode_utf16().count() > 1760 {
                break;
            }
            let _ = write!(msg, "\n{n} {name} ({})", omit_reason(name));
        }
    }
    msg.push_str("\n\nPlease check the imported plan before using it.");
    out.fill(0);
    append_wide(out, &msg);
}

const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// Read a whole text file of a reasonable size. Text never contains a NUL.
fn read_source(path: &std::path::Path) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if !(1..=MAX_FILE_BYTES).contains(&size) {
        return None;
    }
    let mut source = Vec::with_capacity(size as usize);
    file.take(size).read_to_end(&mut source).ok()?;
    (source.len() as u64 == size && !source.contains(&0)).then_some(source)
}

/// Keep the source, index and draft local until every conversion pass succeeds.
pub(crate) fn import_ifc(
    library: PlanRef<'_>,
    path: &[u16],
    skipped: &mut i32,
    summary: Option<&mut [u16; 2048]>,
) -> Option<json::Owned> {
    *skipped = 0;
    let path = OsString::from_wide(path);
    // Tokens and relationships cannot outlive this source.
    let source = read_source(path.as_ref())?;
    let index = part21::parse(&source)?;
    let mut s = Step::start(&index, 6_000_000);
    let mut plan = json::Owned::empty_object();
    if !convert(&mut s, library, plan.edit(), skipped) {
        return None;
    }
    if let Some(out) = summary {
        let heading = import_heading(&s);
        import_report(&s, plan.view(), heading, out);
    }
    Some(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slab_bottom_can_be_reversed_and_shifted() {
        let top = [(0., 0.), (6., 0.), (6., 3.), (0., 3.)].map(|(x, y)| V3 { x, y, z: 8. });
        let mut bottom = [1, 0, 3, 2].map(|i| V3 { z: 2., ..top[i] });
        assert_eq!(match_rings(&top, &bottom), Some((1, 6.)));
        assert_eq!(match_rings(&top, &top), None);
        assert_eq!(match_rings(&top, &bottom[..3]), None);
        bottom[3].z += 0.1;
        assert_eq!(match_rings(&top, &bottom), None);
    }

    #[test]
    fn arc_interpolates_heights_and_keeps_straight_segments() {
        let mut pts = [
            V3 {
                x: -1.,
                y: 0.,
                z: 2.,
            },
            V3 {
                x: 0.,
                y: 1.,
                z: 3.,
            },
            V3 {
                x: 1.,
                y: 0.,
                z: 8.,
            },
        ];
        let curve = arc_points(pts);
        assert_eq!(curve.len(), 13);
        assert!(curve[6].x.abs() < 1e-9 && (curve[6].y - 1.).abs() < 1e-9);
        assert_eq!(curve[6].z, 5.);
        pts[1].y = 0.;
        assert_eq!(arc_points(pts)[1].z, 3.);
    }

    #[test]
    fn outline_removes_duplicates_and_interior_points() {
        let mut q = vec![
            v(3., 0.),
            v(1., 1.),
            v(0., 3.),
            v(0., 0.),
            v(-0., 0.),
            v(2., 0.),
        ];
        convex_outline(&mut q);
        assert_eq!(
            q.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
            [(0., 0.), (3., 0.), (0., 3.)]
        );
        let mut same = vec![v(2., 3.); 20];
        convex_outline(&mut same);
        assert_eq!(same.len(), 1);
    }

    #[test]
    fn indices_are_finite_one_based_and_whole() {
        for i in [0., -1., 1.5, 4., f64::NAN, f64::INFINITY] {
            assert_eq!(point_index(i, 3), None);
        }
        assert_eq!(point_index(1., 3), Some(0));
        assert_eq!(point_index(3., 3), Some(2));
    }

    fn file(header: &str, data: &str) -> Vec<u8> {
        format!("ISO-10303-21;HEADER;{header}ENDSEC;DATA;{data}ENDSEC;END-ISO-10303-21;")
            .into_bytes()
    }

    fn accepts(data: &str) -> bool {
        part21::parse(&file("", data)).is_some()
    }

    #[test]
    fn native_ifc_exports_recognize_both_product_names() {
        for (name, native) in [
            ("HomeCraft", true),
            ("Open Architect", true),
            ("Other", false),
        ] {
            let source = file("", &format!("#1=IFCAPPLICATION($,'0.1.0','{name}',$);"));
            let index = part21::parse(&source).unwrap();
            let mut step = Step::start(&index, 16);
            step.application = step.item(0);
            assert_eq!(step.is_native_export(), native);
        }
    }

    /// Write a value back in its shortest form.
    fn show(value: Value<'_>) -> String {
        let text = value.text();
        let mut out = String::from_utf8(text.to_vec()).unwrap();
        let children: Vec<_> = value.children().map(show).collect();
        if !children.is_empty() || text.is_empty() {
            out += &format!("({})", children.join(","))
        }
        out
    }
    fn show_at(index: &part21::Index, start: usize) -> String {
        show(Value::at(index.source, &index.values, start))
    }

    fn label_of(text: &[u8]) -> String {
        String::from_utf8(part21::label(text)).unwrap()
    }

    #[test]
    fn import_summary_keeps_utf16_limits_and_the_original_omission_order() {
        let drawing = json::Owned::from_bytes(
            br#"{
            "openings":[{"kind":"door"},{"kind":"window"},{"kind":"cased"}],
            "roomTags":[{"ifcPlatformGuid":"A"}],"decks":[{}],
            "slabs":[{"hole":true},{}],"piers":[{}]
        }"#,
        )
        .unwrap();
        let mut step = Step {
            units: "metres",
            assumed: true,
            ..Default::default()
        };
        for name in [
            "IfcSpace",
            "IFCSPACE",
            "IfcDoor",
            "IFCSTAIR",
            "IfcSlab",
            "IFCROOF",
            "IFCWINDOW",
            "IFCOPENINGELEMENT",
        ] {
            record_omission(&mut step.omissions, name.as_bytes());
            step.rejected += 1;
        }
        let mut text = [1; 2048];
        import_report(
            &step,
            drawing.view(),
            ImportHeading {
                title: "Étage".to_owned(),
                ..Default::default()
            },
            &mut text,
        );
        let message = String::from_utf16(wide_content(&text)).unwrap();
        assert!(message.starts_with("Import Étage as a new plan?"));
        assert!(message.contains("Doors 1    Windows 1    Cased openings 1"));
        assert!(message.contains("Decks 2"));
        assert!(message.contains("Concrete slabs 1    Holes 1    Piers and pads 1"));
        assert!(message.contains("Items omitted 8\n2 IFCSPACE (no enclosing room)\n1 IFCDOOR"));
        assert!(!message.contains("IFCOPENINGELEMENT"));
        assert!(message
            .ends_with("Other types omitted.\n\nPlease check the imported plan before using it."));
        assert_eq!(import_text::<4>(c"abcd", c"fallback"), "");
        assert_eq!(import_text::<4>(c"abc", c"fallback"), "abc");
        for i in 0..1000 {
            record_omission(&mut step.omissions, format!("TYPE{i}").as_bytes());
        }
        assert_eq!(step.omissions.len(), 25);
        assert_eq!(step.omissions[24].0, "Other");
    }

    #[test]
    fn design_properties_reject_wrong_types_and_partial_coordinate_sets() {
        let designs = [
            STAIR_DESIGN,
            DECK_DESIGN,
            DECK_EDGE_DESIGN,
            SLAB_DESIGN,
            PAVING_DESIGN,
            FENCE_DESIGN,
            TERRAIN_DESIGN,
            OPENING_DESIGN,
            WALL_DESIGN,
            PLANE_DESIGN,
        ];
        assert_eq!(designs.iter().map(|d| d.fields.len()).sum::<usize>(), 130);
        for design in designs {
            let mut keys = HashSet::new();
            assert!(design.fields.len() <= 62);
            assert!(design
                .fields
                .iter()
                .all(|(name, _)| keys.insert(*name) && name.count_bytes() <= 63));
        }
        let source = file(
            "",
            concat!(
                "#1=A((IFCLENGTHMEASURE(12.),IFCLENGTHMEASURE(24.)),",
                "(IFCLENGTHMEASURE(12.),IFCLENGTHMEASURE(24.),IFCLENGTHMEASURE(36.)),",
                "IFCBOOLEAN(.T.),IFCREAL(10000001.),IFCLENGTHMEASURE(27.));"
            ),
        );
        let index = part21::parse(&source).unwrap();
        let mut s = Step::start(&index, 16);
        s.scale = 0.5;
        s.shift = v(2., 4.);
        let e = s.item(0);
        assert!(read_control_points(&mut s, arg(e, 0), true).is_none());
        let survey = read_control_points(&mut s, arg(e, 1), true).unwrap();
        let point = survey.view().at(0);
        assert_eq!(point.point(c"p").x, 4.);
        assert_eq!(point.point(c"p").y, 8.);
        assert_eq!(point.num(c"z"), 18.);
        assert!(read_design_value(&s, c"x", DesignKind::Length, arg(e, 2)).is_none());
        assert!(read_design_value(&s, c"pitch", DesignKind::Real, arg(e, 3)).is_none());
        let v = read_design_value(&s, c"baseB.x", DesignKind::Length, arg(e, 4)).unwrap();
        assert_eq!(v.view().as_number(0.), 11.5);
    }

    #[test]
    fn wall_layers_preserve_catalog_overrides_order_and_shared_types() {
        let bytes = file(
            "",
            concat!(
                "#1=IFCMATERIAL('Brick');#2=IFCMATERIAL('Timber');",
                "#3=IFCMATERIALLAYER(#1,1.,.F.,'Siding');",
                "#4=IFCMATERIALLAYER(#2,5.5,.F.);",
                "#5=IFCMATERIALLAYER($,1.,.T.);",
                "#6=IFCMATERIALLAYERSET((#3,#4,#5),'Wall');",
                "#7=IFCMATERIALLAYERSETUSAGE(#6,$,.NEGATIVE.,-4.);",
                "#8=IFCWALL();#9=IFCWALL();#10=IFCMATERIALLAYERSET((#3),$);",
                "#11=IFCMATERIALLAYERSET((#4,#3),$);"
            ),
        );
        let index = part21::parse(&bytes).unwrap();
        let mut step = Step::start(&index, 100);
        step.scale = 1.;
        let library =
            json::Owned::from_bytes(br#"{"materials":[{"name":"BRICK","id":"custom"}]}"#).unwrap();
        let mut plan = json::Owned::empty_object();
        plan.edit().ensure_array(c"wallTypes");
        let a = step.item(7);
        let b = step.item(8);
        a.connect(Relation::Material, step.item(6));
        b.connect(Relation::Material, step.item(5));
        let first = read_assembly(&mut step, library.view(), plan.edit(), a);
        let second = read_assembly(&mut step, library.view(), plan.edit(), b);
        assert_eq!(first.usage.number(), 7);
        assert_eq!(first.kind, Some(0));
        assert_eq!(second.kind, first.kind);
        assert_eq!(second.width, 7.5);
        assert_eq!(step.vertices, 3);
        let types = plan.view().field(c"wallTypes");
        assert_eq!(types.count(), 1);
        let wall = types.at(0);
        assert_eq!(wall.num(c"main"), 1.);
        let layers = wall.field(c"layers");
        assert!(layers.at(0).is(c"material", c"custom"));
        assert!(layers.at(0).is(c"role", c"cladding"));
        assert!(layers.at(1).is(c"stud", c"2x6"));
        assert!(layers.at(2).is(c"role", c"air"));
        assert!(layers.at(2).is(c"name", c"Layer 3"));
        b.connect(Relation::Material, step.item(9));
        let single = read_assembly(&mut step, library.view(), plan.edit(), b);
        assert_eq!(single.width, 1.);
        assert_eq!(single.kind, None);
        b.connect(Relation::Material, step.item(10));
        let reversed = read_assembly(&mut step, library.view(), plan.edit(), b);
        assert_eq!(reversed.kind, Some(1));
        assert!(plan
            .view()
            .field(c"wallTypes")
            .at(1)
            .field(c"layers")
            .at(1)
            .is(c"role", c"standard"));
    }

    #[test]
    fn wall_layers_stop_at_the_assembly_and_total_vertex_limits() {
        for (count, used, expected) in [(128, 99872, Some(0)), (129, 0, None), (2, 99999, None)] {
            let refs = vec!["#1"; count].join(",");
            let bytes=file("",&format!("#1=IFCMATERIALLAYER($,1.,.F.);#2=IFCMATERIALLAYERSET(({refs}),$);#3=IFCWALL();"));
            let index = part21::parse(&bytes).unwrap();
            let mut s = Step::start(&index, 500);
            s.vertices = used;
            s.scale = 1.;
            let mut plan = json::Owned::empty_object();
            plan.edit().ensure_array(c"wallTypes");
            let wall = s.item(2);
            wall.connect(Relation::Material, s.item(1));
            let result = read_assembly(&mut s, PlanRef::empty(), plan.edit(), wall);
            assert_eq!(result.kind, expected);
            assert_eq!(
                plan.view().field(c"wallTypes").count(),
                i32::from(expected.is_some())
            );
            assert_eq!(s.vertices, if expected.is_some() { 100000 } else { used });
        }
    }

    #[test]
    fn exact_room_labels_take_priority_over_guesses_across_all_fields() {
        let library = json::Owned::from_bytes(
            br#"{"rooms":[{"id":"bedroom","label":"Bedroom"},{"id":"office","label":"Study"}]}"#,
        )
        .unwrap();
        let style = |a: &CStr, b: &CStr, c: &CStr| room_style(library.view(), [a, b, c]);
        assert_eq!(style(c"Guest bedroom", c"", c"STUDY"), Some(c"office"));
        assert_eq!(style(c"Bedroom", c"Study", c""), Some(c"bedroom"));
        assert_eq!(style(c"Garage", c"", c"Main BR"), Some(c"bedroom"));
        assert_eq!(style(c"Garage", c"Pool", c""), None);
    }

    #[test]
    fn shared_slab_holes_are_matched_only_on_the_same_floor_and_within_tolerance() {
        let bytes = file("", "#1=IFCSLAB();");
        let index = part21::parse(&bytes).unwrap();
        let s = Step::start(&index, 100);
        let mut plan = json::Owned::empty_object();
        let mut ring = [v(1., 1.), v(40., 1.), v(40., 40.)];
        let mut root = plan.edit();
        let mut hole = root.append_entity(c"slabs", Some(c"level1"));
        hole.set_flag(c"hole", true);
        hole.replace(c"pts", owned_ring(ring));
        assert!(duplicate_slab_cut(&s, plan.view(), c"level1", &ring));
        assert!(!duplicate_slab_cut(&s, plan.view(), c"level2", &ring));
        ring[2].x += 0.000001;
        assert!(duplicate_slab_cut(&s, plan.view(), c"level1", &ring));
        ring[2].x += 0.00001;
        assert!(!duplicate_slab_cut(&s, plan.view(), c"level1", &ring));
    }

    #[test]
    fn imported_plants_belong_to_the_site_and_unknown_objects_keep_their_label() {
        let bytes = file(
            "",
            concat!(
                "#1=IFCGEOGRAPHICELEMENT($,$,'Maple',$,$,$,$,'tree');",
                "#2=IFCFURNISHINGELEMENT($,$,'Desk',$,$,$,$,'unknown');"
            ),
        );
        let index = part21::parse(&bytes).unwrap();
        let s = Step::start(&index, 100);
        let mut plan = json::Owned::from_bytes(
            br#"{"levels":[{"id":"base","kind":"basement"},{"id":"main","kind":"floor"}]}"#,
        )
        .unwrap();
        let library = json::Owned::from_bytes(
            br#"{"items":{"tree":{"name":"Maple","category":"Plants / Trees"}}}"#,
        )
        .unwrap();
        let level = Floor {
            id: c"upper".to_owned(),
            elevation: 96.,
            ..Default::default()
        };
        let g = Geometry {
            f: IDENTITY,
            body: IDENTITY,
            points: vec![v(1., 1.), v(10., 1.), v(10., 10.), v(1., 10.)],
            height: 18.,
            ..Default::default()
        };
        for i in 0..2 {
            assert!(import_object(
                library.view(),
                plan.edit(),
                s.item(i),
                &g,
                &level
            ))
        }
        let objects = plan.view().field(c"objects");
        assert!(objects.at(0).is(c"catalogId", c"tree"));
        assert!(objects.at(0).is(c"levelId", c"main"));
        assert!(!objects.at(0).has(c"label"));
        assert_eq!(objects.at(0).num(c"elevation"), 0.);
        assert!(objects.at(1).is(c"catalogId", c"shape-box"));
        assert!(objects.at(1).is(c"levelId", c"upper"));
        assert!(objects.at(1).is(c"label", c"Desk"));
        assert_eq!(objects.at(1).num(c"elevation"), -96.);
    }

    #[test]
    fn matching_openings_respects_floor_direction_reach_and_first_equal_distance() {
        let rows = json::Owned::from_bytes(
            br#"[
           {"id":"upper","levelId":"b","a":{"x":0,"y":0},"b":{"x":100,"y":0}},
           {"id":"across","levelId":"a","a":{"x":50,"y":-20},"b":{"x":50,"y":20}},
           {"id":"first","levelId":"a","a":{"x":0,"y":1},"b":{"x":100,"y":1},"thickness":4},
           {"id":"second","levelId":"a","a":{"x":100,"y":-1},"b":{"x":0,"y":-1},"thickness":4}
        ]"#,
        )
        .unwrap();
        let center = v(50., 0.);
        let axis = Some(v(1., 0.));
        assert_eq!(
            nearest_wall(rows.view(), c"a", center, None).unwrap().id(),
            c"across"
        );
        assert_eq!(
            nearest_wall(rows.view(), c"a", center, axis).unwrap().id(),
            c"first"
        );
        assert_eq!(
            nearest_wall(rows.view(), c"a", v(50., -7.), axis)
                .unwrap()
                .id(),
            c"second"
        );
        assert!(nearest_wall(rows.view(), c"a", v(50., -7.001), axis).is_none());
        assert!(nearest_wall(rows.view(), c"c", center, None).is_none());
    }

    #[test]
    fn door_handing_uses_instance_then_style_and_flips_with_wall_direction() {
        let bytes = file(
            "",
            concat!(
                "#1=IFCDOOR($,$,$,$,$,$,$,$,84.,36.,$,.NOTDEFINED.);",
                "#2=IFCDOORSTYLE($,$,$,$,$,$,$,$,.SINGLE_SWING_RIGHT.);",
                "#3=IFCDOOR($,$,$,$,$,$,$,$,84.,36.,$,.SINGLE_SWING_LEFT.);"
            ),
        );
        let index = part21::parse(&bytes).unwrap();
        let s = Step::start(&index, 100);
        let mut row = json::Owned::empty_object();
        for i in [0, 2] {
            let door = s.item(i);
            door.connect(Relation::InstanceType, s.item(1));
            for dir in [1., -1.] {
                door_handing(&s, door, v(dir, 0.), row.edit());
                // IFC positive Y becomes negative Y in plan coordinates.
                assert_eq!(row.view().flag(c"swingRight"), dir > 0.);
                assert_eq!(row.view().flag(c"hingeAtB"), (dir > 0.) == (i == 0));
            }
        }
    }

    #[test]
    fn imported_floors_merge_nearby_levels_and_reuse_their_locations() {
        let bytes = file(
            "",
            concat!(
                "#1=IFCBUILDINGSTOREY('1',$,'Main',$,$,$,$,$,.ELEMENT.,0.);",
                "#2=IFCBUILDINGSTOREY('2',$,'Lower',$,$,$,$,$,.ELEMENT.,-120.);",
                "#3=IFCBUILDINGSTOREY('3',$,'Near',$,$,$,$,$,.ELEMENT.,4.);",
                "#4=IFCBUILDINGSTOREY('4',$,'Upper',$,$,$,$,$,.ELEMENT.,108.);",
                "#5=IFCWALL();"
            ),
        );
        let index = part21::parse(&bytes).unwrap();
        let mut s = Step::start(&index, 500);
        s.scale = 1.;
        let mut plan = json::Owned::empty_object();
        plan.edit().ensure_object(c"settings");
        let mut levels = storeys(&s, plan.edit()).unwrap();
        let wall = s.item(4);
        assert_eq!(levels.0.len(), 3);
        assert_eq!(levels.locate(wall, -10.), 0);
        assert_eq!(levels.locate(wall, 160.), 2);
        wall.connect(Relation::Level, s.item(2));
        assert_eq!(levels.locate(wall, -300.), 1);
        let row = plan.edit().into_field(c"levels");
        assert_eq!(row.view().at(0).text(c"kind"), c"basement");
        assert_eq!(row.view().at(1).text(c"name"), c"Main");
        assert_eq!(row.view().at(2).text(c"name"), c"Upper");
        levels.0[1].height = 100.;
        heights(plan.edit(), &mut levels.0);
        let rows = plan.view().field(c"levels");
        assert_eq!(rows.at(1).num(c"height"), 100.);
        assert_eq!(rows.at(2).num(c"floorThickness"), 8.);
        assert_eq!(rows.at(2).num(c"elevation"), 108.);
    }

    #[test]
    fn imported_floor_table_rejects_a_257th_storey_before_installation() {
        let rows = (1..=257)
            .map(|n| format!("#{n}=IFCBUILDINGSTOREY();"))
            .collect::<String>();
        let source = file("", &rows);
        let index = part21::parse(&source).unwrap();
        let step = Step::start(&index, 500);
        let mut plan = json::Owned::empty_object();
        assert!(storeys(&step, plan.edit()).is_none());
        assert!(!plan.view().has(c"levels"));
    }

    #[test]
    fn checked_placements_reject_cycles_and_preserve_frame_and_unit_scaling() {
        let source = file(
            "",
            concat!(
                "#1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);",
                "#2=IFCCARTESIANPOINT((254.,508.,762.));",
                "#3=IFCAXIS2PLACEMENT3D(#2,$,$);",
                "#4=IFCLOCALPLACEMENT($,#3);",
                "#5=IFCLOCALPLACEMENT(#4,#3);",
                "#6=IFCLOCALPLACEMENT(#6,#3);",
                "#7=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);",
                "#8=IFCCONVERSIONBASEDUNIT($,.PLANEANGLEUNIT.,'deg',$);",
                "#9=IFCCARTESIANTRANSFORMATIONOPERATOR3DNONUNIFORM($,$,#2,2.,$,3.,4.);"
            ),
        );
        let file = part21::parse(&source).unwrap();
        let mut step = Step::start(&file, 1000);
        let mut plan = json::Owned::empty_object();
        assert!(relationships(&mut step, plan.edit()));
        assert_eq!(step.units, "millimetres");
        assert_eq!(plan.view().text(c"units"), c"metric");
        assert_eq!(
            unit_factor(&step, step.item(7), true, 0),
            std::f64::consts::PI / 180.
        );
        let mut frame = IDENTITY;
        assert!(placement(&step, &mut frame, step.item(4), 0));
        assert!((frame.start.x - 20.).abs() < 1e-9 && (frame.start.y - 40.).abs() < 1e-9);
        assert!(!placement(&step, &mut frame, step.item(5), 0));
        assert!(mapping(&step, &mut frame, step.item(8)));
        assert_eq!([frame.x.x, frame.y.y, frame.z.z], [2., 3., 4.]);
        let limited = Step::start(&file, 2);
        assert!(!placement(&limited, &mut frame, limited.item(4), 0));
        assert!(limited.budget.exhausted());
    }

    #[test]
    fn token_views_and_links_are_confined_to_one_file() {
        let source = file("", "#1=IFCPROJECT(#2);#2=IFCWALL((42.,9.),$);");
        let first = part21::parse(&source).unwrap();
        let other = part21::parse(&source).unwrap();
        let step = Step::start(&first, 2);
        let project = step.item(0);
        let wall = link_to(&step, project, 0);
        assert_eq!(wall, step.item(1));
        assert_eq!(wall.number(), 2);
        assert_eq!(real(nth(arg(wall, 0), 1)), 9.);
        project.connect(Relation::Wall, wall);
        assert_eq!(project.link(Relation::Wall), wall);
        project.connect(Relation::Wall, Entity::at(&other, 1));
        assert!(project.link(Relation::Wall).is_null());
        assert!(step.item(-1).is_null());
        assert!(step.item(i32::MAX).is_null());
        assert!(association(&step, i32::MIN).set.is_null());
        assert!(association(&step, 1).set.is_null());
        let too_long = Token {
            start: 0,
            end: u32::MAX,
            span: 2,
        };
        assert!(too_long.text(&source).is_empty());
        assert!(Value::at(&source, &[too_long], 0).is_null());
        assert!(Value::at(&source, &first.values, usize::MAX).is_null());
        assert!(Token::new(0, usize::MAX, 1).is_none());
        assert_eq!(size_of::<Token>(), 12);
    }

    #[test]
    fn scan_items_comments_and_header() {
        let source = file(
            "FILE_DESCRIPTION(('a;b''c'),'2;1');file_name('n' , $);FILE_SCHEMA(('IFC4'));",
            "#20 = IfcWall ( 'it''s' , /* ; ' */ ( 1.5 , ( ) ) , IFCLABEL('x') ) ;\n\
             #3=(IFCUNIT()IFCNAMEDUNIT(*,'a;)'));\x0b# +7=IFCSITE();/**/",
        );
        let mut marked = b" \xef\xbb\xbf\r\n".to_vec();
        marked.extend(&source);
        for source in [source, marked] {
            let index = part21::parse(&source).unwrap();
            let items: Vec<(i32, String)> = index
                .items
                .iter()
                .map(|item| (item.ref_, show_at(&index, item.index as usize)))
                .collect();
            let wall = "('it''s',(1.5,()),IFCLABEL('x'))".to_string();
            assert_eq!(items, [(7, "()".to_string()), (20, wall)]);
            assert_eq!(show_at(&index, index.header.unwrap()), "('n',$)");
            assert_eq!(show_at(&index, index.schema.unwrap()), "(('IFC4'))");
        }
    }

    #[test]
    fn reject_malformed_files() {
        assert!(accepts("#1=A();"));
        for bad in [
            "",
            "#1=A()",
            "#1=A(;",
            "#1=A(1,);",
            "#1=A(1 2);",
            "#1=A('x);",
            "#1=A(/* x);",
            "#1 A();",
            "#0=A();",
            "#-1=A();",
            "#x=A();",
            "#2147483647=A();",
            "#99999999999999999999999=A();",
            "#1=A();#1=B();",
            "#1=A();#2=(B();",
            "#1=A();#2=(B())",
            "1=A();",
        ] {
            assert!(!accepts(bad), "{bad}");
        }
        for bad in ["", "ISO-10303-21;", "ISO-10303-21;HEADER;'", "\u{feff}"] {
            assert!(part21::parse(bad.as_bytes()).is_none(), "{bad}");
        }
        // Every shorter file must be refused without reading past its end.
        let source = file("FILE_NAME('n');", "#1=A('it''s',(1));");
        let end = source.len() - "END-ISO-10303-21;".len();
        assert!(part21::parse(&source[..end]).is_some());
        for len in 0..end {
            assert!(part21::parse(&source[..len]).is_none(), "{len}");
        }
    }

    #[test]
    fn limit_nesting() {
        let nested = |n| format!("#1=A{}1{};", "(".repeat(n), ")".repeat(n));
        assert!(accepts(&nested(48)));
        assert!(!accepts(&nested(49)));
        let combined = |n| format!("#1=A();#2={}{};", "(".repeat(n), ")".repeat(n));
        assert!(accepts(&combined(48)));
        assert!(!accepts(&combined(49)));
    }

    #[test]
    fn follow_references_within_budget() {
        let source = file("", "#30=C(#10,#99,#1x);#10=A((1,2),'b',IFCREAL(2.5));");
        let index = part21::parse(&source).unwrap();
        let mut state = Step::start(&index, 3);
        let s = &mut state;
        {
            assert_eq!(item_count(s), 2);
            let (a, c) = (item_at(s, 0), item_at(s, 1));
            assert!(isa(a, c"a"));
            assert_eq!(link_to(s, c, 0), a);
            assert!(link_to(s, c, 1).is_null());
            assert!(link_to(s, c, 2).is_null());
            assert!(s.budget.exhausted());
            assert!(link_to(s, c, 0).is_null());
            assert!(
                arg(c, 3).is_null() && arg(c, -1).is_null() && arg(Entity::default(), 0).is_null()
            );
            assert_eq!(real(nth(arg(a, 0), 1)), 2.0);
            assert_eq!(real(arg(a, 2)), 2.5);
            assert!(eq(arg(a, 1), c"'B'"));
            assert!(!eq(Value::default(), c""));
            let mut name = [1; 1024];
            label(arg(a, 1), &mut name);
            assert_eq!(name[..3], [98, 0, 0]);
            assert_eq!(name[1023], 0);
            assert!(s.header(false).is_null());
        }
    }

    #[test]
    fn read_numbers() {
        for (text, x) in [
            ("1.", 1.0),
            ("-.5", -0.5),
            ("+2.E-3", 0.002),
            ("1.e+12", 1e12),
            ("1000000000001.", 0.0),
            ("1e999", 0.0),
            ("1.E", 0.0),
            ("", 0.0),
            ("$", 0.0),
            (".T.", 0.0),
            ("inf", 0.0),
            ("nan", 0.0),
        ] {
            assert_eq!(part21::real(text.as_bytes()), x, "{text}");
        }
        assert_eq!(part21::reference(b"2147483646"), Some(2147483646));
        for bad in [&b"0"[..], b"2147483647", b"+1", b"1a", b""] {
            assert_eq!(part21::reference(bad), None);
        }
    }

    #[test]
    fn decode_labels() {
        for (text, label) in [
            (r"'plain'", "plain"),
            (r"'it''s a \\'", r"it's a \"),
            (r"'\X\E9\S\i\PA\!'", "\u{e9}\u{e9}!"),
            (r"'\X2\00e920AC\X0\.'", "\u{e9}\u{20ac}."),
            (r"'\X2\D83CDFE0\X0\'", "\u{1f3e0}"),
            (r"'\X4\0001F3E0\X0\'", "\u{1f3e0}"),
            (r"'a\X2\DC000062\X0\c'", "abc"),
            (r"'a\X\00b'", "a"),
            (r"'a\X2\00zz\X0\b'", "a"),
            (r"'a\X4\01000000\X0\b'", "a"),
            (r"'a\X2\0062'", "ab"),
            (r"'a\X2\0062\X0'", "ab"),
            (r"'\Q\'", r"\Q\"),
            ("'\u{e9}'", "\u{e9}"),
            ("'", ""),
            ("''", ""),
            ("$", ""),
        ] {
            assert_eq!(label_of(text.as_bytes()), label, "{text}");
        }
        assert_eq!(label_of(b"'\xe9t\xe9'"), "");
        assert_eq!(label_of(b"'\xe9\\X\\zz'"), "");
        assert_eq!(label_of(br"'a\X2\DC00zzzz\X0\'"), "a");
        let long = format!("'{}'", "a".repeat(2000));
        assert_eq!(label_of(long.as_bytes()).len(), 1018);
        let long = format!(r"'{}\X2\D83CDFE0\X0\'", "a".repeat(1017));
        assert_eq!(label_of(long.as_bytes()).len(), 1021);
    }

    #[test]
    fn read_only_complete_text() {
        let path = std::env::temp_dir().join(format!("ifc-source-{}", std::process::id()));
        assert!(read_source(&path).is_none());
        for (bytes, good) in [(&b"abc"[..], true), (b"", false), (b"a\0c", false)] {
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(read_source(&path).as_deref(), good.then_some(bytes));
        }
        std::fs::remove_file(&path).unwrap();
    }
}
