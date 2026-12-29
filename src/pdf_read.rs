//! Read page sizes and markups from a PDF without changing it. The input is
//! untrusted, so every size, count, depth and decoded byte has a limit.
//! Page contents, fonts, scripts and attachments are never decoded.
#![forbid(unsafe_code)]
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub(crate) const FILE_LIMIT: usize = 64 * 1024 * 1024;
const OBJECT_LIMIT: usize = 1_000_000;
const NODE_LIMIT: usize = 4_000_000;
const DEPTH_LIMIT: usize = 48;
const SECTION_LIMIT: usize = 1024;
const STREAM_LIMIT: usize = 32 * 1024 * 1024;
const DECODED_LIMIT: usize = 128 * 1024 * 1024;
const PAGE_LIMIT: usize = 2000;
const NOTE_LIMIT: usize = 50_000;
pub(crate) const MARK_LIMIT: usize = 4000;
const RAW_POINTS: usize = 400_000;
pub(crate) const MARK_POINTS: usize = 1500;
/// Largest shift, in points of 1/72 inch, when dropping points of a stroke.
const TOLERANCE: f64 = 0.35;

pub(crate) type Point = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Line,
    Ink,
    Callout,
    Square,
    Circle,
    Polygon,
    PolyLine,
    Note,
    Highlight,
    Stamp,
}

impl Kind {
    pub(crate) const ALL: [(Kind, &'static str, &'static str); 10] = [
        (Kind::Line, "line", "Line"),
        (Kind::Ink, "ink", "Ink"),
        (Kind::Callout, "text", "Text"),
        (Kind::Square, "square", "Rectangle"),
        (Kind::Circle, "circle", "Circle"),
        (Kind::Polygon, "polygon", "Polygon"),
        (Kind::PolyLine, "polyline", "Polyline"),
        (Kind::Note, "note", "Note"),
        (Kind::Highlight, "highlight", "Highlight"),
        (Kind::Stamp, "stamp", "Stamp"),
    ];
    pub(crate) fn key(self) -> &'static str {
        Self::ALL.iter().find(|k| k.0 == self).map_or("", |k| k.1)
    }
    pub(crate) fn label(self) -> &'static str {
        Self::ALL.iter().find(|k| k.0 == self).map_or("", |k| k.2)
    }
    pub(crate) fn parse(key: &str) -> Option<Self> {
        Self::ALL.iter().find(|k| k.1 == key).map(|k| k.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Reply {
    pub(crate) author: String,
    pub(crate) date: String,
    pub(crate) text: String,
}

/// Points use the page as shown on screen, after cropping and rotation.
/// They start at the top left, with 72 units to the inch.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Markup {
    pub(crate) page: usize,
    pub(crate) kind: Kind,
    pub(crate) name: String,
    pub(crate) author: String,
    pub(crate) text: String,
    pub(crate) date: String,
    /// 0xRRGGBB
    pub(crate) color: u32,
    pub(crate) width: f64,
    pub(crate) opacity: f64,
    pub(crate) dashed: bool,
    pub(crate) font: f64,
    /// 0 plain, 1 arrow, 2 another mark
    pub(crate) ends: [u8; 2],
    /// Two corners for shapes, text and stamps.
    pub(crate) area: Option<[Point; 2]>,
    pub(crate) strokes: Vec<Vec<Point>>,
    pub(crate) replies: Vec<Reply>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Page {
    pub(crate) w: f64,
    pub(crate) h: f64,
    /// A page label or bookmark, if the file has one.
    pub(crate) name: String,
}

#[derive(Debug, Default)]
pub(crate) struct Document {
    pub(crate) pages: Vec<Page>,
    pub(crate) marks: Vec<Markup>,
    /// Damaged or unsupported markups that could not be used.
    pub(crate) skipped: usize,
    /// Text boxes that AutoCAD adds for its own fonts. Nobody drew these.
    pub(crate) generated: usize,
    /// The file list was damaged and had to be rebuilt.
    pub(crate) repaired: bool,
    /// More markups than can be stored.
    pub(crate) limited: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadError {
    NotPdf,
    TooLarge,
    Encrypted,
    Damaged,
}

impl ReadError {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::NotPdf => "This is not a PDF file.",
            Self::TooLarge => "This PDF is too large or complex. Use a file up to 64 MB with up to 2,000 pages.",
            Self::Encrypted => "This PDF is password protected or encrypted. Save an unprotected copy, then import that file.",
            Self::Damaged => "This PDF is damaged and its pages could not be read.",
        }
    }
}

type Dict = Vec<(Vec<u8>, Obj)>;

#[derive(Clone, Debug, PartialEq)]
enum Obj {
    Null,
    Bool(bool),
    Num(f64),
    Str(Vec<u8>),
    Name(Vec<u8>),
    Arr(Vec<Obj>),
    Dict(Dict),
    Ref(u32),
    /// The dictionary, then the start of the raw data in the file.
    Stream(Dict, usize),
}

static NULL: Obj = Obj::Null;

impl Obj {
    fn dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(d) | Obj::Stream(d, _) => Some(d),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> &Obj {
        self.dict().map_or(&NULL, |d| find(d, key))
    }
    fn num(&self) -> Option<f64> {
        match self {
            Obj::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
    fn int(&self) -> Option<usize> {
        let n = self.num()?;
        (n >= 0. && n <= u32::MAX as f64 && n.fract() == 0.).then_some(n as usize)
    }
    fn is(&self, name: &str) -> bool {
        matches!(self, Obj::Name(n) if n == name.as_bytes())
    }
}

fn find<'a>(dict: &'a Dict, key: &str) -> &'a Obj {
    dict.iter()
        .find(|(k, _)| k == key.as_bytes())
        .map_or(&NULL, |(_, v)| v)
}

fn space(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}
fn delimiter(b: u8) -> bool {
    matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

struct Lexer<'a> {
    data: &'a [u8],
    at: usize,
    /// Values left before the file counts as too complex.
    budget: usize,
}

impl<'a> Lexer<'a> {
    fn new(data: &'a [u8], at: usize, budget: usize) -> Self {
        Self { data, at, budget }
    }
    fn peek(&self) -> Option<u8> {
        self.data.get(self.at).copied()
    }
    fn skip(&mut self) {
        while let Some(b) = self.peek() {
            if space(b) {
                self.at += 1;
            } else if b == b'%' {
                while self.peek().is_some_and(|b| b != 10 && b != 13) {
                    self.at += 1;
                }
            } else {
                break;
            }
        }
    }
    fn word(&mut self) -> &'a [u8] {
        self.skip();
        let start = self.at;
        while self.peek().is_some_and(|b| !space(b) && !delimiter(b)) {
            self.at += 1;
        }
        &self.data[start..self.at]
    }
    fn eat(&mut self, word: &[u8]) -> bool {
        self.skip();
        let found = self.data[self.at..].starts_with(word);
        if found {
            self.at += word.len();
        }
        found
    }
    /// An unsigned whole number without a sign or decimal point.
    fn whole(&mut self) -> Option<u64> {
        let word = self.word();
        (!word.is_empty() && word.len() <= 12 && word.iter().all(u8::is_ascii_digit))
            .then(|| word.iter().fold(0, |n, b| n * 10 + u64::from(b - b'0')))
    }

    fn string(&mut self) -> Option<Obj> {
        self.at += 1;
        let mut out = vec![];
        let mut depth = 1;
        loop {
            let b = self.peek()?;
            self.at += 1;
            match b {
                b'(' => {
                    depth += 1;
                    out.push(b);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(Obj::Str(out));
                    }
                    out.push(b);
                }
                b'\\' => {
                    let e = self.peek()?;
                    self.at += 1;
                    match e {
                        b'n' => out.push(10),
                        b'r' => out.push(13),
                        b't' => out.push(9),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut n = u32::from(e - b'0');
                            for _ in 0..2 {
                                let Some(d @ b'0'..=b'7') = self.peek() else {
                                    break;
                                };
                                n = n * 8 + u32::from(d - b'0');
                                self.at += 1;
                            }
                            out.push(n as u8);
                        }
                        13 => {
                            if self.peek() == Some(10) {
                                self.at += 1;
                            }
                        }
                        10 => {}
                        _ => out.push(e),
                    }
                }
                _ => out.push(b),
            }
        }
    }

    fn hex(&mut self) -> Option<Obj> {
        self.at += 1;
        let mut out = vec![];
        let mut high = None;
        loop {
            let b = self.peek()?;
            self.at += 1;
            if b == b'>' {
                if let Some(h) = high {
                    out.push(h << 4);
                }
                return Some(Obj::Str(out));
            }
            let Some(n) = char::from(b).to_digit(16) else {
                if space(b) {
                    continue;
                }
                return None;
            };
            match high.take() {
                Some(h) => out.push(h << 4 | n as u8),
                None => high = Some(n as u8),
            }
        }
    }

    fn name(&mut self) -> Vec<u8> {
        self.at += 1;
        let mut out = vec![];
        while let Some(b) = self.peek().filter(|&b| !space(b) && !delimiter(b)) {
            self.at += 1;
            let digit = |i: usize| char::from(*self.data.get(i)?).to_digit(16);
            if let (b'#', Some(a), Some(c)) = (b, digit(self.at), digit(self.at + 1)) {
                out.push((a * 16 + c) as u8);
                self.at += 2;
            } else {
                out.push(b);
            }
        }
        out
    }

    fn value(&mut self, depth: usize) -> Option<Obj> {
        if depth > DEPTH_LIMIT {
            return None;
        }
        self.budget = self.budget.checked_sub(1)?;
        self.skip();
        match self.peek()? {
            b'(' => self.string(),
            b'/' => Some(Obj::Name(self.name())),
            b'<' if self.data.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                let mut dict = vec![];
                loop {
                    self.skip();
                    if self.eat(b">>") {
                        return Some(Obj::Dict(dict));
                    }
                    if self.peek()? != b'/' {
                        return None;
                    }
                    let key = self.name();
                    dict.push((key, self.value(depth + 1)?));
                }
            }
            b'<' => self.hex(),
            b'[' => {
                self.at += 1;
                let mut items = vec![];
                loop {
                    self.skip();
                    if self.peek()? == b']' {
                        self.at += 1;
                        return Some(Obj::Arr(items));
                    }
                    items.push(self.value(depth + 1)?);
                }
            }
            b'0'..=b'9' | b'+' | b'-' | b'.' => {
                let word = self.word();
                // Two whole numbers and an R name another object.
                if word.len() <= 10 && word.iter().all(u8::is_ascii_digit) {
                    let after = self.at;
                    if self.whole().is_some() {
                        self.skip();
                        if self.peek() == Some(b'R')
                            && self
                                .data
                                .get(self.at + 1)
                                .is_none_or(|&b| space(b) || delimiter(b))
                        {
                            self.at += 1;
                            let n = std::str::from_utf8(word).ok()?.parse::<u32>();
                            return Some(n.map_or(Obj::Null, Obj::Ref));
                        }
                    }
                    self.at = after;
                }
                Some(Obj::Num(number(word)))
            }
            _ => match self.word() {
                b"true" => Some(Obj::Bool(true)),
                b"false" => Some(Obj::Bool(false)),
                b"null" => Some(Obj::Null),
                _ => None,
            },
        }
    }
}

/// Damaged numbers read as zero, as most viewers do.
fn number(word: &[u8]) -> f64 {
    let text = std::str::from_utf8(word).unwrap_or("");
    if text.len() > 40 || text.contains(['e', 'E', 'n', 'N', 'i', 'I']) {
        return 0.;
    }
    text.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.)
}

// Deflate

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    hold: u32,
    count: u32,
}

impl Bits<'_> {
    fn take(&mut self, n: u32) -> Option<u32> {
        while self.count < n {
            self.hold |= u32::from(*self.data.get(self.at)?) << self.count;
            self.at += 1;
            self.count += 8;
        }
        let value = self.hold & ((1 << n) - 1);
        self.hold >>= n;
        self.count -= n;
        Some(value)
    }
}

struct Codes {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Codes {
    fn new(lengths: &[u8]) -> Option<Self> {
        let mut counts = [0u16; 16];
        for &n in lengths {
            counts[usize::from(n)] += 1;
        }
        counts[0] = 0;
        let mut left = 1i32;
        for &n in &counts[1..] {
            left = left * 2 - i32::from(n);
            if left < 0 {
                return None;
            }
        }
        let mut offsets = [0usize; 16];
        for i in 1..15 {
            offsets[i + 1] = offsets[i] + usize::from(counts[i]);
        }
        let mut symbols = vec![0; lengths.len()];
        for (symbol, &n) in lengths.iter().enumerate().filter(|(_, n)| **n > 0) {
            let slot = &mut offsets[usize::from(n)];
            symbols[*slot] = symbol as u16;
            *slot += 1;
        }
        Some(Self { counts, symbols })
    }
    fn read(&self, bits: &mut Bits<'_>) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for &count in &self.counts[1..] {
            code |= bits.take(1)? as i32;
            let count = i32::from(count);
            if code - count < first {
                return self.symbols.get((index + code - first) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

fn inflate_blocks(data: &[u8], limit: usize, out: &mut Vec<u8>) -> Option<()> {
    const BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const FAR: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let mut bits = Bits {
        data,
        at: 0,
        hold: 0,
        count: 0,
    };
    loop {
        let last = bits.take(1)? == 1;
        let (codes, distances) = match bits.take(2)? {
            0 => {
                bits.hold = 0;
                bits.count = 0;
                let head = data.get(bits.at..bits.at + 4)?;
                let n = usize::from(u16::from_le_bytes([head[0], head[1]]));
                if n != usize::from(!u16::from_le_bytes([head[2], head[3]])) {
                    return None;
                }
                bits.at += 4;
                let block = data.get(bits.at..bits.at + n)?;
                if out.len() + n > limit {
                    return None;
                }
                out.extend_from_slice(block);
                bits.at += n;
                if last {
                    return Some(());
                }
                continue;
            }
            1 => {
                let mut lengths = [8u8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                (Codes::new(&lengths)?, Codes::new(&[5; 30])?)
            }
            2 => {
                let literals = bits.take(5)? as usize + 257;
                let distances = bits.take(5)? as usize + 1;
                let count = bits.take(4)? as usize + 4;
                let mut lengths = [0u8; 320];
                for &i in &ORDER[..count] {
                    lengths[i] = bits.take(3)? as u8;
                }
                let codes = Codes::new(&lengths[..19])?;
                let mut lengths = [0u8; 320];
                let mut i = 0;
                while i < literals + distances {
                    let symbol = codes.read(&mut bits)?;
                    let (value, n) = match symbol {
                        0..=15 => (symbol as u8, 1),
                        16 => (
                            *lengths.get(i.checked_sub(1)?)?,
                            3 + bits.take(2)? as usize,
                        ),
                        17 => (0, 3 + bits.take(3)? as usize),
                        _ => (0, 11 + bits.take(7)? as usize),
                    };
                    if i + n > literals + distances {
                        return None;
                    }
                    lengths[i..i + n].fill(value);
                    i += n;
                }
                (
                    Codes::new(&lengths[..literals])?,
                    Codes::new(&lengths[literals..literals + distances])?,
                )
            }
            _ => return None,
        };
        loop {
            let symbol = usize::from(codes.read(&mut bits)?);
            if symbol < 256 {
                if out.len() >= limit {
                    return None;
                }
                out.push(symbol as u8);
            } else if symbol == 256 {
                break;
            } else {
                let i = symbol - 257;
                let n = usize::from(*BASE.get(i)?) + bits.take(u32::from(EXTRA[i]))? as usize;
                let i = usize::from(distances.read(&mut bits)?);
                let extra = (i as u32 / 2).saturating_sub(1);
                let back = usize::from(*FAR.get(i)?) + bits.take(extra)? as usize;
                if out.len() + n > limit {
                    return None;
                }
                let from = out.len().checked_sub(back)?;
                for k in from..from + n {
                    out.push(out[k]);
                }
            }
        }
        if last {
            return Some(());
        }
    }
}

/// Keep what could be decoded from a truncated stream. The caller checks
/// each value that it reads from the result.
pub(crate) fn inflate(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let wrapped = data.len() >= 2
        && data[0] & 15 == 8
        && (u32::from(data[0]) * 256 + u32::from(data[1])) % 31 == 0;
    let mut out = vec![];
    let done = inflate_blocks(&data[if wrapped { 2 } else { 0 }..], limit, &mut out);
    (done.is_some() || !out.is_empty()).then_some(out)
}

fn unpredict(data: Vec<u8>, params: &Obj) -> Option<Vec<u8>> {
    let field = |key, fallback| params.get(key).int().unwrap_or(fallback);
    let predictor = field("Predictor", 1);
    if predictor <= 1 {
        return Some(data);
    }
    let (colors, depth, columns) = (
        field("Colors", 1),
        field("BitsPerComponent", 8),
        field("Columns", 1),
    );
    if !(1..=32).contains(&colors)
        || !matches!(depth, 1 | 2 | 4 | 8 | 16)
        || !(1..=1_000_000).contains(&columns)
    {
        return None;
    }
    let step = (colors * depth).div_ceil(8);
    let width = (colors * depth * columns).div_ceil(8);
    if predictor == 2 {
        if depth != 8 {
            return None;
        }
        let mut data = data;
        for row in data.chunks_mut(width) {
            for i in step..row.len() {
                row[i] = row[i].wrapping_add(row[i - step]);
            }
        }
        return Some(data);
    }
    let mut out: Vec<u8> = Vec::with_capacity(data.len());
    let mut above = vec![0u8; width];
    for row in data.chunks(width + 1) {
        let (&filter, source) = row.split_first()?;
        let mut line = vec![0u8; width];
        for (i, &b) in source.iter().enumerate() {
            let left = if i >= step { line[i - step] } else { 0 };
            let corner = if i >= step { above[i - step] } else { 0 };
            let up = above[i];
            line[i] = b.wrapping_add(match filter {
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => {
                    let (a, b, c) = (i32::from(left), i32::from(up), i32::from(corner));
                    let p = a + b - c;
                    let (x, y, z) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    if x <= y && x <= z {
                        left
                    } else if y <= z {
                        up
                    } else {
                        corner
                    }
                }
                _ => 0,
            });
        }
        out.extend_from_slice(&line[..source.len()]);
        above = line;
    }
    Some(out)
}

// Objects

#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Free,
    At(usize),
    In(u32, usize),
}

struct Packed {
    data: Vec<u8>,
    offsets: Vec<(u32, usize)>,
}

struct Reader<'a> {
    data: &'a [u8],
    entries: HashMap<u32, Entry>,
    trailer: Dict,
    cache: HashMap<u32, Rc<Obj>>,
    packed: HashMap<u32, Option<Rc<Packed>>>,
    loading: HashSet<u32>,
    nodes: usize,
    decoded: usize,
    /// An offset did not lead to its object.
    broken: bool,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            entries: HashMap::new(),
            trailer: vec![],
            cache: HashMap::new(),
            packed: HashMap::new(),
            loading: HashSet::new(),
            nodes: NODE_LIMIT,
            decoded: 0,
            broken: false,
        }
    }

    fn parse(&mut self, at: usize) -> (Option<Obj>, usize) {
        let mut lexer = Lexer::new(self.data, at.min(self.data.len()), self.nodes);
        let value = lexer.value(0);
        self.nodes = lexer.budget;
        (value, lexer.at)
    }

    /// Parse one numbered object at an offset in the file.
    fn object_at(&mut self, at: usize, expected: Option<u32>) -> Option<(u32, Obj)> {
        let mut lexer = Lexer::new(self.data, at, 0);
        if at >= self.data.len() {
            return None;
        }
        let id = u32::try_from(lexer.whole()?).ok()?;
        lexer.whole()?;
        if !lexer.eat(b"obj") || expected.is_some_and(|n| n != id) {
            return None;
        }
        let (value, end) = self.parse(lexer.at);
        let value = value?;
        let mut lexer = Lexer::new(self.data, end, 0);
        if let Obj::Dict(dict) = value {
            if lexer.eat(b"stream") {
                let mut start = lexer.at;
                if self.data.get(start) == Some(&13) {
                    start += 1;
                }
                if self.data.get(start) == Some(&10) {
                    start += 1;
                }
                return Some((id, Obj::Stream(dict, start)));
            }
            return Some((id, Obj::Dict(dict)));
        }
        Some((id, value))
    }

    fn load(&mut self, id: u32) -> Rc<Obj> {
        if let Some(value) = self.cache.get(&id) {
            return value.clone();
        }
        // A reference to an object that is still being read is a cycle.
        if self.loading.len() >= DEPTH_LIMIT || !self.loading.insert(id) {
            return Rc::new(Obj::Null);
        }
        let value = match self.entries.get(&id).copied() {
            Some(Entry::At(at)) => {
                let found = self.object_at(at, Some(id));
                self.broken |= found.is_none();
                found.map(|(_, value)| value)
            }
            Some(Entry::In(stream, _)) => self.from_packed(stream, id),
            _ => None,
        };
        self.loading.remove(&id);
        let value = Rc::new(value.unwrap_or(Obj::Null));
        self.cache.insert(id, value.clone());
        value
    }

    fn from_packed(&mut self, stream: u32, id: u32) -> Option<Obj> {
        let packed = match self.packed.get(&stream) {
            Some(packed) => packed.clone(),
            None => {
                let packed = self.unpack(stream).map(Rc::new);
                self.broken |= packed.is_none();
                self.packed.insert(stream, packed.clone());
                packed
            }
        }?;
        let at = packed.offsets.iter().find(|(n, _)| *n == id)?.1;
        let mut lexer = Lexer::new(&packed.data, at.min(packed.data.len()), self.nodes);
        let value = lexer.value(0);
        self.nodes = lexer.budget;
        value
    }

    fn unpack(&mut self, stream: u32) -> Option<Packed> {
        // Object streams cannot be stored inside other object streams.
        let Some(Entry::At(at)) = self.entries.get(&stream).copied() else {
            return None;
        };
        let (_, value) = self.object_at(at, Some(stream))?;
        let Obj::Stream(dict, _) = &value else {
            return None;
        };
        let (n, first) = (find(dict, "N").clone(), find(dict, "First").clone());
        let (n, first) = (self.resolve(&n).int()?, self.resolve(&first).int()?);
        if n > OBJECT_LIMIT {
            return None;
        }
        let data = self.decode(&value)?;
        let mut lexer = Lexer::new(&data, 0, 0);
        let mut offsets = vec![];
        for _ in 0..n {
            let (Some(id), Some(at)) = (lexer.whole(), lexer.whole()) else {
                break;
            };
            offsets.push((u32::try_from(id).ok()?, first.checked_add(at as usize)?));
        }
        Some(Packed { data, offsets })
    }

    fn resolve(&mut self, value: &Obj) -> Rc<Obj> {
        let mut value = Rc::new(value.clone());
        for _ in 0..16 {
            let Obj::Ref(id) = *value else {
                return value;
            };
            value = self.load(id);
        }
        Rc::new(Obj::Null)
    }

    fn field(&mut self, owner: &Obj, key: &str) -> Rc<Obj> {
        match owner.get(key) {
            Obj::Ref(id) => {
                let id = Obj::Ref(*id);
                self.resolve(&id)
            }
            value => Rc::new(value.clone()),
        }
    }

    /// Numbers from an array whose members may be references.
    fn numbers(&mut self, value: &Obj, limit: usize) -> Vec<f64> {
        let Obj::Arr(items) = value else {
            return vec![];
        };
        items
            .iter()
            .take(limit)
            .map(|item| match item {
                Obj::Ref(_) => self.resolve(item).num().unwrap_or(f64::NAN),
                _ => item.num().unwrap_or(f64::NAN),
            })
            .collect()
    }

    fn raw(&mut self, dict: &Dict, start: usize) -> Option<&'a [u8]> {
        let data = self.data;
        let rest = data.get(start..)?;
        let length = find(dict, "Length").clone();
        if let Some(n) = self.resolve(&length).int() {
            if let Some(end) = start.checked_add(n).filter(|&end| end <= data.len()) {
                if Lexer::new(data, end, 0).eat(b"endstream") {
                    return Some(&data[start..end]);
                }
            }
        }
        Some(&rest[..position(rest, b"endstream").unwrap_or(rest.len())])
    }

    fn decode(&mut self, stream: &Obj) -> Option<Vec<u8>> {
        let Obj::Stream(dict, start) = stream else {
            return None;
        };
        let raw = self.raw(dict, *start)?;
        let filters = self.field(stream, "Filter");
        let params = self.field(stream, "DecodeParms");
        let list = |value: &Obj| match value {
            Obj::Arr(items) => items.clone(),
            Obj::Null => vec![],
            other => vec![other.clone()],
        };
        let (filters, params) = (list(&filters), list(&params));
        if filters.len() > 4 {
            return None;
        }
        let mut data: Option<Vec<u8>> = None;
        for (i, filter) in filters.iter().enumerate() {
            let filter = self.resolve(filter);
            let options = self.resolve(params.get(i).unwrap_or(&NULL));
            let input = data.as_deref().unwrap_or(raw);
            let next = if filter.is("FlateDecode") || filter.is("Fl") {
                let left = STREAM_LIMIT.min(DECODED_LIMIT.saturating_sub(self.decoded));
                unpredict(inflate(input, left)?, &options)?
            } else if filter.is("ASCIIHexDecode") || filter.is("AHx") {
                let mut text = Vec::with_capacity(input.len() + 2);
                text.push(b'<');
                text.extend_from_slice(input);
                text.push(b'>');
                let Obj::Str(bytes) = Lexer::new(&text, 0, 1).hex()? else {
                    return None;
                };
                bytes
            } else {
                return None;
            };
            self.decoded = self.decoded.saturating_add(next.len());
            if self.decoded > DECODED_LIMIT {
                return None;
            }
            data = Some(next);
        }
        Some(data.unwrap_or_else(|| raw.to_vec()))
    }

    fn insert(&mut self, id: u64, entry: Entry) -> Option<()> {
        let id = u32::try_from(id).ok()?;
        // The newest section is read first, so its entries stay.
        self.entries.entry(id).or_insert(entry);
        (self.entries.len() <= OBJECT_LIMIT).then_some(())
    }

    /// Follow the cross-reference sections from the newest to the oldest.
    fn sections(&mut self) -> Option<()> {
        let tail = self.data.len().saturating_sub(4096);
        let mark = last_position(&self.data[tail..], b"startxref")? + tail;
        let mut next = Lexer::new(self.data, mark + 9, 0).whole().map(|n| n as usize);
        let mut seen = HashSet::new();
        while let Some(at) = next {
            if at >= self.data.len() || seen.len() >= SECTION_LIMIT {
                return None;
            }
            if !seen.insert(at) {
                break;
            }
            let mut lexer = Lexer::new(self.data, at, 0);
            let dict = if lexer.eat(b"xref") {
                self.table(lexer.at)?
            } else {
                self.xref_stream(at)?
            };
            // Hybrid files list their packed objects in a second place.
            if let Some(extra) = find(&dict, "XRefStm").int() {
                if seen.insert(extra) {
                    self.xref_stream(extra);
                }
            }
            next = find(&dict, "Prev").int();
            for (key, value) in dict {
                if !self.trailer.iter().any(|(k, _)| *k == key) {
                    self.trailer.push((key, value));
                }
            }
        }
        Some(())
    }

    fn table(&mut self, at: usize) -> Option<Dict> {
        let mut lexer = Lexer::new(self.data, at, 0);
        loop {
            if lexer.eat(b"trailer") {
                let (Some(Obj::Dict(dict)), _) = self.parse(lexer.at) else {
                    return None;
                };
                return Some(dict);
            }
            let first = lexer.whole()?;
            let count = lexer.whole()?;
            if count > OBJECT_LIMIT as u64 {
                return None;
            }
            for i in 0..count {
                let at = lexer.whole()?;
                lexer.whole()?;
                let entry = match lexer.word() {
                    b"n" => Entry::At(at as usize),
                    b"f" => Entry::Free,
                    _ => return None,
                };
                self.insert(first + i, entry)?;
            }
        }
    }

    fn xref_stream(&mut self, at: usize) -> Option<Dict> {
        let (_, value) = self.object_at(at, None)?;
        if !value.get("Type").is("XRef") {
            return None;
        }
        self.read_xref_stream(&value)?;
        let Obj::Stream(dict, _) = value else {
            return None;
        };
        Some(dict)
    }

    fn read_xref_stream(&mut self, value: &Obj) -> Option<()> {
        let widths = self.numbers(value.get("W"), 3);
        if widths.len() != 3 || widths.iter().any(|w| !(0. ..=8.).contains(w)) {
            return None;
        }
        let widths = [0, 1, 2].map(|i| widths[i] as usize);
        let size = widths.iter().sum::<usize>();
        if size == 0 {
            return None;
        }
        let index = match value.get("Index") {
            Obj::Arr(items) => items.iter().filter_map(Obj::int).collect(),
            _ => vec![0, value.get("Size").int()?],
        };
        let data = self.decode(value)?;
        let mut rows = data.chunks_exact(size);
        for range in index.chunks_exact(2) {
            for i in 0..range[1] {
                let Some(row) = rows.next() else {
                    return Some(());
                };
                let mut at = 0;
                let mut take = |width: usize, fallback| {
                    let bytes = &row[at..at + width];
                    at += width;
                    if width == 0 {
                        fallback
                    } else {
                        bytes.iter().fold(0u64, |n, &b| n << 8 | u64::from(b))
                    }
                };
                let (kind, a, b) = (take(widths[0], 1), take(widths[1], 0), take(widths[2], 0));
                let entry = match kind {
                    0 => Entry::Free,
                    1 => Entry::At(usize::try_from(a).ok()?),
                    2 => Entry::In(u32::try_from(a).ok()?, b as usize),
                    _ => continue,
                };
                self.insert((range[0] + i) as u64, entry)?;
            }
        }
        Some(())
    }

    /// Find every object by reading through the file. The last copy of an
    /// object is the current one.
    fn rebuild(&mut self) -> Option<()> {
        let data = self.data;
        let nodes = self.nodes;
        *self = Self::new(data);
        self.nodes = nodes;
        let mut streams = vec![];
        let mut at = 0;
        while let Some(i) = position(&data[at..], b"obj") {
            let word = at + i;
            at = word + 3;
            if word >= 3 && &data[word - 3..word] == b"end" {
                continue;
            }
            // Walk back over the generation and the object number.
            let mut p = word;
            let mut back = |digits: bool| {
                let end = p;
                while p > 0
                    && end - p < 12
                    && if digits {
                        data[p - 1].is_ascii_digit()
                    } else {
                        space(data[p - 1])
                    }
                {
                    p -= 1;
                }
                end > p
            };
            back(false);
            if !back(true) || !back(false) || !back(true) {
                continue;
            }
            let start = p;
            let Some(id) = Lexer::new(data, start, 0)
                .whole()
                .and_then(|n| u32::try_from(n).ok())
            else {
                continue;
            };
            self.entries.insert(id, Entry::At(start));
            if self.entries.len() > OBJECT_LIMIT {
                return None;
            }
            // Only a short look at each object, to find the packed ones.
            let head = &data[at..data.len().min(at + 400)];
            if position(head, b"/ObjStm").is_some() || position(head, b"/XRef").is_some() {
                streams.push((id, start));
            }
        }
        let mut at = 0;
        while let Some(i) = position(&data[at..], b"trailer") {
            at += i + 7;
            if let (Some(Obj::Dict(dict)), _) = self.parse(at) {
                for (key, value) in dict {
                    self.trailer.retain(|(k, _)| *k != key);
                    self.trailer.push((key, value));
                }
            }
        }
        let direct: HashSet<u32> = self.entries.keys().copied().collect();
        for (id, start) in streams.into_iter().take(20_000) {
            if self.entries.get(&id) != Some(&Entry::At(start)) {
                continue;
            }
            let Some((_, value)) = self.object_at(start, Some(id)) else {
                continue;
            };
            if value.get("Type").is("XRef") {
                for key in ["Root", "Encrypt"] {
                    let found = value.get(key);
                    if *found != Obj::Null {
                        self.trailer.retain(|(k, _)| k != key.as_bytes());
                        self.trailer.push((key.into(), found.clone()));
                    }
                }
            } else if value.get("Type").is("ObjStm") {
                let Some(packed) = self.unpack(id) else {
                    continue;
                };
                for &(inner, at) in &packed.offsets {
                    if !direct.contains(&inner) {
                        self.entries.insert(inner, Entry::In(id, at));
                    }
                }
                self.packed.insert(id, Some(Rc::new(packed)));
                if self.entries.len() > OBJECT_LIMIT {
                    return None;
                }
            }
        }
        let trailer = Obj::Dict(self.trailer.clone());
        if self.field(&trailer, "Root").dict().is_none() {
            let mut ids: Vec<_> = self.entries.keys().copied().collect();
            ids.sort_unstable();
            let root = ids
                .into_iter()
                .rev()
                .find(|&id| self.load(id).get("Type").is("Catalog"))?;
            self.trailer.retain(|(k, _)| k != b"Root");
            self.trailer.push((b"Root".to_vec(), Obj::Ref(root)));
        }
        self.broken = false;
        Some(())
    }
}

fn position(data: &[u8], word: &[u8]) -> Option<usize> {
    let first = *word.first()?;
    let mut at = 0;
    while let Some(i) = data.get(at..)?.iter().position(|&b| b == first) {
        at += i;
        if data[at..].starts_with(word) {
            return Some(at);
        }
        at += 1;
    }
    None
}
fn last_position(data: &[u8], word: &[u8]) -> Option<usize> {
    (0..data.len()).rev().find(|&i| data[i..].starts_with(word))
}

// Text

/// The part of PDFDocEncoding that differs from Latin-1.
fn document_char(b: u8) -> char {
    const LOW: [char; 8] = [
        '\u{2d8}', '\u{2c7}', '\u{2c6}', '\u{2d9}', '\u{2dd}', '\u{2db}', '\u{2da}', '\u{2dc}',
    ];
    const HIGH: [char; 33] = [
        '\u{2022}', '\u{2020}', '\u{2021}', '\u{2026}', '\u{2014}', '\u{2013}', '\u{192}',
        '\u{2044}', '\u{2039}', '\u{203a}', '\u{2212}', '\u{2030}', '\u{201e}', '\u{201c}',
        '\u{201d}', '\u{2018}', '\u{2019}', '\u{201a}', '\u{2122}', '\u{fb01}', '\u{fb02}',
        '\u{141}', '\u{152}', '\u{160}', '\u{178}', '\u{17d}', '\u{131}', '\u{142}', '\u{153}',
        '\u{161}', '\u{17e}', '\u{fffd}', '\u{20ac}',
    ];
    match b {
        24..=31 => LOW[usize::from(b - 24)],
        128..=160 => HIGH[usize::from(b - 128)],
        _ => char::from(b),
    }
}

fn decode_text(bytes: &[u8]) -> String {
    let bytes = &bytes[..bytes.len().min(256 * 1024)];
    let units = |read: fn([u8; 2]) -> u16| {
        let units: Vec<_> = bytes[2..]
            .chunks_exact(2)
            .map(|b| read([b[0], b[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xfe, 0xff, ..] => units(u16::from_be_bytes),
        [0xff, 0xfe, ..] => units(u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes.iter().map(|&b| document_char(b)).collect(),
    }
}

/// Plain text only, with one kind of line end and no control characters.
pub(crate) fn clean(text: &str, limit: usize) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let kept: String = text
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|&c| c == '\n' || !c.is_control() && c != '\u{feff}' && c != '\u{fffd}')
        .take(limit)
        .collect();
    kept.trim().to_string()
}

/// Rich text is a small piece of XHTML. Keep the words and line breaks.
fn plain_rich(source: &str) -> String {
    let mut out = String::new();
    let mut rest = source;
    while let Some(i) = rest.find(['<', '&']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with('<') {
            let Some(end) = rest.find('>') else {
                rest = "";
                break;
            };
            let tag = rest[1..end].trim_start_matches('/').to_ascii_lowercase();
            let close = rest.starts_with("</");
            let name: &str = tag
                .split(|c: char| !c.is_ascii_alphanumeric())
                .next()
                .unwrap_or("");
            if (name == "br" || close && matches!(name, "p" | "div" | "li")) && !out.is_empty() {
                out.push('\n');
            }
            rest = &rest[end + 1..];
        } else {
            let end = rest.bytes().take(12).position(|b| b == b';');
            let found = end.and_then(|end| {
                let name = &rest[1..end];
                let c = match name {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => ' ',
                    _ => {
                        let digits = name.strip_prefix('#')?;
                        let n = match digits.strip_prefix('x') {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => digits.parse().ok()?,
                        };
                        char::from_u32(n)?
                    }
                };
                Some((c, end))
            });
            if let Some((c, end)) = found {
                out.push(c);
                rest = &rest[end + 1..];
            } else {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// "D:YYYYMMDDHHmm..." as "YYYY-MM-DD HH:mm", or nothing for a bad date.
fn date(text: &str) -> String {
    let digits: Vec<u32> = text
        .trim()
        .trim_start_matches("D:")
        .chars()
        .map_while(|c| c.to_digit(10))
        .take(12)
        .collect();
    let part = |a: usize, b: usize| {
        digits
            .get(a..b)
            .map(|d| d.iter().fold(0, |n, d| n * 10 + d))
    };
    let (Some(y), Some(m), Some(d)) = (part(0, 4), part(4, 6), part(6, 8)) else {
        return String::new();
    };
    if !(1900..=2999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return String::new();
    }
    match (part(8, 10), part(10, 12)) {
        (Some(h), Some(min)) if h < 24 && min < 60 => {
            format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}")
        }
        _ => format!("{y:04}-{m:02}-{d:02}"),
    }
}

fn rgb(parts: &[f64]) -> Option<u32> {
    if parts.iter().any(|n| !n.is_finite()) {
        return None;
    }
    let byte = |n: f64| (n.clamp(0., 1.) * 255.).round() as u32;
    let join = |r, g, b| byte(r) << 16 | byte(g) << 8 | byte(b);
    match *parts {
        [g] => Some(join(g, g, g)),
        [r, g, b] => Some(join(r, g, b)),
        [c, m, y, k] => Some(join(
            (1. - c) * (1. - k),
            (1. - m) * (1. - k),
            (1. - y) * (1. - k),
        )),
        _ => None,
    }
}

/// Text color and size from the default appearance and style strings.
fn text_style(appearance: &str, style: &str) -> (Option<u32>, Option<f64>) {
    let mut color = None;
    let mut size = None;
    let words: Vec<_> = appearance.split_ascii_whitespace().take(200).collect();
    for (i, word) in words.iter().enumerate() {
        let n = match *word {
            "g" => 1,
            "rg" => 3,
            "k" => 4,
            "Tf" => {
                size = i.checked_sub(1).and_then(|i| words[i].parse::<f64>().ok());
                continue;
            }
            _ => continue,
        };
        let parts: Vec<f64> = words[i.saturating_sub(n)..i]
            .iter()
            .filter_map(|w| w.parse().ok())
            .collect();
        color = rgb(&parts).filter(|_| parts.len() == n).or(color);
    }
    for part in style.split(';').take(40) {
        let Some((key, value)) = part.split_once(':') else {
            continue;
        };
        match key.trim() {
            "color" => {
                let hex = value.trim().strip_prefix('#').filter(|h| h.len() == 6);
                color = hex.and_then(|h| u32::from_str_radix(h, 16).ok()).or(color);
            }
            "font" | "font-size" => {
                let found = value.split([' ', ',']).find_map(|word| {
                    word.trim()
                        .strip_suffix("pt")
                        .and_then(|n| n.parse::<f64>().ok())
                });
                size = found.or(size);
            }
            _ => {}
        }
    }
    (
        color,
        size.filter(|n| n.is_finite() && (1. ..=400.).contains(n)),
    )
}

// Geometry

/// The visible part of a page and how it is turned on screen.
#[derive(Clone, Copy, Debug)]
struct Frame {
    lo: Point,
    hi: Point,
    turn: u8,
    unit: f64,
}

impl Frame {
    fn new(media: &[f64], crop: &[f64], turn: f64, unit: f64) -> Self {
        let sides = |b: &[f64]| {
            let &[a, b, c, d] = b else {
                return None;
            };
            let area = [a.min(c), b.min(d), a.max(c), b.max(d)];
            let usable = area.iter().all(|n| n.is_finite() && n.abs() <= 1e6)
                && area[2] - area[0] >= 1.
                && area[3] - area[1] >= 1.
                && area[2] - area[0] <= 100_000.
                && area[3] - area[1] <= 100_000.;
            usable.then_some(area)
        };
        let media = sides(media).unwrap_or([0., 0., 612., 792.]);
        let mut area = media;
        if let Some(crop) = sides(crop) {
            let cut = [
                crop[0].max(media[0]),
                crop[1].max(media[1]),
                crop[2].min(media[2]),
                crop[3].min(media[3]),
            ];
            if cut[2] - cut[0] >= 1. && cut[3] - cut[1] >= 1. {
                area = cut;
            }
        }
        let quarter = (turn / 90.).round();
        Self {
            lo: [area[0], area[1]],
            hi: [area[2], area[3]],
            turn: if quarter.abs() <= 1e6 {
                (quarter as i64).rem_euclid(4) as u8
            } else {
                0
            },
            unit: if (0.1..=100.).contains(&unit) { unit } else { 1. },
        }
    }
    fn size(&self) -> Point {
        let (w, h) = (
            (self.hi[0] - self.lo[0]) * self.unit,
            (self.hi[1] - self.lo[1]) * self.unit,
        );
        if self.turn % 2 == 1 {
            [h, w]
        } else {
            [w, h]
        }
    }
    fn shown(&self, p: Point) -> Option<Point> {
        let [x, y] = p;
        if !x.is_finite() || !y.is_finite() || x.abs() > 1e6 || y.abs() > 1e6 {
            return None;
        }
        let (lo, hi) = (self.lo, self.hi);
        let (x, y) = match self.turn {
            0 => (x - lo[0], hi[1] - y),
            1 => (y - lo[1], x - lo[0]),
            2 => (hi[0] - x, y - lo[1]),
            _ => (hi[1] - y, hi[0] - x),
        };
        Some([x * self.unit, y * self.unit])
    }
}

/// Douglas-Peucker with an explicit stack.
fn thin(points: &[Point], tolerance: f64) -> Vec<Point> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0, points.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (p, q) = (points[a], points[b]);
        let d = [q[0] - p[0], q[1] - p[1]];
        let len = d[0] * d[0] + d[1] * d[1];
        let mut worst = (tolerance, a);
        for (i, m) in points.iter().enumerate().take(b).skip(a + 1) {
            let e = [m[0] - p[0], m[1] - p[1]];
            let t = if len > 0. {
                ((e[0] * d[0] + e[1] * d[1]) / len).clamp(0., 1.)
            } else {
                0.
            };
            let off = (e[0] - d[0] * t).hypot(e[1] - d[1] * t);
            if off > worst.0 {
                worst = (off, i);
            }
        }
        if worst.1 != a {
            keep[worst.1] = true;
            stack.push((a, worst.1));
            stack.push((worst.1, b));
        }
    }
    let mut keep = keep.into_iter();
    points
        .iter()
        .copied()
        .filter(|_| keep.next() == Some(true))
        .collect()
}

/// Fit all strokes of one markup into its share of points.
fn thin_all(mut strokes: Vec<Vec<Point>>) -> Vec<Vec<Point>> {
    const WORK: usize = 6000;
    strokes.truncate(MARK_POINTS / 2);
    for stroke in &mut strokes {
        if stroke.len() > WORK {
            // Keep the end of a very dense stroke as well.
            let last = stroke[stroke.len() - 1];
            let step = stroke.len().div_ceil(WORK);
            *stroke = stroke.iter().copied().step_by(step).collect();
            stroke.push(last);
        }
    }
    let mut tolerance = TOLERANCE;
    loop {
        for stroke in &mut strokes {
            *stroke = thin(stroke, tolerance);
        }
        if strokes.iter().map(Vec::len).sum::<usize>() <= MARK_POINTS {
            return strokes;
        }
        tolerance *= 2.;
    }
}

// Pages and markups

struct Leaf {
    page: Rc<Obj>,
    id: Option<u32>,
    frame: Frame,
}

#[derive(Clone, Default)]
struct Inherited {
    media: Vec<f64>,
    crop: Vec<f64>,
    turn: f64,
}

impl Reader<'_> {
    fn string(&mut self, owner: &Obj, key: &str) -> String {
        let value = self.field(owner, key);
        match &*value {
            Obj::Str(bytes) => decode_text(bytes),
            Obj::Name(bytes) => String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).into(),
            Obj::Stream(..) => self
                .decode(&value)
                .map(|bytes| {
                    if bytes.starts_with(&[0xfe, 0xff]) || bytes.starts_with(&[0xff, 0xfe]) {
                        decode_text(&bytes)
                    } else {
                        String::from_utf8_lossy(&bytes[..bytes.len().min(256 * 1024)]).into()
                    }
                })
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn leaves(&mut self) -> Result<Vec<Leaf>, ReadError> {
        let trailer = Obj::Dict(self.trailer.clone());
        let root = self.field(&trailer, "Root");
        let mut seen = HashSet::new();
        let mut pages = vec![];
        let mut stack = vec![(root.get("Pages").clone(), Inherited::default(), 0)];
        while let Some((node, mut inherited, depth)) = stack.pop() {
            let id = match node {
                Obj::Ref(id) => Some(id),
                _ => None,
            };
            // Each page and branch belongs to one parent.
            if id.is_some_and(|id| !seen.insert(id)) || depth > DEPTH_LIMIT {
                continue;
            }
            let node = self.resolve(&node);
            if node.dict().is_none() {
                continue;
            }
            for (key, target) in [
                ("MediaBox", &mut inherited.media),
                ("CropBox", &mut inherited.crop),
            ] {
                let value = self.field(&node, key);
                let sides = self.numbers(&value, 4);
                if sides.len() == 4 {
                    *target = sides;
                }
            }
            if let Some(turn) = self.field(&node, "Rotate").num() {
                inherited.turn = turn;
            }
            let kids = self.field(&node, "Kids");
            if let Obj::Arr(kids) = &*kids {
                if stack.len() + kids.len() > 100_000 {
                    return Err(ReadError::TooLarge);
                }
                for kid in kids.iter().rev() {
                    stack.push((kid.clone(), inherited.clone(), depth + 1));
                }
                continue;
            }
            if node.get("Type").is("Pages") {
                continue;
            }
            if pages.len() >= PAGE_LIMIT {
                return Err(ReadError::TooLarge);
            }
            let unit = self.field(&node, "UserUnit").num().unwrap_or(1.);
            pages.push(Leaf {
                frame: Frame::new(&inherited.media, &inherited.crop, inherited.turn, unit),
                page: node,
                id,
            });
        }
        Ok(pages)
    }

    /// Page labels first, then a bookmark that points at the page.
    fn page_names(&mut self, leaves: &[Leaf]) -> Vec<String> {
        let trailer = Obj::Dict(self.trailer.clone());
        let root = self.field(&trailer, "Root");
        let mut names = vec![String::new(); leaves.len()];
        let mut ranges: Vec<(usize, Rc<Obj>)> = vec![];
        let mut seen = HashSet::new();
        let mut stack = vec![self.field(&root, "PageLabels")];
        while let Some(node) = stack.pop() {
            if seen.len() > 2000 {
                break;
            }
            if let Obj::Arr(kids) = &*self.field(&node, "Kids") {
                for kid in kids.iter().take(2000) {
                    if matches!(kid, Obj::Ref(id) if seen.insert(*id)) {
                        let kid = self.resolve(kid);
                        stack.push(kid);
                    }
                }
            }
            if let Obj::Arr(items) = &*self.field(&node, "Nums") {
                for pair in items.chunks_exact(2).take(PAGE_LIMIT) {
                    if let Some(first) = pair[0].int() {
                        ranges.push((first, self.resolve(&pair[1])));
                    }
                }
            }
        }
        ranges.sort_by_key(|r| r.0);
        for (i, (first, style)) in ranges.iter().enumerate() {
            let end = ranges.get(i + 1).map_or(names.len(), |r| r.0);
            let prefix = self.string(style, "P");
            // Plain page numbers say nothing about the drawing.
            if prefix.trim().is_empty() {
                continue;
            }
            let start = style.get("St").int().unwrap_or(1);
            let numbered = *style.get("S") != Obj::Null;
            for page in *first..end.min(names.len()) {
                let label = if numbered {
                    format!("{prefix}{}", start.saturating_add(page - first))
                } else {
                    prefix.clone()
                };
                names[page] = clean(&label, 120);
            }
        }
        let outlines = self.field(&root, "Outlines");
        let pages: HashMap<u32, usize> = leaves
            .iter()
            .enumerate()
            .filter_map(|(i, leaf)| Some((leaf.id?, i)))
            .collect();
        let mut stack = vec![outlines.get("First").clone()];
        let mut seen = HashSet::new();
        while let Some(Obj::Ref(id)) = stack.pop() {
            if !seen.insert(id) || seen.len() > 4000 {
                continue;
            }
            let item = self.load(id);
            stack.push(item.get("Next").clone());
            stack.push(item.get("First").clone());
            let mut target = self.field(&item, "Dest");
            if *target == Obj::Null {
                let action = self.field(&item, "A");
                target = self.field(&action, "D");
            }
            let page = match &*target {
                Obj::Arr(parts) => match parts.first() {
                    Some(Obj::Ref(id)) => pages.get(id).copied(),
                    _ => None,
                },
                _ => None,
            };
            if let Some(name) = page.and_then(|page| names.get_mut(page)) {
                if name.is_empty() {
                    *name = clean(&self.string(&item, "Title"), 120);
                }
            }
        }
        names
    }

    fn strokes(&mut self, value: &Obj, frame: &Frame, budget: &mut usize) -> Vec<Point> {
        let n = match value {
            Obj::Arr(items) => items.len(),
            _ => 0,
        };
        let numbers = self.numbers(value, n.min(*budget * 2));
        let points: Vec<_> = numbers
            .chunks_exact(2)
            .filter_map(|p| frame.shown([p[0], p[1]]))
            .collect();
        *budget -= points.len();
        points
    }

    /// None for damaged markups.
    fn markup(
        &mut self,
        note: &Obj,
        kind: Kind,
        page: usize,
        frame: &Frame,
        budget: &mut usize,
    ) -> Option<Markup> {
        let mut mark = Markup {
            page,
            kind,
            name: clean(&self.string(note, "NM"), 120),
            author: clean(&self.string(note, "T"), 120),
            text: clean(&self.string(note, "Contents"), 4000),
            date: date(&self.string(note, "M")),
            color: 0xe02020,
            width: 1.,
            opacity: 1.,
            dashed: false,
            font: 10.,
            ends: [0; 2],
            area: None,
            strokes: vec![],
            replies: vec![],
        };
        if mark.date.is_empty() {
            mark.date = date(&self.string(note, "CreationDate"));
        }
        if mark.text.is_empty() {
            mark.text = clean(&plain_rich(&self.string(note, "RC")), 4000);
        }
        if mark.text.is_empty() && kind == Kind::Stamp {
            mark.text = clean(&self.string(note, "Name"), 120);
        }
        let color = self.field(note, "C");
        let color = rgb(&self.numbers(&color, 4));
        let border = self.field(note, "Border");
        if let Some(&w) = self.numbers(&border, 3).get(2) {
            mark.width = w;
        }
        let style = self.field(note, "BS");
        if let Some(w) = self.field(&style, "W").num() {
            mark.width = w;
        }
        mark.width = if mark.width.is_finite() {
            mark.width.clamp(0., 100.) * frame.unit
        } else {
            1.
        };
        mark.dashed = self.field(&style, "S").is("D");
        if let Some(n) = self.field(note, "CA").num() {
            mark.opacity = n.clamp(0., 1.);
        }
        if kind == Kind::Callout {
            // C fills the box of a text markup. The words have their own.
            let (ink, size) = text_style(&self.string(note, "DA"), &self.string(note, "DS"));
            mark.color = ink.or(color).unwrap_or(mark.color);
            mark.font = size.unwrap_or(10.) * frame.unit;
        } else if let Some(color) = color {
            mark.color = color;
        }
        let ending = |value: &Obj| match value {
            Obj::Name(n) if n == b"None" || n.is_empty() => 0,
            Obj::Name(n) if n.ends_with(b"Arrow") => 1,
            Obj::Name(_) => 2,
            _ => 0,
        };
        match &*self.field(note, "LE") {
            Obj::Arr(ends) => {
                for (target, end) in mark.ends.iter_mut().zip(ends) {
                    *target = ending(end);
                }
            }
            end => mark.ends[0] = ending(end),
        }

        let rect = self.field(note, "Rect");
        let mut rect = self.numbers(&rect, 4);
        if let &[a, b, c, d] = &rect[..] {
            rect = vec![a.min(c), b.min(d), a.max(c), b.max(d)];
            let inner = self.field(note, "RD");
            let inner = self.numbers(&inner, 4);
            if inner.len() == 4 && inner.iter().all(|n| (0. ..=1e6).contains(n)) {
                let cut = [
                    rect[0] + inner[0],
                    rect[1] + inner[1],
                    rect[2] - inner[2],
                    rect[3] - inner[3],
                ];
                if cut[0] < cut[2] && cut[1] < cut[3] {
                    rect = cut.to_vec();
                }
            }
        }
        let area = match rect[..] {
            [a, b, c, d] => frame
                .shown([a, b])
                .zip(frame.shown([c, d]))
                .map(|(p, q)| {
                    [
                        [p[0].min(q[0]), p[1].min(q[1])],
                        [p[0].max(q[0]), p[1].max(q[1])],
                    ]
                }),
            _ => None,
        };
        let mut strokes = vec![];
        match kind {
            Kind::Line => {
                let line = self.field(note, "L");
                let points = self.strokes(&line, frame, budget);
                if points.len() != 2 {
                    return None;
                }
                strokes.push(points);
            }
            Kind::Ink => {
                if let Obj::Arr(list) = &*self.field(note, "InkList") {
                    for stroke in list.iter().take(MARK_POINTS) {
                        let stroke = self.resolve(stroke);
                        strokes.push(self.strokes(&stroke, frame, budget));
                    }
                }
            }
            Kind::Polygon | Kind::PolyLine => {
                let points = self.field(note, "Vertices");
                let mut points = self.strokes(&points, frame, budget);
                if points.len() < 2 {
                    return None;
                }
                if kind == Kind::Polygon {
                    points.push(points[0]);
                }
                strokes.push(points);
            }
            Kind::Highlight => {
                let quads = self.field(note, "QuadPoints");
                let points = self.strokes(&quads, frame, budget);
                for quad in points.chunks_exact(4).take(MARK_POINTS / 5) {
                    // Writers list the corners as two parallel edges.
                    strokes.push(vec![quad[0], quad[1], quad[3], quad[2], quad[0]]);
                }
                if strokes.is_empty() {
                    mark.area = Some(area?);
                }
            }
            Kind::Callout => {
                let leader = self.field(note, "CL");
                let points = self.strokes(&leader, frame, budget);
                if points.len() >= 2 {
                    strokes.push(points);
                }
                mark.area = Some(area?);
            }
            Kind::Square | Kind::Circle | Kind::Note | Kind::Stamp => {
                mark.area = Some(area?);
            }
        }
        strokes.retain(|s| !s.is_empty());
        if strokes.is_empty() && mark.area.is_none() {
            return None;
        }
        mark.strokes = thin_all(strokes);
        Some(mark)
    }

    fn document(&mut self) -> Result<Document, ReadError> {
        if find(&self.trailer, "Encrypt") != &Obj::Null {
            return Err(ReadError::Encrypted);
        }
        let leaves = self.leaves()?;
        if leaves.is_empty() {
            return Err(ReadError::Damaged);
        }
        let mut doc = Document::default();
        let names = self.page_names(&leaves);
        let mut budget = RAW_POINTS;
        let mut notes = 0;
        // Replies can come before the markup that they answer.
        let mut index = HashMap::new();
        let mut parents = HashMap::new();
        let mut replies = vec![];
        for (page, (leaf, name)) in leaves.iter().zip(names).enumerate() {
            let [w, h] = leaf.frame.size();
            doc.pages.push(Page { w, h, name });
            let list = self.field(&leaf.page, "Annots");
            let Obj::Arr(list) = &*list else {
                continue;
            };
            let mut seen = HashSet::new();
            for item in list {
                notes += 1;
                if notes > NOTE_LIMIT || self.nodes == 0 {
                    doc.limited = true;
                    break;
                }
                let id = match item {
                    Obj::Ref(id) => Some(*id),
                    _ => None,
                };
                if id.is_some_and(|id| !seen.insert(id)) {
                    continue;
                }
                let note = self.resolve(item);
                let subtype = self.field(&note, "Subtype");
                let Obj::Name(subtype) = &*subtype else {
                    doc.skipped += 1;
                    continue;
                };
                let kind = match &subtype[..] {
                    b"Line" => Kind::Line,
                    b"Ink" => Kind::Ink,
                    b"FreeText" => Kind::Callout,
                    b"Square" => Kind::Square,
                    b"Circle" => Kind::Circle,
                    b"Polygon" => Kind::Polygon,
                    b"PolyLine" => Kind::PolyLine,
                    b"Text" | b"Caret" => Kind::Note,
                    b"Highlight" | b"Underline" | b"StrikeOut" | b"Squiggly" => Kind::Highlight,
                    b"Stamp" => Kind::Stamp,
                    // Links, form fields and popup windows are not markups.
                    _ => continue,
                };
                // Hidden, or never shown on screen.
                let flags = self.field(&note, "F").int().unwrap_or(0);
                if flags & (2 | 32) != 0 {
                    continue;
                }
                let grouped = note.get("RT").is("Group");
                if let (Obj::Ref(parent), false) = (note.get("IRT"), grouped) {
                    let mut text = self.string(&note, "Contents");
                    if text.trim().is_empty() {
                        text = plain_rich(&self.string(&note, "RC"));
                    }
                    if text.trim().is_empty() {
                        text = self.string(&note, "State");
                    }
                    let when = date(&self.string(&note, "M"));
                    let reply = Reply {
                        author: clean(&self.string(&note, "T"), 120),
                        date: when,
                        text: clean(&text, 2000),
                    };
                    if let Some(id) = id {
                        parents.insert(id, *parent);
                    }
                    replies.push((*parent, reply));
                    continue;
                }
                if kind == Kind::Square && self.string(&note, "T") == "AutoCAD SHX Text" {
                    doc.generated += 1;
                    continue;
                }
                if doc.marks.len() >= MARK_LIMIT {
                    doc.limited = true;
                    break;
                }
                match self.markup(&note, kind, page, &leaf.frame, &mut budget) {
                    Some(mark) => {
                        if let Some(id) = id {
                            index.insert(id, doc.marks.len());
                        }
                        doc.marks.push(mark);
                    }
                    None => doc.skipped += 1,
                }
            }
        }
        for (mut parent, reply) in replies {
            let mut left = 32;
            while let (Some(&next), true) = (parents.get(&parent), left > 0) {
                parent = next;
                left -= 1;
            }
            let mark = index.get(&parent).and_then(|&i| doc.marks.get_mut(i));
            if let Some(mark) = mark.filter(|m| m.replies.len() < 50) {
                mark.replies.push(reply);
            }
        }
        doc.limited |= budget == 0;
        if self.nodes == 0 {
            return Err(ReadError::TooLarge);
        }
        Ok(doc)
    }
}

pub(crate) fn read(bytes: &[u8]) -> Result<Document, ReadError> {
    if bytes.len() > FILE_LIMIT {
        return Err(ReadError::TooLarge);
    }
    // Some programs write a few bytes in front of the header. Offsets
    // count from the header.
    let start = position(&bytes[..bytes.len().min(1024)], b"%PDF-").ok_or(ReadError::NotPdf)?;
    let mut reader = Reader::new(&bytes[start..]);
    let mut partial = None;
    if reader.sections().is_some() {
        match reader.document() {
            Ok(doc) if !reader.broken => return Ok(doc),
            Ok(doc) => partial = Some(doc),
            Err(ReadError::Damaged) => {}
            Err(error) => return Err(error),
        }
    }
    let rebuilt = match reader.rebuild() {
        Some(()) => reader.document(),
        None => Err(ReadError::Damaged),
    };
    // One stray offset should not cost the parts that did read well.
    let mut doc = match (rebuilt, partial) {
        (Ok(doc), Some(old)) if old.pages.len() + old.marks.len() > doc.pages.len() + doc.marks.len() => old,
        (Ok(doc), _) => doc,
        (Err(ReadError::Encrypted), _) => return Err(ReadError::Encrypted),
        (Err(_), Some(old)) => old,
        (Err(error), None) => return Err(error),
    };
    doc.repaired = true;
    Ok(doc)
}

#[cfg(test)]
#[path = "pdf_read_tests.rs"]
mod tests;
#[cfg(test)]
pub(crate) use tests::{one_page, sample_pdf};
