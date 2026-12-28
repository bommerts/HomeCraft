//! Import of binary `.plan` drawings.
//!
//! The file is one borrowed byte slice. Every read from it is checked, and a
//! read past the end of a record yields zero, NaN or nothing. Records form a
//! tree of indices into one list. The plan is a private draft until conversion
//! completes. The editor supplies the catalog and any automatic roof rebuild.

use crate::*;
use std::collections::HashMap;
use std::ffi::{CStr, CString, OsString};
use std::io::Read;
use std::ops::{Deref, Range};
use std::os::windows::ffi::OsStringExt;

pub(crate) mod layout_pages;
use layout_pages::{floor_numbers, view_key, DetailView, ViewKey};

const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_RECORDS: usize = 250_000;
const MAX_WALLS: usize = 5000;
const MAX_FLOORS: usize = 256;
const MAX_ITEMS: i32 = 16000;
const MAX_VERTICES: usize = 100_000;
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const SUMMARY_CHARS: usize = 2048;
const FORMAT_2994: u32 = 2994;

/// A static message for `PlanImportReport::error`.
type Failure = &'static [u16];

fn too_large() -> Failure {
    wide_str!("This plan exceeds the import limits. Use a smaller .plan file.")
}

fn nothing_found() -> Failure {
    wide_str!("No supported drawing objects were found in this .plan file.")
}

/// Text built by the importer, which never contains a NUL.
fn c_string(text: String) -> CString {
    CString::new(text).unwrap_or_default()
}

/* Checked reads */

#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

/// A straight run as stored in the file: start, unit direction and length.
#[derive(Clone, Copy, Default)]
struct Run {
    start: V,
    dir: V,
    len: f64,
}

impl Run {
    fn end(self) -> V {
        add(self.start, mul(self.dir, self.len))
    }
}

impl<'a> Bytes<'a> {
    fn len(self) -> i32 {
        self.0.len() as i32
    }

    fn slice(self, pos: i32, len: usize) -> Option<&'a [u8]> {
        let pos = usize::try_from(pos).ok()?;
        self.0.get(pos..pos.checked_add(len)?)
    }

    fn array<const N: usize>(self, pos: i32) -> Option<[u8; N]> {
        self.slice(pos, N)?.try_into().ok()
    }

    fn byte(self, pos: i32) -> u8 {
        self.array::<1>(pos).map_or(0, |b| b[0])
    }

    fn word(self, pos: i32) -> i32 {
        self.array(pos).map_or(0, u16::from_le_bytes).into()
    }

    fn long(self, pos: i32) -> u32 {
        self.array(pos).map_or(0, u32::from_le_bytes)
    }

    fn real(self, pos: i32) -> f64 {
        self.array(pos).map_or(f64::NAN, f64::from_le_bytes)
    }

    /// The file measures Y upward. The plan measures it downward.
    fn pair(self, pos: i32) -> V {
        v(self.real(pos), -self.real(pos + 8))
    }

    fn run(self, pos: i32) -> Option<Run> {
        let run = Run {
            start: self.pair(pos),
            dir: self.pair(pos + 16),
            len: self.real(pos + 32),
        };
        (within(run.start, 10_000_000.0)
            && (length(run.dir) - 1.0).abs() < 1e-6
            && between(run.len, 0.0, 100_000.0))
        .then_some(run)
    }

    /// Counted, terminated, printable ASCII text.
    fn string(self, pos: i32, limit: u32) -> Option<&'a CStr> {
        let n = self.long(pos);
        if n == 0 || n > limit {
            return None;
        }
        let text = self.slice(pos + 4, n as usize + 1)?;
        let (_, body) = text.split_last()?;
        if !body.iter().all(|b| matches!(b, 9..=13 | 32..=126)) {
            return None;
        }
        CStr::from_bytes_with_nul(text).ok()
    }
}

fn within(p: V, range: f64) -> bool {
    p.x.abs() <= range && p.y.abs() <= range
}

fn between(n: f64, lo: f64, hi: f64) -> bool {
    n >= lo && n <= hi
}

fn fraction(x: f64, denom: i32, tolerance: f64) -> bool {
    let x = x * f64::from(denom);
    (x - x.round()).abs() < tolerance
}

/* The record tree */

/// Links are positions in the record list. The file is at 0, which can never
/// be a child or sibling, so 0 also means none.
struct Item<'a> {
    bytes: Bytes<'a>,
    start: u32,
    kind: i32,
    parent: u32,
    first: u32,
    last: u32,
    next: u32,
}

impl<'a> Item<'a> {
    fn new(bytes: &'a [u8], start: usize, kind: i32, parent: usize) -> Self {
        Self {
            bytes: Bytes(bytes),
            start: start as u32,
            kind,
            parent: parent as u32,
            first: 0,
            last: 0,
            next: 0,
        }
    }

    fn end(&self) -> usize {
        self.start as usize + self.bytes.0.len()
    }
}

#[derive(Clone, Copy)]
struct Record<'a> {
    items: &'a [Item<'a>],
    index: usize,
}

impl<'a> Deref for Record<'a> {
    type Target = Bytes<'a>;

    fn deref(&self) -> &Bytes<'a> {
        &self.item().bytes
    }
}

impl<'a> Record<'a> {
    fn item(self) -> &'a Item<'a> {
        &self.items[self.index]
    }

    fn kind(self) -> i32 {
        self.item().kind
    }

    fn link(self, index: u32) -> Option<Self> {
        (index != 0).then_some(Self {
            index: index as usize,
            ..self
        })
    }

    fn first(self) -> Option<Self> {
        self.link(self.item().first)
    }

    fn next(self) -> Option<Self> {
        self.link(self.item().next)
    }

    fn children(self) -> impl Iterator<Item = Self> + 'a {
        std::iter::successors(self.first(), |child| child.next())
    }

    fn child(self, kind: i32) -> Option<Self> {
        self.children().find(|child| child.kind() == kind)
    }

    /// Where a child starts, or the end of this record without one.
    fn offset(self, child: Option<Self>) -> i32 {
        child.map_or(self.len(), |child| {
            child.item().start as i32 - self.item().start as i32
        })
    }

    /// The stretches of this record's own data between its children.
    fn spans(self) -> impl Iterator<Item = (i32, i32)> + 'a {
        let starts = self
            .children()
            .map(move |child| self.offset(Some(child)) + child.len());
        let ends = self.children().map(move |child| self.offset(Some(child)));
        std::iter::once(8)
            .chain(starts)
            .zip(ends.chain(std::iter::once(self.len())))
            .take_while(move |&(lo, _)| lo < self.len())
    }
}

fn index_records(file: &[u8], start: usize, version: u32) -> Result<Vec<Item<'_>>, Failure> {
    let capacity = (file.len() / 8 + 1).min(MAX_RECORDS);
    let data = Bytes(file);
    let mut items = vec![Item::new(file, 0, 0, 0)];
    let mut parent = 0;
    let mut i = start;
    while i + 8 <= file.len() {
        if file[i] != 0xcd || file[i + 1] != 0xab {
            i += 1;
            continue;
        }
        while parent != 0 && i >= items[parent].end() {
            parent = items[parent].parent as usize;
        }
        let kind = data.word(i as i32 + 2);
        let size = data.long(i as i32 + 4) as usize;
        if size < 4 || size > file.len() - i - 4 {
            if parent == 0 && kind == 30 {
                return Err(wide_str!("The .plan file has a truncated floor record."));
            }
            i += 1;
            continue;
        }
        let end = i + size + 4;
        if end > items[parent].end() {
            i += 1;
            continue;
        }
        // The file itself takes one extra entry.
        if items.len() > capacity {
            return Err(too_large());
        }
        let index = items.len();
        items.push(Item::new(&file[i..end], i, kind, parent));
        match items[parent].last as usize {
            0 => items[parent].first = index as u32,
            last => items[last].next = index as u32,
        }
        items[parent].last = index as u32;
        // A picture can contain record markers by chance.
        if kind == 75 && items[parent].kind == 30 && version == FORMAT_2994 {
            i = end;
        } else {
            parent = index;
            i += 8;
        }
    }
    Ok(items)
}

/* Names */

fn starts(s: &[u8], part: &[u8]) -> bool {
    s.get(..part.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(part))
}

/// Every nonempty tail of `s` with the position where it starts.
fn tails(s: &[u8]) -> impl Iterator<Item = (usize, &[u8])> {
    (0..s.len()).map(move |i| (i, &s[i..]))
}

fn contains(s: &[u8], part: &str) -> bool {
    tails(s).any(|(_, tail)| starts(tail, part.as_bytes()))
}

/// Choices are separated by `|`. `a*b` allows anything between, `a?b` exactly
/// one character, and `~a~` matches whole words.
fn matches(s: &[u8], choices: &str) -> bool {
    choices
        .split('|')
        .filter(|choice| !choice.is_empty())
        .any(|choice| matches_one(s, choice))
}

fn matches_one(s: &[u8], pattern: &str) -> bool {
    if let Some((head, rest)) = pattern.split_once('?') {
        return tails(s).any(|(_, tail)| {
            starts(tail, head.as_bytes())
                && tail
                    .get(head.len() + 1..)
                    .is_some_and(|tail| starts(tail, rest.as_bytes()))
        });
    }
    if let Some((head, rest)) = pattern.split_once('*') {
        return tails(s)
            .any(|(_, tail)| starts(tail, head.as_bytes()) && contains(&tail[head.len()..], rest));
    }
    let word = pattern
        .strip_prefix('~')
        .and_then(|rest| rest.strip_suffix('~'))
        .filter(|word| !word.is_empty());
    let Some(word) = word else {
        return contains(s, pattern);
    };
    let inside = |b: Option<&u8>| b.is_some_and(u8::is_ascii_alphanumeric);
    tails(s).any(|(i, tail)| {
        !inside(s[..i].last()) && starts(tail, word.as_bytes()) && !inside(tail.get(word.len()))
    })
}

/// Choices as for `matches`, and the library entry they stand for.
type Rule = (&'static str, &'static CStr);

fn classify(s: &[u8], rules: &[Rule]) -> Option<&'static CStr> {
    rules
        .iter()
        .find(|(choices, _)| matches(s, choices))
        .map(|&(_, name)| name)
}

const BOILERPLATE: [&str; 13] = [
    "description",
    "%automatic_description%",
    "Default",
    "Default Base Molding",
    "Arial",
    "Tahoma",
    "Calibri",
    "Times New Roman",
    "Copyright",
    "Windows-1252",
    "--N/A--",
    "PADDLE",
    "HARDWARE",
];

fn boilerplate(s: &CStr) -> bool {
    let text = s.to_bytes();
    text.ends_with(b" Blueprint")
        || text.ends_with(b", Inc.")
        || BOILERPLATE.iter().any(|skip| skip.as_bytes() == text)
}

/// All useful text in a record, and the single best name for it.
fn labels<'a>(r: Record<'a>, start: i32) -> (Vec<u8>, Option<&'a CStr>) {
    let mut all = Vec::new();
    let mut best = None;
    let mut i = start;
    while i <= r.len() - 6 && all.len() < 1900 {
        let Some(text) = r.string(i, 120) else {
            i += 1;
            continue;
        };
        let s = text.to_bytes();
        i += s.len() as i32 + 5;
        if s.len() < 2 || s[0] == b'=' || boilerplate(text) {
            continue;
        }
        if !all.is_empty() {
            all.push(b' ');
        }
        all.extend_from_slice(s);
        if r.kind() == 123 {
            if best.is_none() && s.len() >= 3 && !s[0].is_ascii_digit() && !s.contains(&b'%') {
                best = Some(text);
            }
        } else if !matches(s, "Living Area|Standard Area")
            && !s.iter().all(|b| b"0123456789 \t'\".,xX/-".contains(b))
        {
            best = Some(text);
        }
    }
    (all, best)
}

fn space(b: u8) -> bool {
    matches!(b, 9..=13 | 32)
}

/// The decimal number at the start of `s` and the bytes it takes.
fn decimal(s: &[u8]) -> (f64, usize) {
    let digits = |from: usize| {
        let rest = s.get(from..).unwrap_or_default();
        rest.iter().take_while(|b| b.is_ascii_digit()).count()
    };
    let mut n = digits(0);
    if s.get(n) == Some(&b'.') {
        n += 1 + digits(n + 1);
    }
    if matches!(s.get(n), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(s.get(n + 1), Some(b'+' | b'-')));
        let exponent = digits(n + 1 + sign);
        if exponent != 0 {
            n += 1 + sign + exponent;
        }
    }
    let number = std::str::from_utf8(&s[..n])
        .ok()
        .and_then(|s| s.parse().ok());
    (number.unwrap_or(f64::NAN), n)
}

const BASE_TYPES: &[Rule] = &[
    ("brick", c"brick-10"),
    ("stone", c"stone-8"),
    ("stucco", c"stucco-6"),
    ("siding|icf|sip|exterior|garage", c"siding-6"),
];

const FIXTURE_TYPES: &[Rule] = &[
    ("floor register", c"mep-floor-register"),
    ("tub?shower", c"fx-tub-alcove-60x30"),
    ("fireplace|mantel|hearth", c"fx-fireplace-zero-clearance"),
    ("wood stove", c"fx-wood-stove"),
    ("refrigerator|fridge", c"fx-fridge-french-36"),
    ("wine|beverage", c"fx-wine-cooler-24"),
    ("dishwasher", c"fx-dishwasher-24"),
    ("microwave", c"fx-microwave-otr-30"),
    ("range hood|vent hood|hood", c"fx-hood-wall-36"),
    ("cooktop", c"fx-cooktop-gas-36"),
    ("wall oven|double oven", c"fx-wall-oven-double-30"),
    ("range|stove|oven", c"fx-range-gas-36"),
    ("washer*dryer|stacked", c"fx-washer-dryer-stacked-27"),
    ("washer|washing", c"fx-washer-front-27"),
    ("dryer", c"fx-dryer-front-27"),
    ("laundry sink|utility sink", c"fx-laundry-sink-25"),
    ("farmhouse|apron*sink", c"fx-sink-farmhouse-33"),
    ("pedestal*sink", c"fx-sink-pedestal"),
    ("toilet|water closet|~wc~", c"fx-toilet-elongated"),
    ("bidet", c"fx-bidet"),
    (
        "bathtub|garden tub|slipper|clawfoot|freestanding*tub|soaking|~tub~",
        c"fx-tub-freestanding-66",
    ),
    ("shower", c"fx-shower-walk-in-60x36"),
    ("sink|lavatory", c"fx-sink-undermount-bath"),
    ("sectional", c"furn-sectional"),
    ("loveseat", c"furn-loveseat"),
    ("sofa|couch", c"furn-sofa"),
    ("recliner", c"furn-recliner"),
    ("office chair|desk chair|swivel", c"furn-office-chair"),
    ("bar stool|counter stool|stool", c"furn-counter-stool"),
    ("armchair|chair", c"furn-armchair"),
    ("ottoman", c"furn-ottoman"),
    ("king*bed|queen*bed|~bed~|mattress", c"furn-bed-queen"),
    ("l-desk|l shaped desk|corner desk", c"furn-l-desk"),
    ("desk", c"furn-desk"),
    ("coffee table", c"furn-coffee-table"),
    ("end table|side table|nightstand", c"furn-end-table"),
    ("dining*table|table", c"furn-console-table"),
    ("bookcase|bookshelf", c"furn-bookcase"),
    ("filing|file cabinet", c"furn-filing-cabinet"),
    ("shelf|shelving|closet rod|rack", c"furn-shelving-unit"),
    ("workbench", c"furn-workbench"),
    ("~tv~|television|monitor", c"furn-tv-65"),
    ("media|credenza|buffet|console", c"furn-media-console"),
    ("piano", c"furn-piano"),
    ("mirror", c"furn-wall-mirror"),
    ("rug|carpet", c"furn-rug-5x8"),
    ("grill|bbq", c"furn-grill"),
    ("hot tub|spa", c"furn-hot-tub"),
    ("plant|tree|ficus", c"furn-plant-ficus"),
];

const ELECTRICAL_TYPES: &[Rule] = &[
    ("ceiling fan", c"el-fan-light"),
    ("bath*fan|exhaust", c"el-bath-fan"),
    ("fan", c"el-fan-light"),
    ("recessed|can light|down light", c"el-light-recessed-6"),
    ("chandelier", c"el-light-chandelier"),
    ("pendant", c"el-light-pendant"),
    ("sconce", c"el-light-sconce"),
    ("vanity", c"el-light-vanity"),
    ("track", c"el-light-track"),
    ("flood|exterior", c"el-light-flood"),
    ("smoke", c"el-smoke"),
    ("thermostat", c"el-thermostat"),
    ("gfci|gfi", c"el-outlet-gfci"),
    ("220v|range|dryer", c"el-outlet-dryer"),
    ("duplex|outlet|receptacle", c"el-outlet-duplex"),
    ("dimmer", c"el-switch-dimmer"),
    ("3-way|3 way|three way", c"el-switch-3way"),
    ("switch", c"el-switch"),
];

const ROOM_TYPES: &[Rule] = &[
    ("kitchen", c"kitchen"),
    ("pantry", c"pantry"),
    ("dining", c"dining"),
    ("nook|breakfast", c"nook"),
    ("master|primary|bedroom|~bed~|~br~", c"bedroom"),
    ("bath|powder|toilet|~wc~|shower", c"bath"),
    ("closet|wardrobe|wic", c"closet"),
    ("laundry|utility", c"laundry"),
    ("mud room|mudroom", c"mud-room"),
    ("garage|carport", c"garage"),
    ("study", c"study"),
    ("office", c"office"),
    ("family", c"family"),
    ("great", c"great-room"),
    ("living", c"living"),
    ("foyer|entry|vestibule", c"entry"),
    ("hall|corridor", c"hall"),
    ("porch", c"porch"),
    ("patio", c"patio"),
    ("deck", c"deck"),
    ("basement|cellar", c"basement"),
    ("attic", c"attic"),
    ("bonus", c"bonus"),
    ("media|theater", c"media"),
    ("gym|exercise", c"gym"),
    ("den", c"den"),
    ("storage|mech", c"storage"),
];

/// Positions match `PlanImportReport::omitted`. The last entry collects the rest.
const CATEGORIES: [(i32, &str); 23] = [
    (6, "walls"),
    (9, "doors"),
    (10, "windows"),
    (15, "cabinets"),
    (21, "electrical"),
    (24, "dimensions"),
    (25, "labels"),
    (31, "lines"),
    (33, "boxes"),
    (38, "page boundaries"),
    (46, "stair flights"),
    (47, "landings"),
    (48, "leaders"),
    (50, "roof planes"),
    (52, "CAD outlines"),
    (55, "mulled windows"),
    (67, "markers"),
    (75, "pictures"),
    (79, "sheet details"),
    (93, "moldings"),
    (123, "fixtures"),
    (320, "notes"),
    (-1, "other records"),
];

/* The plan being built */

fn push_points(list: &mut PlanEdit<'_>, points: &[V]) {
    for &p in points {
        list.append_object().set_xy(p);
    }
}

/// Fill a list that the new object does not have yet.
fn set_points(o: &mut PlanEdit<'_>, name: &CStr, points: &[V]) {
    o.default_array(name);
    push_points(&mut o.field(name), points);
}

impl DetectedFaces {
    fn detect_floor(plan: &mut json::Owned, level: &CStr) -> Self {
        Self::new(plan.view(), level)
    }

    /// The edges with this room on either side.
    fn sides(&self, room: usize) -> impl Iterator<Item = &Stretch> {
        let room = room as i32;
        self.edges()
            .iter()
            .filter(move |e| e.left == room || e.right == room)
    }

    /// The corners of a four-sided room.
    fn quad(&self, room: usize) -> Option<[V; 4]> {
        self.rooms().get(room)?;
        self.corners(room).try_into().ok()
    }

    /// The room at a point, or one whose edge passes through it.
    fn arrival(&mut self, p: V) -> Option<usize> {
        if let Some(room) = self.room_at(p) {
            return Some(room);
        }
        self.edges()
            .iter()
            .filter(|e| dist(p, closest(p, e.a, e.b)) < 0.01)
            .find_map(|e| {
                usize::try_from(e.left)
                    .or_else(|_| usize::try_from(e.right))
                    .ok()
            })
    }

    fn tag<'p>(&self, room: usize, plan: &'p json::Owned) -> PlanRef<'p> {
        let tags = plan.view().field(c"roomTags");
        tags.at(tags.child_index(self.rooms()[room].tag).unwrap_or(-1))
    }

    fn move_tag(&self, room: usize, plan: &mut json::Owned, pos: V) {
        let mut root = plan.edit();
        let mut tags = root.field(c"roomTags");
        if let Some(index) = tags.view().child_index(self.rooms()[room].tag) {
            tags.at(index).set_point(c"at", pos);
        }
    }
}

/* Import state */

struct WallType<'a> {
    reference: u32,
    count: u32,
    name: &'a CStr,
    kind: &'static CStr,
    /// The wall type in the plan, once it is known.
    id: Option<CString>,
    width: f64,
    record: Record<'a>,
    data: i32,
    /// Bytes between layer records, or 0 when their layout is unknown.
    stride: i32,
}

impl WallType<'_> {
    fn layers(&self) -> Vec<f64> {
        if self.stride == 0 {
            return Vec::new();
        }
        let edge = |i: i32| self.record.real(self.data + i * self.stride);
        (0..self.count as i32 - 1)
            .map(|i| ((edge(i + 1) - edge(i)) * 1_000_000.0).round() / 1_000_000.0)
            .collect()
    }

    fn same_definition(&self, other: &Self) -> bool {
        self.name == other.name
            && (self.width - other.width).abs() <= 1e-5
            && self.layers() == other.layers()
    }
}

#[derive(Clone, Copy)]
struct Wall<'a> {
    record: Record<'a>,
    /// As stored. Openings are measured from here.
    run: Run,
    /// The ends, after joining them to other walls.
    ends: [V; 2],
    definition: Option<usize>,
}

struct Storey<'a> {
    record: Record<'a>,
    /// Records already counted as skipped, in file order.
    rejected: Vec<usize>,
    id: CString,
    elevation: f64,
    z: f64,
    height: f64,
    /// Positions in the list of source walls.
    walls: Range<usize>,
    /// Positions in the plan's wall list.
    placed: Range<i32>,
}

impl Storey<'_> {
    /// Heights in the file are absolute. Move them to the imported floor.
    fn rise(&self) -> f64 {
        if self.z.is_finite() {
            self.elevation - self.z
        } else {
            0.0
        }
    }
}

struct BinaryPlanReader<'a> {
    report: &'a mut PlanImportReport,
    library: PlanRef<'a>,
    plan: json::Owned,
    definitions: Vec<WallType<'a>>,
    /// Definitions that were added to the plan as new wall types.
    custom: Vec<usize>,
    uses: HashMap<CString, u32>,
    walls: Vec<Wall<'a>>,
    floors: Vec<Storey<'a>>,
    items: i32,
    vertices: usize,
    image_bytes: usize,
    shift: V,
    pitch: f64,
}

fn skip(report: &mut PlanImportReport, kind: i32) {
    let other = CATEGORIES.len() - 1;
    let i = CATEGORIES[..other]
        .iter()
        .position(|&(code, _)| code == kind)
        .unwrap_or(other);
    report.omitted[i] += 1;
    report.skipped += 1;
}

/* Wall types */

fn guess_width(name: &[u8]) -> f64 {
    if matches(name, "divider|invisible|glass") {
        return 0.5;
    }
    if matches(name, "railing|fence") {
        return 3.5;
    }
    for word in ["brick", "siding", "stucco", "interior", "fire"] {
        let found = tails(name).find(|(_, tail)| starts(tail, word.as_bytes()));
        let Some((_, tail)) = found else {
            continue;
        };
        let brick = word == "brick";
        if tail.contains(&b'6') {
            return if brick { 10.4475 } else { 6.5 };
        }
        if tail.contains(&b'4') {
            return if brick { 8.4475 } else { 4.5 };
        }
    }
    let mut i = 0;
    while i < name.len() {
        if !name[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let (width, n) = decimal(&name[i..]);
        i += n;
        i += name[i..].iter().take_while(|&&b| space(b)).count();
        if name.get(i) == Some(&b'"') && between(width, 0.1, 48.0) {
            return width;
        }
    }
    4.5
}

/// Read every wall type, sorted by the reference walls use for it.
fn wall_types<'a>(items: &'a [Item<'a>]) -> Vec<WallType<'a>> {
    let file = Record { items, index: 0 };
    let mut types: Vec<_> = (1..items.len())
        .map(|index| Record { items, index })
        .filter(|r| r.kind() == 215)
        .filter_map(|r| wall_type(file, r))
        .collect();
    types.sort_by_key(|t| t.reference);
    types
}

fn wall_type<'a>(file: Record<'a>, r: Record<'a>) -> Option<WallType<'a>> {
    let start = file.offset(Some(r));
    let text = r.string(8, 120)?;
    let name = text.to_bytes();
    if start < 8 || file.long(start - 4) != 0 {
        return None;
    }
    let pos = 13 + name.len() as i32;
    let bytes = r.len() - pos;
    let count = r.long(pos);
    if bytes < 8 {
        return None;
    }
    let mut t = WallType {
        reference: file.long(start - 8),
        count,
        name: text,
        kind: c"wall",
        id: None,
        width: f64::NAN,
        record: r,
        data: pos + 4,
        stride: 0,
    };
    if (2..=32).contains(&count) && (bytes - 55) % count as i32 == 0 {
        let stride = (bytes - 55) / count as i32;
        if (40..=1024).contains(&stride) {
            let mut prev = r.real(t.data);
            let mut valid = prev == 0.0;
            for k in 1..count as i32 {
                let value = r.real(t.data + k * stride);
                valid = valid && value - prev >= 5e-7 && value <= 48.0;
                prev = value;
            }
            if valid {
                t.stride = stride;
            }
            if between(prev, 0.0, 48.0) {
                t.width = prev;
            }
        }
    }
    if !t.width.is_finite() {
        t.width = guess_width(name);
    }
    if matches(name, "divider|invisible") {
        t.kind = c"divider";
        t.width = 0.5;
    } else if matches(name, "railing|fence") {
        t.kind = c"railing";
        t.id = Some(c"railing".to_owned());
        if t.width <= 0.5 {
            t.width = 3.5;
        }
    } else if contains(name, "glass") {
        t.id = Some(c"glass-wall".to_owned());
        if t.width <= 0.1 {
            t.width = 0.5;
        }
    } else if matches(name, "foundation|concrete|cmu|block|footing|stem wall") {
        t.kind = c"foundation";
    }
    Some(t)
}

/// The type a wall refers to. Its position depends on the number of layers.
fn find_type(types: &[WallType], wall: Record, line: Record) -> Option<usize> {
    let lookup = |reference: u32| {
        let i = types.partition_point(|t| t.reference < reference);
        types.get(i).filter(|t| t.reference == reference).map(|_| i)
    };
    let surface = wall.child(93)?;
    let begin = wall.offset(Some(line)) + line.len();
    let end = wall.offset(Some(surface));
    for n in 1..32 {
        let p = end - 185 - 190 * n;
        if p <= begin {
            break;
        }
        if wall.byte(p - 1) != 1 || wall.long(p + 4) != 0 {
            continue;
        }
        let found = lookup(wall.long(p)).filter(|&i| types[i].count == n as u32 + 1);
        if found.is_some() {
            return found;
        }
    }
    (begin + 8..=end - 9)
        .filter(|&p| {
            wall.byte(p) == 1
                && wall.long(p - 8) == 0
                && wall.long(p - 4) == 0
                && wall.long(p + 5) == 0
        })
        .find_map(|p| lookup(wall.long(p + 1)))
}

fn add_layer<'a>(
    layers: &'a mut PlanEdit<'_>,
    name: &CStr,
    width: f64,
    material: &CStr,
    role: &CStr,
) -> PlanEdit<'a> {
    let mut layer = layers.append_object();
    layer.set_text(c"name", name);
    layer.set_text(c"role", role);
    layer.set_text(c"material", material);
    layer.set_number(c"thickness", width);
    layer
}

/// Reuse the layers of a library type, with the widths from the file. The file
/// can list a housewrap layer that the library type does not have.
fn copy_layers(
    layers: &mut PlanEdit<'_>,
    example: PlanRef<'_>,
    widths: &[f64],
    wrap: Option<usize>,
) -> i32 {
    let core = example.num(c"main") as i32;
    let mut main = 0;
    for (i, &width) in widths.iter().enumerate() {
        if wrap == Some(i) {
            add_layer(layers, c"Housewrap", width, c"default", c"standard");
            continue;
        }
        let index = i as i32 - i32::from(wrap.is_some_and(|wrap| i > wrap));
        let Some(mut source) = example.field(c"layers").at(index).duplicate() else {
            continue;
        };
        let mut layer = source.edit();
        if index == core {
            main = i as i32;
            if layer.view().is(c"role", c"framing") && width != layer.view().num(c"thickness") {
                layer.set_text(c"name", c"Framing");
                let stud = if width >= 7.0 {
                    c"2x8"
                } else if width >= 5.0 {
                    c"2x6"
                } else {
                    c"2x4"
                };
                layer.set_text(c"stud", stud);
            }
        }
        layer.set_number(c"thickness", width);
        layers.append_owned(source);
    }
    main
}

/// Build the layers of a wall when only its total width is known.
fn standard_layers(layers: &mut PlanEdit<'_>, example: PlanRef<'_>, t: &WallType) -> i32 {
    let exterior = example.is(c"use", c"exterior");
    let foundation = example.is(c"use", c"foundation");
    let material = example.field(c"layers").at(0).text(c"material");
    if foundation || t.width < 2.0 {
        let name = if foundation { c"Concrete" } else { t.name };
        add_layer(layers, name, t.width, material, c"standard");
        return 0;
    }
    let (name, role) = if exterior {
        (c"Exterior Finish", c"cladding")
    } else {
        (c"Drywall", c"standard")
    };
    add_layer(layers, name, 0.5, material, role);
    let width = t.width - 1.0;
    let mut core = add_layer(layers, c"Framing", width, c"lumber-spf", c"framing");
    core.set_text(c"stud", if t.width >= 6.0 { c"2x6" } else { c"2x4" });
    core.set_number(c"spacing", 16.0);
    core.set_flag(c"insulation", exterior);
    add_layer(layers, c"Drywall", 0.5, c"drywall", c"standard");
    1
}

/// Keep each layer's width when the library type has nothing to match them.
fn plain_layers(layers: &mut PlanEdit<'_>, widths: &[f64]) -> i32 {
    let mut widest = 0.0;
    let mut main = 0;
    for (i, &width) in widths.iter().enumerate() {
        let name = c_string(format!("Layer {}", i + 1));
        add_layer(layers, &name, width, c"default", c"standard");
        if width > widest {
            widest = width;
            main = i as i32;
        }
    }
    main
}

impl BinaryPlanReader<'_> {
    /// Match a definition to a library type, an earlier one or a new type.
    fn define_type(&mut self, index: usize) {
        let t = &mut self.definitions[index];
        if t.id.is_some() || t.kind == c"divider" {
            return;
        }
        let name = t.name.to_bytes();
        let six = t.width >= 5.75
            || tails(name).any(|(_, tail)| {
                let more = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
                tail[0] == b'6' && !tail.get(1).is_some_and(more)
            });
        let base = if t.kind == c"foundation" {
            c"foundation-8"
        } else {
            let interior = if six { c"interior-6" } else { c"interior-4" };
            classify(name, BASE_TYPES).unwrap_or(interior)
        };
        let widths = t.layers();
        let mut plan = self.plan.edit();
        let mut types = plan.field(c"wallTypes");
        let example = types.view().find_id(base);
        let total = wall_width(example);
        if t.width < 0.5 {
            t.width = total;
        }
        let source = example.field(c"layers");
        let n = source.count() as usize;
        let standard = (t.width - total).abs() < 1e-6
            && (widths.is_empty() || widths.len() == n)
            && widths
                .iter()
                .zip(source.children())
                .all(|(width, layer)| (width - layer.num(c"thickness")).abs() < 1e-6);
        if standard {
            t.id = Some(base.to_owned());
            t.width = total;
            return;
        }
        let t = &self.definitions[index];
        let same = self
            .custom
            .iter()
            .map(|&k| &self.definitions[k])
            .find(|other| t.same_definition(other))
            .map(|other| (other.id.clone(), other.width));
        let t = &mut self.definitions[index];
        if let Some((id, width)) = same {
            t.id = id;
            t.width = width;
            return;
        }
        self.custom.push(index);
        self.report.custom_types += 1;

        let id = c_string(format!("imported-wt-{}", self.report.custom_types));
        let wrap = if widths.len() == n + 1 {
            source
                .children()
                .zip(&widths)
                .position(|(layer, &width)| layer.is(c"material", c"osb") && width <= 0.1)
        } else {
            None
        };
        let mut added = json::Owned::empty_object();
        let mut type_ = added.edit();
        type_.default_array(c"layers");
        type_.set_text(c"id", &id);
        type_.set_text(c"name", t.name);
        type_.set_text(c"use", example.text(c"use"));
        let mut layers = type_.field(c"layers");
        let main = if widths.is_empty() {
            standard_layers(&mut layers, example, t)
        } else if widths.len() == n + usize::from(wrap.is_some()) {
            copy_layers(&mut layers, example, &widths, wrap)
        } else {
            plain_layers(&mut layers, &widths)
        };
        type_.set_number(c"main", f64::from(main));
        t.width = wall_width(type_.view());
        t.id = Some(id);
        types.append_owned(added);
    }

    /// Draw new walls with the types this plan uses most.
    fn set_defaults(&mut self) {
        for (purpose, type_key, width_key) in [
            (c"exterior", c"exteriorWallType", c"exteriorWallThickness"),
            (c"interior", c"interiorWallType", c"interiorWallThickness"),
        ] {
            let mut best = None;
            let mut most = 0;
            let types = self.plan.view().field(c"wallTypes");
            for (i, t) in types.children().enumerate() {
                let uses = self.uses.get(t.id()).copied().unwrap_or(0);
                if t.is(c"use", purpose) && uses > most {
                    most = uses;
                    best = Some((i as i32, t.id().to_owned()));
                }
            }
            if let Some((i, id)) = best {
                let width = wall_width(types.at(i));
                let mut settings = self.plan.edit().into_field(c"settings");
                settings.set_text(type_key, &id);
                settings.set_number(width_key, width);
            }
        }
    }

    /* Walls */

    fn wall_width(&self, wall: &Wall) -> f64 {
        wall.definition.map_or(4.5, |t| self.definitions[t].width)
    }

    /// Close the gap where a wall stops just short of the end of another.
    fn join_walls(&mut self, floor: usize) {
        let range = self.floors[floor].walls.clone();
        for i in range.clone() {
            for k in 0..2 {
                let wall = self.walls[i];
                let p = wall.ends[k];
                let mut nearest = None;
                let mut best = f64::INFINITY;
                for j in range.clone() {
                    let other = &self.walls[j];
                    if i == j {
                        continue;
                    }
                    let delta = sub(p, other.ends[0]);
                    if cross(delta, other.run.dir).abs() > 0.001 {
                        continue;
                    }
                    let s = dot(delta, other.run.dir);
                    let gap = (-s).max(s - dist(other.ends[0], other.ends[1]));
                    if gap < 0.001 {
                        nearest = None;
                        break;
                    }
                    let reach = self.wall_width(&wall).max(self.wall_width(other)) * 0.5 + 0.001;
                    let parallel = dot(wall.run.dir, other.run.dir).abs() > 0.9999;
                    if gap < best && gap <= reach && !parallel {
                        nearest = Some((j, usize::from(s >= 0.0)));
                        best = gap;
                    }
                }
                if let Some((j, end)) = nearest {
                    self.walls[j].ends[end] = p;
                }
            }
        }
    }

    fn wall_count(&self) -> i32 {
        self.plan.view().field(c"walls").count()
    }

    fn build_walls(&mut self, floor: usize) -> Result<(), Failure> {
        let first = self.wall_count();
        for i in self.floors[floor].walls.clone() {
            if let Some(t) = self.walls[i].definition {
                self.define_type(t);
            }
        }
        self.join_walls(floor);
        for i in self.floors[floor].walls.clone() {
            let wall = self.walls[i];
            let width = self.wall_width(&wall);
            let definition = wall.definition.map(|t| &self.definitions[t]);
            if definition.is_none() {
                self.report.unknown_types += 1;
            }
            let id = definition.map_or(Some(c"interior-4"), |t| t.id.as_deref());
            let kind = definition.map_or(c"wall", |t| t.kind);
            let mut options = json::Owned::empty_object();
            if let Some(id) = id {
                options.edit().set_text(c"typeId", id);
                *self.uses.entry(id.to_owned()).or_default() += 1;
            }
            let spec =
                WallSpec::new(&self.floors[floor].id, kind, width).with_fields(options.view());
            let placed = spec
                .import(
                    &mut self.plan.edit(),
                    sub(wall.ends[0], self.shift),
                    sub(wall.ends[1], self.shift),
                )
                .is_some();
            if placed {
                self.report.walls += 1;
            } else {
                skip(self.report, 6);
            }
            if self.wall_count() > 8192 {
                return Err(too_large());
            }
        }
        self.floors[floor].placed = first..self.wall_count();
        Ok(())
    }
}

/* Openings */

fn door_style(s: &[u8], width: f64) -> &'static CStr {
    let by_width = |limit: f64, wide: &'static CStr, narrow: &'static CStr| {
        if width >= limit {
            wide
        } else {
            narrow
        }
    };
    if matches(s, "~doorway~|~cased opening~|pass?through|~passthrough~") {
        c"cased-opening"
    } else if contains(s, "garage")
        || (width >= 96.0 && !matches(s, "sliding|slider|patio|glass|french|bifold|bi-fold"))
    {
        by_width(144.0, c"door-garage-16", c"door-garage-9")
    } else if contains(s, "pocket") {
        c"door-pocket"
    } else if matches(s, "bifold|bi-fold") {
        by_width(48.0, c"door-bifold-4", c"door-bifold-2")
    } else if contains(s, "barn") {
        c"door-barn"
    } else if contains(s, "shower") {
        c"door-shower"
    } else if contains(s, "french") {
        c"door-double"
    } else if matches(s, "sliding|slider|patio") {
        by_width(96.0, c"door-sliding-3", c"door-sliding-2")
    } else if contains(s, "bypass") {
        c"door-bypass"
    } else if contains(s, "glass") {
        by_width(54.0, c"door-double", c"door-full-lite")
    } else {
        by_width(54.0, c"door-double-panel", c"hinged")
    }
}

fn window_style(s: &[u8], r: Record) -> &'static CStr {
    let sashes = if r.kind() == 55 {
        let parts = r.children().filter(|part| matches!(part.kind(), 10 | 55));
        parts.count().max(2)
    } else {
        1
    };
    if contains(s, "bay") {
        c"window-bay"
    } else if contains(s, "bow") {
        c"window-bow"
    } else if contains(s, "awning") {
        c"window-awning"
    } else if contains(s, "hopper") {
        c"window-hopper"
    } else if matches(s, "sliding|slider|glider") {
        if sashes >= 3 {
            c"window-sliding-3"
        } else {
            c"window-sliding-2"
        }
    } else if matches(s, "fixed|picture") {
        c"window-fixed"
    } else if sashes >= 3 {
        c"window-casement-triple"
    } else if sashes == 2 {
        c"window-casement-double"
    } else if contains(s, "casement") {
        c"window-casement"
    } else {
        c"double-hung"
    }
}

/// The size block of a door or window, as stored.
struct OpeningSize {
    at: i32,
    hi: i32,
    along: f64,
    width: f64,
    height: f64,
    top: f64,
}

/// Versions store the height at one of two distances from the position. Try
/// the expected one first.
fn opening_size(r: Record, wall_len: f64, version: u32) -> Option<OpeningSize> {
    let order = if version >= 3500 { [26, 20] } else { [20, 26] };
    for delta in order {
        for (lo, hi) in r.spans() {
            for at in lo..=(lo + 800).min(hi - delta - 16) {
                let along = r.real(at);
                let width = r.real(at + 8);
                if !between(along, 0.25, wall_len - 0.25)
                    || !between(width, 6.0, 360.0)
                    || !fraction(width, 16, 0.02)
                {
                    continue;
                }
                let height = r.real(at + delta);
                let top = r.real(at + delta + 8);
                if between(height, 6.0, 200.0)
                    && between(top, height - 2.0, 260.0)
                    && fraction(height, 16, 0.02)
                    && fraction(top, 16, 0.02)
                {
                    return Some(OpeningSize {
                        at,
                        hi,
                        along,
                        width,
                        height,
                        top,
                    });
                }
            }
        }
    }
    None
}

impl BinaryPlanReader<'_> {
    /// The clear stretch of a wall around a position along it.
    fn clear_span(&self, wall: i32, offset: f64) -> (f64, f64) {
        let drawing = self.plan.view();
        opening_range(drawing, drawing.field(c"walls").at(wall), offset)
    }

    fn opening(&mut self, floor: usize, source: Run, r: Record) -> bool {
        let version = self.report.version;
        let Some(size) = opening_size(r, source.len, version) else {
            return false;
        };
        let center = sub(add(source.start, mul(source.dir, size.along)), self.shift);
        let walls = self.plan.view().field(c"walls");
        let mut found = None;
        let mut nearest = f64::INFINITY;
        for k in self.floors[floor].placed.clone() {
            let wall = walls.at(k);
            if wall.is(c"kind", c"divider") {
                continue;
            }
            let (a, b) = (wall.point(c"a"), wall.point(c"b"));
            let alignment = dot(source.dir, unit(sub(b, a)));
            if alignment.abs() < 0.9999 {
                continue;
            }
            let error = dist(center, closest(center, a, b));
            if error <= 0.01 && error < nearest {
                nearest = error;
                found = Some((k, alignment < 0.0));
            }
        }
        let Some((index, reversed)) = found else {
            return false;
        };
        let wall = walls.at(index);
        let wall_id = wall.id().to_owned();
        let offset = dist(center, wall.point(c"a"));
        let wall_height = wall.num(c"height");

        let (title, _) = labels(r, 8);
        let door = r.kind() == 9;
        let style = if door {
            door_style(&title, size.width)
        } else {
            window_style(&title, r)
        };
        let kind = if !door {
            c"window"
        } else if style == c"cased-opening" {
            c"opening"
        } else {
            c"door"
        };
        let (lo, hi) = self.clear_span(index, offset);
        let sill = if door && size.top - size.height < 3.0 {
            0.0
        } else {
            (size.top - size.height).max(0.0)
        };
        let width = size.width.min(hi - lo);
        let placed = clamp(offset, lo + width / 2.0, hi - width / 2.0);
        let placed_sill = sill.min(wall_height - 1.0);
        let height = size.height.min(wall_height - placed_sill);
        let change = (width - size.width).abs()
            + (height - size.height).abs()
            + (placed - offset).abs()
            + (placed_sill - sill).abs();
        if change > 0.001 {
            self.report.fitted += 1;
        }
        let mut o = self.plan.edit().into_new_entity(c"openings", None);
        o.set_text(c"wallId", &wall_id);
        o.set_text(c"style", style);
        o.set_text(c"kind", kind);
        o.set_number(c"height", height);
        o.set_number(c"width", width);
        o.set_number(c"offset", placed);
        o.set_number(c"sill", placed_sill);
        if kind == c"door"
            && version == FORMAT_2994
            && size.at == 237
            && size.hi >= 660
            && r.byte(632) <= 1
            && r.byte(634) <= 1
            && r.long(636) == 0x7ffe_7ffe
        {
            o.set_flag(c"hingeAtB", (r.byte(632) == 1) != reversed);
            o.set_flag(c"swingRight", (r.byte(634) == 0) != reversed);
            let angle = r.real(644);
            let percent = r.real(652);
            if between(angle, 0.0, 180.0) {
                o.set_number(c"openAngle", angle);
            }
            if between(percent, 0.0, 100.0) {
                o.set_number(c"openPct", percent);
            }
        }
        true
    }
}

/* Cabinets, fixtures and devices */

fn cabinet_style(s: &[u8], w: f64, d: f64, h: f64, z: f64) -> &'static CStr {
    if z >= 36.0 {
        return if contains(s, "microwave") {
            c"cab-wall-microwave"
        } else if contains(s, "corner") {
            c"cab-wall-corner"
        } else if contains(s, "glass") {
            c"cab-wall-glass"
        } else if matches(s, "open|shelf") {
            c"cab-wall-open"
        } else {
            c"cab-wall"
        };
    }
    if h >= 60.0 {
        return if contains(s, "oven") {
            c"cab-oven"
        } else if matches(s, "fridge|refrigerator") {
            c"cab-fridge"
        } else if contains(s, "linen") {
            c"cab-linen"
        } else {
            c"cab-pantry"
        };
    }
    if matches(s, "vanity|bathroom sink|oval sink|bathroom fixture") {
        if w >= 54.0 {
            c"cab-vanity-double"
        } else {
            c"cab-vanity"
        }
    } else if contains(s, "island") || (d >= 30.0 && w >= 48.0) {
        c"cab-island"
    } else if contains(s, "sink") {
        c"cab-sink-base"
    } else if contains(s, "corner") {
        c"cab-corner-base"
    } else if contains(s, "drawer") {
        c"cab-drawer-base"
    } else if contains(s, "filler") {
        c"cab-filler-base"
    } else {
        c"cab-base"
    }
}

/// A placed box. `pos` is the middle of its back, and `dir` points forward.
struct Placement {
    pos: V,
    dir: V,
    width: f64,
    depth: f64,
    height: f64,
    top: f64,
}

fn placement(r: Record) -> Option<Placement> {
    for (lo, hi) in r.spans() {
        for p in lo..=hi - 60 {
            let depth = r.real(p + 32);
            if !between(depth, 0.5, 400.0) {
                continue;
            }
            let pos = r.pair(p);
            let dir = r.pair(p + 16);
            if !within(pos, 50_000.0) || !((length(dir) - 1.0).abs() < 0.0001) {
                continue;
            }
            // Older files store the width as a whole number of sixteenths.
            let sixteenths = f64::from(r.long(p + 40)) / 16.0;
            for (width, h) in [(r.real(p + 40), p + 48), (sixteenths, p + 44)] {
                if h + 16 > hi {
                    continue;
                }
                let height = r.real(h);
                let top = r.real(h + 8);
                if between(width, 0.5, 500.0)
                    && between(height, 0.5, 300.0)
                    && between(top, height - 2.0, 400.0)
                {
                    return Some(Placement {
                        pos,
                        dir,
                        width,
                        depth,
                        height,
                        top,
                    });
                }
            }
        }
    }
    None
}

/// Random data often decodes to tiny numbers, which are not real positions.
fn device_position(a: V) -> bool {
    let plausible = |x: f64| x == 0.0 || x.abs() >= 1e-6;
    within(a, 50_000.0) && plausible(a.x) && plausible(a.y) && (a.x != 0.0 || a.y != 0.0)
}

fn find_device(r: Record, version: u32) -> Option<V> {
    let mut best = None;
    for (lo, hi) in r.spans() {
        let known = r.pair(223);
        if version == FORMAT_2994 && lo <= 223 && hi >= 239 && device_position(known) {
            return Some(known);
        }
        for i in lo + 140..=(lo + 320).min(hi - 16) {
            let q = r.pair(i);
            if !device_position(q)
                || (q.x.abs() < 1.0 && q.y.abs() < 1.0)
                || !fraction(q.x, 16, 0.02)
                || !fraction(q.y, 16, 0.02)
            {
                continue;
            }
            // Prefer a position that is off both axes.
            if q.x != 0.0 && q.y != 0.0 {
                return Some(q);
            }
            best = best.or(Some(q));
        }
        if best.is_some() {
            break;
        }
    }
    best
}

impl BinaryPlanReader<'_> {
    fn box_item(&mut self, floor: usize, r: Record) -> bool {
        let Some(b) = placement(r) else {
            return false;
        };
        let z = (b.top - b.height).max(0.0);
        let (all, name) = labels(r, 8);
        let mut catalog = if r.kind() == 15 {
            cabinet_style(&all, b.width, b.depth, b.height, z)
        } else {
            classify(&all, FIXTURE_TYPES).unwrap_or(c"shape-box")
        };
        if self.library.field(c"items").field(catalog).is_null() {
            catalog = c"shape-box";
        }
        let center = add(b.pos, mul(b.dir, b.depth / 2.0));
        let mut item = self
            .plan
            .edit()
            .into_new_entity(c"objects", Some(&self.floors[floor].id));
        item.set_text(c"catalogId", catalog);
        if let Some(name) = name.filter(|_| r.kind() == 123) {
            item.set_text(c"label", name);
        }
        item.set_xy(sub(center, self.shift));
        item.set_number(c"rotation", (-b.dir.x).atan2(b.dir.y));
        item.set_number(c"width", b.width);
        item.set_number(c"depth", b.depth);
        item.set_number(c"height", b.height);
        item.set_number(c"elevation", z);
        true
    }

    fn electrical(&mut self, floor: usize, r: Record) -> bool {
        let (all, _) = labels(r, 8);
        if all.is_empty() || matches(&all, "Construction Notes|Electrical Notes|Floor Plan Notes") {
            return false;
        }
        let Some(pos) = find_device(r, self.report.version) else {
            return false;
        };
        let catalog = classify(&all, ELECTRICAL_TYPES).unwrap_or(c"el-light-flush");
        let source = self.library.field(c"items").field(catalog);
        let height = source.number(c"height", 6.0);
        let elevation = if matches(catalog.to_bytes(), "fan|light|smoke") {
            (self.floors[floor].height - height).max(0.0)
        } else {
            16.0
        };
        let mut o = self
            .plan
            .edit()
            .into_new_entity(c"objects", Some(&self.floors[floor].id));
        o.set_text(c"catalogId", catalog);
        o.set_xy(sub(pos, self.shift));
        o.set_number(c"rotation", 0.0);
        o.set_number(c"width", source.number(c"width", 12.0));
        o.set_number(c"depth", source.number(c"depth", 12.0));
        o.set_number(c"height", height);
        o.set_number(c"elevation", elevation);
        true
    }
}

/* Rooms and notes */

#[derive(Default)]
struct RoomInfo<'a> {
    name: Option<&'a CStr>,
    /// NaN when the position is unknown.
    center: V,
    /// 0 when the height is unknown.
    height: f64,
}

/// The room's name with the position where its data continues.
fn room_name(r: Record<'_>) -> Option<(&CStr, i32)> {
    let read = |at: i32| {
        let name = r.string(at, 80)?;
        Some((name, at + 5 + name.to_bytes().len() as i32))
    };
    read(50).or_else(|| read(85)).or_else(|| {
        (28..148.min(r.len() - 5))
            .filter_map(read)
            .find(|(name, _)| !boilerplate(name))
    })
}

fn room_info(r: Record<'_>, is_2994: bool) -> RoomInfo<'_> {
    let found = room_name(r);
    let start = found.map_or(48, |(_, end)| end);
    let mut info = RoomInfo {
        name: found
            .map(|(name, _)| name)
            .filter(|&name| name != c"Default"),
        center: v(f64::NAN, f64::NAN),
        height: 0.0,
    };
    if is_2994 && found.is_some() && start + 19 <= r.len() && r.byte(start + 18) <= 1 {
        let at = start + 19 + i32::from(r.byte(start + 18)) * 16;
        if at + 192 <= r.len() {
            // The outside of a floor is a room with no area.
            if r.real(at) < 0.0 && r.real(at + 8) < 0.0 {
                return RoomInfo::default();
            }
            let center = r.pair(at + 32);
            if between(r.real(at + 16), 0.001, 5000.0)
                && between(r.real(at + 24), 0.001, 5000.0)
                && within(center, 50_000.0)
            {
                info.center = center;
                let height = r.real(at + 184);
                if between(height, 36.0, 600.0) {
                    info.height = height;
                }
                return info;
            }
        }
    }
    for i in start..=(start + 120).min(r.len() - 32) {
        let (w, d, q) = (r.real(i), r.real(i + 8), r.pair(i + 16));
        if between(w, 12.0, 5000.0)
            && between(d, 12.0, 5000.0)
            && within(q, 50_000.0)
            && fraction(w, 16, 0.05)
            && fraction(d, 16, 0.05)
        {
            info.center = q;
            break;
        }
    }
    // Ceilings are whole feet, or whole feet with plates and drywall.
    let usual = |h: &f64| {
        between(*h, 84.0, 180.0)
            && fraction(*h, 8, 0.0001)
            && (h % 12.0 < 0.01 || (h % 12.0 - 1.125).abs() < 0.01)
    };
    info.height = r
        .spans()
        .flat_map(|(lo, hi)| lo + 120..=hi - 8)
        .map(|i| r.real(i))
        .find(usual)
        .unwrap_or(0.0);
    info
}

/// Text stored as counted UTF-32 strings, one for each paragraph. A bad
/// character drops its paragraph.
fn paragraphs(r: Record) -> String {
    const MAX_UNITS: usize = 8194;
    let mut all = String::new();
    let mut units = 0;
    for part in r.children().filter(|p| matches!(p.kind(), 329 | 330)) {
        let mut i = 12;
        while i + 8 <= part.len() {
            let len = part.long(i) as usize;
            if part.long(i - 4) != 1
                || !(1..=4096).contains(&len)
                || i + 4 + 4 * len as i32 > part.len()
                || units + 1 + 2 * len >= MAX_UNITS
            {
                i += 1;
                continue;
            }
            let line: Option<String> = (1..=len as i32)
                .map(|j| char::from_u32(part.long(i + 4 * j)).filter(|&c| c >= ' '))
                .collect();
            if let Some(line) = line {
                if units != 0 {
                    all.push('\n');
                    units += 1;
                }
                units += line.encode_utf16().count();
                all.push_str(&line);
                i += 4 * len as i32 + 3;
            }
            i += 1;
        }
    }
    all
}

/// 1 for UP, -1 for DN or DOWN, or 0 for any other label. Arrows and
/// punctuation around the word are ignored.
fn stair_mark(mut s: &[u8]) -> i32 {
    let mut label = Vec::with_capacity(4);
    while let Some((&b, rest)) = s.split_first() {
        if s.starts_with("\u{2191}".as_bytes()) || s.starts_with("\u{2193}".as_bytes()) {
            s = &s[3..];
            continue;
        }
        s = rest;
        if space(b) || b"/\\<>^".contains(&b) {
            continue;
        }
        if label.len() == 4 {
            return 0;
        }
        label.push(b.to_ascii_uppercase());
    }
    match label.as_slice() {
        b"UP" => 1,
        b"DN" | b"DOWN" => -1,
        _ => 0,
    }
}

impl<'a> BinaryPlanReader<'a> {
    fn note(&mut self, floor: usize, pos: V, text: &CStr, height: f64) {
        let lines = 1 + text.to_bytes().iter().filter(|&&b| b == b'\n').count();
        let lines = lines as f64;
        let (size, height) = if height != 0.0 {
            (clamp(height / (1.5 * lines), 1.0, 48.0), height)
        } else {
            (8.0, 8.0 * lines)
        };
        let mut o = self
            .plan
            .edit()
            .into_new_entity(c"annotations", Some(&self.floors[floor].id));
        o.set_text(c"kind", c"text");
        o.set_text(c"text", text);
        o.set_text(c"align", c"center");
        o.set_number(c"size", size);
        o.set_point(c"at", sub(pos, v(0.0, height / 2.0)));
    }

    fn rich_text(&mut self, floor: usize, r: Record) -> bool {
        let at = if self.report.version == 4122 && r.len() >= 349 && r.run(301).is_some() {
            301
        } else {
            50
        };
        let pos = r.pair(at);
        let height = r.real(at + 32);
        if !within(pos, 100_000.0)
            || !between(height, 0.001, 5000.0)
            || !between(r.real(at + 40), 0.001, 5000.0)
        {
            return false;
        }
        let text = paragraphs(r);
        if text.is_empty() {
            return false;
        }
        self.note(floor, sub(pos, self.shift), &c_string(text), height);
        true
    }

    fn room_type(&self, name: &CStr) -> Option<&'a CStr> {
        let named = |s: &CStr| s.to_bytes().eq_ignore_ascii_case(name.to_bytes());
        self.library
            .field(c"rooms")
            .children()
            .find(|room| named(room.id()) || named(room.text(c"label")))
            .map(|room| room.id())
            .or_else(|| classify(name.to_bytes(), ROOM_TYPES))
    }

    /// Name rooms from their own records first, then from labels that match a
    /// room type, then from short labels. Anything left becomes a note.
    fn room_labels(&mut self, floor: usize, faces: &mut DetectedFaces) {
        let is_2994 = self.report.version == FORMAT_2994;
        for priority in [2, 1, 0] {
            for r in self.floors[floor].record.children() {
                let mut plain = false;
                let (name, pos) = if priority == 2 && r.kind() == 23 {
                    let info = room_info(r, is_2994);
                    (info.name, info.center)
                } else if priority < 2 && r.kind() == 25 {
                    let layer = r.long(42) as i32;
                    plain = layer != 0 && layer != -3;
                    (labels(r, 72).1, r.pair(50))
                } else {
                    continue;
                };
                let Some(name) = name.filter(|_| within(pos, 50_000.0)) else {
                    continue;
                };
                let type_ = self.room_type(name);
                if priority < 2 && priority != i32::from(type_.is_some()) {
                    continue;
                }
                let pos = sub(pos, self.shift);
                let room = faces.room_at(pos);
                let tagged = room.filter(|&room| !faces.tag(room, &self.plan).is_null());
                let same = tagged.filter(|&room| faces.tag(room, &self.plan).is(c"name", name));
                if let (Some(room), false) = (same, plain) {
                    if priority < 2 {
                        faces.move_tag(room, &mut self.plan, pos);
                    }
                    continue;
                }
                let free = room.filter(|_| {
                    !plain
                        && tagged.is_none()
                        && (priority != 0 || name.to_bytes().len() <= 22)
                        && stair_mark(name.to_bytes()) == 0
                });
                let Some(room) = free else {
                    self.note(floor, pos, name, 0.0);
                    continue;
                };
                let mut tag = self
                    .plan
                    .edit()
                    .into_new_entity(c"roomTags", Some(&self.floors[floor].id));
                faces.set_tag(room, &mut tag);
                tag.set_text(c"name", name);
                self.report.rooms += 1;
                tag.set_point(c"at", pos);
                if let Some(type_) = type_ {
                    tag.set_text(c"type", type_);
                    if type_ == c"unspecified" {
                        tag.default_object(c"typeApplied");
                        tag.field(c"typeApplied").set_text(c"type", type_);
                    }
                }
            }
        }
    }
}

/* Dimensions and CAD */

/// The points of a dimension line and its direction.
fn dimension_points(r: Record, shift: V) -> Option<(Vec<V>, V)> {
    let n = r.long(442);
    if !(2..=1024).contains(&n) || r.len() < 446 + 120 * n as i32 {
        return None;
    }
    let n = n as i32;
    let axis = r.pair(359);
    let start = r.pair(383);
    let len = length(axis);
    if !between(len, 0.001, 100_000.0) {
        return None;
    }
    let dir = unit(axis);
    let mut prev = -1.0;
    let mut points = Vec::with_capacity(n as usize);
    for i in 0..n {
        let mut p = 446 + i * 126;
        if i == n - 1 {
            // The last point can be stored slightly early. It ends the line.
            p = [p, p - 2, p - 6]
                .into_iter()
                .find(|&p| (r.real(p) - len).abs() < 0.001)?;
        }
        let s = r.real(p);
        let d = r.real(p + 8);
        if !between(s, -0.001, len + 0.001) || !(s > prev) || !(d.abs() <= 100_000.0) {
            return None;
        }
        let q = add(start, add(mul(dir, s), mul(perp(dir), d)));
        let q = sub(q, shift);
        if !within(q, 10_000_000.0) {
            return None;
        }
        points.push(q);
        prev = s;
    }
    Some((points, dir))
}

/// Check that the markers of a JPEG lead to a supported picture size.
fn usable_jpeg(data: &[u8]) -> bool {
    let word = |at: usize| u32::from(data[at]) << 8 | u32::from(data[at + 1]);
    if data.len() < 12 || word(0) != 0xffd8 || word(data.len() - 2) != 0xffd9 {
        return false;
    }
    let mut pos = 2;
    while pos + 9 < data.len() && data[pos] == 0xff {
        let size = word(pos + 2) as usize;
        if size < 2 || pos + 2 + size > data.len() {
            return false;
        }
        if matches!(data[pos + 1], 0xc0 | 0xc2) && size >= 8 {
            return (1..=16_000_000).contains(&(word(pos + 5) * word(pos + 7)));
        }
        pos += 2 + size;
    }
    false
}

/// The outline of a drawing record, relative to the new origin.
// X18 stores the segment count after the pen data. Curved segments
// have a longer payload. Never connect unrelated or discontinuous runs.
fn view_chain(r: Record, shift: V) -> Option<Vec<V>> {
    let count = r.long(623);
    if !(1..=8192).contains(&count) || r.len() < 627 + 90 * count as i32 {
        return None;
    }
    let mut offset = 627;
    let mut points = Vec::with_capacity(count as usize + 1);
    for i in 0..count {
        if r.word(offset) != 31 {
            return None;
        }
        let run = r.run(offset + 44)?;
        if run.len <= 0.
            || points
                .last()
                .is_some_and(|p| dist(*p, sub(run.start, shift)) > 0.01)
        {
            return None;
        }
        if i == 0 {
            points.push(sub(run.start, shift));
        }
        points.push(sub(run.end(), shift));
        if i + 1 < count {
            offset += [90, 142].into_iter().find(|delta| {
                let next = offset + delta;
                r.word(next) == 31
                    && r.run(next + 44)
                        .is_some_and(|s| dist(s.start, run.end()) <= 0.01)
            })?;
        }
    }
    Some(points)
}

fn cad_points(r: Record, closed: bool, shift: V) -> Option<Vec<V>> {
    if r.kind() == 31 && matches!(r.len(), 96 | 394) {
        if let Some(run) = r.run(50).filter(|s| s.len > 0.) {
            return Some(vec![sub(run.start, shift), sub(run.end(), shift)]);
        }
    }
    if r.kind() == 48 && r.word(627) == 31 {
        if let Some(points) = view_chain(r, shift) {
            return Some(points);
        }
    }
    match r.kind() {
        67 => {
            let q = r.pair(95);
            return within(q, 100_000.0).then(|| vec![sub(q, shift)]);
        }
        33 | 75 => {
            let offset = if r.kind() == 33 && r.len() == 294 {
                246
            } else {
                50
            };
            let run = r.run(offset)?;
            let width = r.real(offset + 40);
            if !within(run.start, 100_000.0) || run.len <= 0.0 || !between(width, 0.001, 100_000.0)
            {
                return None;
            }
            let angle = (-run.dir.x).atan2(run.dir.y);
            return Some(footprint_points(sub(run.start, shift), angle, width, run.len).to_vec());
        }
        _ => {}
    }
    let line = r.kind() == 31;
    let n = if line { 1 } else { r.long(272) };
    if !(1..=8192).contains(&n) || 276 + 84 * n as i32 > r.len() {
        return None;
    }
    let mut points = Vec::with_capacity(n as usize + 1);
    let mut start = 276;
    let mut last = V::default();
    let mut style = r.first();
    for i in 0..n {
        if start + 84 > r.len() || (!line && r.word(start) != 31) {
            return None;
        }
        let pos = match style.filter(|style| style.kind() == 131) {
            Some(style) => r.offset(Some(style)) + style.len() + 25,
            None => start + 44,
        };
        let run = r.run(pos)?;
        if run.len <= 0.0 || (i != 0 && dist(run.start, last) > 0.01) {
            return None;
        }
        points.push(sub(run.start, shift));
        last = run.end();
        if i + 1 == n {
            break;
        }
        if let Some(current) = style {
            start = pos + 47;
            style = current.next();
        } else {
            start += (135..=183).step_by(16).find(|stride| {
                let next = start + stride;
                next + 24 <= r.len() && r.word(next) == 31 && r.byte(next + 23) == 254
            })?;
        }
    }
    if !closed {
        points.push(sub(last, shift));
    } else if points.len() < 3 || dist(sub(last, shift), points[0]) > 0.01 {
        return None;
    }
    Some(points)
}

impl BinaryPlanReader<'_> {
    fn dimension(&mut self, floor: usize, r: Record) -> bool {
        let Some((points, dir)) = dimension_points(r, self.shift) else {
            return false;
        };
        self.vertices += points.len();
        if self.vertices > MAX_VERTICES {
            return false;
        }
        let last = points.len() - 1;
        let mut o = self
            .plan
            .edit()
            .into_new_entity(c"dimensions", Some(&self.floors[floor].id));
        o.set_text(c"kind", c"linear");
        o.set_text(c"tool", c"manual");
        o.set_number(c"dir", dir.y.atan2(dir.x));
        o.set_number(c"offset", -r.real(454));
        o.set_point(c"a", points[0]);
        o.set_point(c"b", points[last]);
        set_points(&mut o, c"mid", &points[1..last]);
        true
    }

    /// Add an embedded picture to the plan's textures and return its id.
    fn picture(&mut self, r: Record, points: &[V]) -> Option<CString> {
        let n = self.plan.view().field(c"textures").count();
        if r.len() < 242 || n >= 256 {
            return None;
        }
        let len = r.long(226) as usize;
        if len > MAX_IMAGE_BYTES - self.image_bytes {
            return None;
        }
        let jpeg = r.slice(230, len).filter(|data| usable_jpeg(data))?;
        let mut picture = json::Owned::empty_object();
        if !embed_jpeg_bytes(picture.edit(), jpeg) {
            return None;
        }
        let id = c_string(format!("imported-image-{}", n + 1));
        let mut edit = picture.edit();
        edit.set_text(c"id", &id);
        edit.set_text(c"name", &c_string(format!("Imported picture {}", n + 1)));
        edit.set_number(c"width", dist(points[0], points[1]));
        edit.set_number(c"height", dist(points[0], points[3]));
        self.image_bytes += len;
        let mut plan = self.plan.edit();
        plan.default_array(c"textures");
        plan.field(c"textures").append_owned(picture);
        Some(id)
    }

    fn cad(&mut self, floor: usize, r: Record) -> bool {
        let closed = matches!(r.kind(), 33 | 52 | 75);
        let Some(points) = cad_points(r, closed, self.shift) else {
            return false;
        };
        self.vertices += points.len();
        if self.vertices > MAX_VERTICES {
            return false;
        }
        let mut picture = None;
        if r.kind() == 75 {
            picture = self.picture(r, &points);
            if picture.is_none() {
                return false;
            }
        }
        let mut o = self
            .plan
            .edit()
            .into_new_entity(c"cadShapes", Some(&self.floors[floor].id));
        if let Some(picture) = picture {
            o.set_text(c"imageId", &picture);
            o.set_flag(c"box", true);
        }
        let kind = match points.len() {
            1 => c"point",
            2 => c"line",
            _ => c"polyline",
        };
        o.set_text(c"kind", kind);
        o.set_flag(c"closed", closed);
        set_points(&mut o, c"pts", &points);
        if r.kind() == 48 && r.first().is_some() {
            o.set_text(c"arrowEnd", c"arrow");
        }
        true
    }
}

/* Roofs and stairs */

/// Inline segments are separate closed rings. A gap invalidates the profile.
fn outlines(r: Record, end: i32, shift: V, vertices: &mut usize) -> Option<Vec<Vec<V>>> {
    let mut rings: Vec<Vec<V>> = Vec::new();
    let mut child = r.first();
    let mut left = 0;
    let mut last = V::default();
    let mut i = 12;
    while i + 84 <= end {
        if r.word(i) != 31 {
            i += 1;
            continue;
        }
        while let Some(c) = child.filter(|&c| r.offset(Some(c)) + c.len() <= i) {
            child = c.next();
        }
        if child.is_some_and(|c| r.offset(Some(c)) <= i) {
            i += 1;
            continue;
        }
        let styled = child.filter(|&c| c.kind() == 131 && r.offset(Some(c)) == i + 19);
        let pos = if let Some(style) = styled {
            i + 19 + style.len() + 25
        } else if r.byte(i + 18) == 1 && r.long(i + 19) == 1 {
            i + 56
        } else {
            i + 44
        };
        let run = if pos + 40 <= end && r.byte(pos - 21) == 254 {
            r.run(pos)
        } else {
            None
        };
        let Some(run) = run else {
            i += 1;
            continue;
        };
        if left == 0 {
            left = r.long(i - 4);
            if !(3..=8192).contains(&left) {
                left = 0;
                i += 1;
                continue;
            }
            rings.push(Vec::new());
        } else if dist(last, run.start) > 0.01 {
            return None;
        }
        last = run.end();
        *vertices += 1;
        if *vertices > MAX_VERTICES {
            return None;
        }
        let ring = rings.last_mut()?;
        if run.len > 0.001 {
            ring.push(sub(run.start, shift));
        }
        left -= 1;
        if left == 0 && (ring.len() < 3 || dist(sub(last, shift), ring[0]) > 0.01) {
            return None;
        }
        i = pos + 40;
    }
    (left == 0 && !rings.is_empty()).then_some(rings)
}

/// The line a roof plane is built up from.
struct RoofBase {
    at: i32,
    run: Run,
    pitch: f64,
}

fn roof_base(r: Record, version: u32) -> Option<RoofBase> {
    let delta = if version >= 3500 { 76 } else { 68 };
    let stop = r.offset(r.children().find(|part| matches!(part.kind(), 50 | 93)));
    ((stop - 1024).max(33)..=stop - delta - 8)
        .rev()
        .find_map(|at| {
            if r.byte(at - 21) != 254
                || r.long(at - 20) != u32::MAX
                || !(1..=2).contains(&r.long(at + 64))
            {
                return None;
            }
            let run = r.run(at)?;
            let angle = r.real(at + delta);
            (run.len >= 0.01 && between(angle, 0.0, 4f64.atan())).then(|| RoofBase {
                at,
                run,
                pitch: (angle.tan() * 12_000_000.0).round() / 1_000_000.0,
            })
        })
}

struct RoofPlane {
    run: Run,
    pitch: f64,
    height: f64,
    /// The outline, then any holes.
    rings: Vec<Vec<V>>,
}

fn roof_plane(r: Record, version: u32, shift: V, vertices: &mut usize) -> Option<RoofPlane> {
    let base = roof_base(r, version)?;
    let mut height = r.real(base.at + 56);
    if version >= 3500 {
        height += r.real(base.at + 68);
    }
    if !(height.abs() <= 100_000.0) {
        return None;
    }
    let mut rings = outlines(r, base.at - 25, shift, vertices)?;
    let outer = &mut rings[0];
    let next = outer.iter().cycle().skip(1);
    let area = outer
        .iter()
        .zip(next)
        .fold(0.0, |area, (&a, &b)| area + cross(a, b));
    if area.abs() <= 0.02 {
        return None;
    }
    if area < 0.0 {
        outer.reverse();
    }
    Some(RoofPlane {
        run: base.run,
        pitch: base.pitch,
        height,
        rings,
    })
}

/// A rectangular landing between flights.
struct Landing {
    center: V,
    dir: V,
    width: f64,
    len: f64,
    rise: f64,
}

fn landing(r: Record, shift: V, vertices: &mut usize) -> Option<Landing> {
    let rise = r.real(r.len() - 26);
    if !between(rise, 1.0, 600.0) {
        return None;
    }
    let rings = outlines(r, r.offset(r.child(93)), shift, vertices)?;
    let &[a, b, c, d] = rings[0].as_slice() else {
        return None;
    };
    let width = dist(a, b);
    let len = dist(a, d);
    if !between(width, 12.0, 240.0)
        || !between(len, 12.0, 1200.0)
        || (width - dist(c, d)).abs() > 0.01
        || (len - dist(b, c)).abs() > 0.01
        || (dist(a, c) - dist(b, d)).abs() > 0.01
    {
        return None;
    }
    Some(Landing {
        center: mul(add(a, c), 0.5),
        dir: unit(sub(d, a)),
        width,
        len,
        rise,
    })
}

struct Flight {
    start: V,
    dir: V,
    steps: i32,
    run: f64,
    width: f64,
    riser: f64,
    bottom: f64,
}

/// A flight is stored as straight runs of steps that must line up, followed by
/// its overall size at one of a few distances.
fn flight(r: Record) -> Option<Flight> {
    const SEARCH: i32 = 65536;
    let mut steps = 0;
    let mut run = 0.0;
    let mut start = V::default();
    let mut dir = V::default();
    for (lo, hi) in r.spans().take_while(|&(lo, _)| lo <= SEARCH) {
        let mut i = lo + 25;
        while i + 47 <= hi.min(SEARCH) {
            let n = r.word(i + 45);
            let part = if r.byte(i - 21) == 254
                && r.byte(i + 40) == 1
                && r.long(i + 41) == 4
                && (1..=79).contains(&n)
            {
                r.run(i)
                    .filter(|part| between(part.len, f64::from(4 * n), f64::from(30 * n)))
            } else {
                None
            };
            let Some(part) = part else {
                i += 1;
                continue;
            };
            if steps == 0 {
                start = part.start;
                dir = part.dir;
            } else if dist(part.start, add(start, mul(dir, run))) > 0.01
                || dist(part.dir, dir) > 1e-5
            {
                return None;
            }
            steps += n;
            run += part.len;
            i += 47;
        }
    }
    if !(1..=79).contains(&steps) {
        return None;
    }
    let count = f64::from(steps);
    for (lo, hi) in r.spans().filter(|&(lo, _)| lo >= 100) {
        for p in [lo + 4, lo + 17] {
            for at in [p + 149, p + 150] {
                if at + 26 > hi || r.word(at) != steps {
                    continue;
                }
                let width = r.real(p);
                let top = r.real(p + 8);
                let bottom = r.real(p + 16);
                let riser = r.real(at + 2);
                if between(width, 12.0, 240.0)
                    && between(riser, 1.0, 20.0)
                    && (count + 1.0) * riser <= 600.0
                    && bottom.abs() <= 100_000.0
                    && (run - r.real(at - 8) * count).abs() < 0.01
                    && (top - bottom - count * riser).abs() < 0.01
                {
                    return Some(Flight {
                        start,
                        dir,
                        steps,
                        run,
                        width,
                        riser,
                        bottom,
                    });
                }
            }
        }
    }
    None
}

struct StairShape {
    pos: V,
    dir: V,
    width: f64,
    rise: f64,
    landing: bool,
}

impl BinaryPlanReader<'_> {
    fn roof(&mut self, floor: usize, r: Record) -> bool {
        let version = self.report.version;
        let Some(plane) = roof_plane(r, version, self.shift, &mut self.vertices) else {
            return false;
        };
        let pitch = plane.pitch;
        let settings = self.plan.view().field(c"settings");
        let thickness = settings.number(c"roofThickness", 8.0) * 1f64.hypot(pitch / 12.0);
        let rafter = settings.number(c"rafterDepth", 7.25);
        let material = settings
            .text(if pitch < 2.0 {
                c"lowSlopeMaterial"
            } else {
                c"roofMaterial"
            })
            .to_owned();
        let storey = &self.floors[floor];
        let mut o = self
            .plan
            .edit()
            .into_new_entity(c"roofPlanes", Some(&storey.id));
        set_points(&mut o, c"outline", &plane.rings[0]);
        if plane.rings.len() > 1 {
            o.default_array(c"cutouts");
            let mut cutouts = o.field(c"cutouts");
            for ring in &plane.rings[1..] {
                cutouts.append_owned(owned_ring(ring.iter().copied()));
            }
        }
        let a = sub(plane.run.start, self.shift);
        o.set_point(c"baseA", a);
        o.set_point(c"baseB", add(a, mul(plane.run.dir, plane.run.len)));
        o.set_point(c"up", perp(plane.run.dir));
        o.set_number(c"baseHeight", plane.height + storey.rise());
        o.set_number(c"pitch", pitch);
        o.set_number(c"thickness", thickness);
        o.set_number(c"rafterDepth", rafter);
        o.set_text(c"framing", c"rafters");
        o.set_flag(c"auto", false);
        o.set_text(c"material", &material);
        true
    }

    fn add_stair(&mut self, floor: usize, s: &StairShape) -> PlanEdit<'_> {
        let mut o = self
            .plan
            .edit()
            .into_new_entity(c"stairs", Some(&self.floors[floor].id));
        let type_ = if s.landing { c"landing" } else { c"straight" };
        o.set_text(c"type", type_);
        o.set_number(c"tread", 0.0);
        o.set_number(c"nosing", if s.landing { 0.0 } else { 1.0 });
        o.set_flag(c"railLeft", !s.landing);
        o.set_flag(c"railRight", !s.landing);
        o.set_text(c"railStyle", c"balusters");
        o.set_number(c"railHeight", 36.0);
        o.set_text(c"stringers", c"closed");
        o.set_xy(s.pos);
        o.set_number(c"rotation", s.dir.x.atan2(-s.dir.y));
        o.set_number(c"width", s.width);
        o.set_number(c"rise", s.rise);
        o
    }

    fn landing(&mut self, floor: usize, r: Record) -> bool {
        let Some(landing) = landing(r, self.shift, &mut self.vertices) else {
            return false;
        };
        let shape = StairShape {
            pos: landing.center,
            dir: landing.dir,
            width: landing.width,
            rise: landing.rise,
            landing: true,
        };
        self.add_stair(floor, &shape)
            .set_number(c"length", landing.len);
        true
    }

    fn flight(&mut self, floor: usize, r: Record) -> bool {
        let Some(flight) = flight(r) else {
            return false;
        };
        let risers = f64::from(flight.steps + 1);
        let bottom = flight.bottom + self.floors[floor].rise();
        let shape = StairShape {
            pos: sub(flight.start, self.shift),
            dir: flight.dir,
            width: flight.width,
            rise: flight.riser * risers,
            landing: false,
        };
        let mut o = self.add_stair(floor, &shape);
        o.set_number(c"risers", risers);
        o.set_number(c"tread", flight.run / f64::from(flight.steps));
        o.set_number(c"bottom", bottom);
        true
    }
}

/* Floors */

/// Room heights seen on a floor, counted in eighths of an inch.
struct Heights {
    counts: Vec<u16>,
    best: usize,
}

impl Heights {
    fn add(&mut self, height: f64) {
        let h = (8.0 * height).round() as usize;
        if h == 0 || h >= self.counts.len() {
            return;
        }
        self.counts[h] += 1;
        if self.counts[h] > self.counts[self.best] {
            self.best = h;
        }
    }
}

impl<'a> BinaryPlanReader<'a> {
    /// Read the elevation and ceiling height where their position is known.
    fn floor_header(&self, r: Record) -> (f64, f64) {
        let header = match self.report.version {
            FORMAT_2994 => 295,
            3589 => 477,
            _ => return (f64::NAN, 0.0),
        };
        if r.offset(r.first()) < header + 17 {
            return (f64::NAN, 0.0);
        }
        let z = r.real(header);
        let h = r.real(header + 9);
        (
            if z.abs() <= 100_000.0 { z } else { f64::NAN },
            if between(h, 36.0, 600.0) { h } else { 0.0 },
        )
    }

    /// Read the geometry of a roof or stair to find the drawing's extents.
    fn measure(&mut self, r: Record, limits: &mut Bounds) -> bool {
        let vertices = &mut self.vertices;
        match r.kind() {
            46 => flight(r).map(|f| grow(limits, f.start)),
            47 => landing(r, V::default(), vertices).map(|l| grow(limits, l.center)),
            _ => roof_plane(r, self.report.version, V::default(), vertices).map(|plane| {
                for &p in &plane.rings[0] {
                    grow(limits, p);
                }
            }),
        }
        .is_some()
    }

    fn collect_floor(&mut self, fl: Record<'a>, limits: &mut Bounds) -> Result<(), Failure> {
        let is_2994 = self.report.version == FORMAT_2994;
        let first_wall = self.walls.len();
        let (z, header_height) = self.floor_header(fl);
        let mut populated = false;
        let mut rejected = Vec::new();
        let mut heights = Heights {
            counts: vec![0; 4801],
            best: 0,
        };
        for r in fl.children() {
            self.items += 1;
            if self.items > MAX_ITEMS {
                return Err(too_large());
            }
            match r.kind() {
                6 => {
                    let line = r.child(31);
                    let run = line.and_then(|line| line.run(50));
                    let (Some(line), Some(run)) = (line, run.filter(|run| run.len >= 1.0)) else {
                        skip(self.report, 6);
                        continue;
                    };
                    if self.walls.len() >= MAX_WALLS {
                        return Err(too_large());
                    }
                    let ends = [run.start, run.end()];
                    grow(limits, ends[0]);
                    grow(limits, ends[1]);
                    self.walls.push(Wall {
                        record: r,
                        run,
                        ends,
                        definition: find_type(&self.definitions, r, line),
                    });
                    populated = true;
                }
                23 => heights.add(room_info(r, is_2994).height),
                46 | 47 | 50 => {
                    let found = self.measure(r, limits);
                    if self.vertices > MAX_VERTICES {
                        return Err(too_large());
                    }
                    if found {
                        populated = true;
                    } else {
                        skip(self.report, r.kind());
                        rejected.push(r.index);
                    }
                }
                15 | 21 | 25 | 123 => populated = true,
                24 | 31 | 33 | 48 | 52 | 67 | 75 | 320 if is_2994 => populated = true,
                _ => {}
            }
        }
        if !populated {
            return Ok(());
        }
        if self.floors.len() >= MAX_FLOORS {
            return Err(too_large());
        }
        let height = if header_height != 0.0 {
            header_height
        } else if heights.best != 0 {
            heights.best as f64 / 8.0
        } else {
            108.0
        };
        self.floors.push(Storey {
            record: fl,
            rejected,
            id: CString::default(),
            elevation: 0.0,
            z,
            height,
            walls: first_wall..self.walls.len(),
            placed: 0..0,
        });
        Ok(())
    }

    fn collect_floors(&mut self, file: Record<'a>) -> Result<(), Failure> {
        let mut limits = Bounds::default();
        for r in file.children() {
            if r.kind() == 50 && !self.pitch.is_finite() {
                if let Some(base) = roof_base(r, self.report.version) {
                    self.pitch = base.pitch;
                }
            } else if r.kind() == 30 {
                self.collect_floor(r, &mut limits)?;
            }
        }
        self.vertices = 0;
        if self.floors.is_empty() {
            return Err(if self.report.skipped != 0 {
                nothing_found()
            } else {
                wide_str!("No readable floors found. Choose a binary .plan file.")
            });
        }
        if limits.valid && !within(mul(add(limits.lo, limits.hi), 0.5), 12_000.0) {
            let foot = |x: f64| (x / 12.0 + 0.5).floor() * 12.0;
            self.shift = v(foot(limits.lo.x), foot(limits.lo.y));
        }
        self.report.shifted = length(self.shift) > 0.0;
        Ok(())
    }

    fn levels(&mut self) {
        let first = &self.floors[0];
        let foundations = self.walls[first.walls.clone()]
            .iter()
            .filter_map(|wall| wall.definition)
            .filter(|&t| self.definitions[t].kind == c"foundation")
            .count();
        let basement = self.floors.len() >= 2
            && ((first.z < 0.0 && self.floors[1].z == 0.0) || foundations * 2 > first.walls.len());

        let mut gaps = vec![12.0];
        gaps.extend(self.floors.windows(2).map(|pair| {
            let gap = pair[1].z - pair[0].z - pair[0].height;
            if between(gap, 0.001, 100.0) {
                gap
            } else {
                12.0
            }
        }));
        for i in 1..self.floors.len() {
            let below = &self.floors[i - 1];
            self.floors[i].elevation = below.elevation + below.height + gaps[i];
        }
        if basement {
            let ground = self.floors[1].elevation;
            for floor in &mut self.floors {
                floor.elevation -= ground;
            }
        }
        for (i, (floor, gap)) in self.floors.iter_mut().zip(gaps).enumerate() {
            let below = basement && i == 0;
            let name = if below {
                c"Basement".to_owned()
            } else {
                c_string(format!("Floor {}", i + 1 - usize::from(basement)))
            };
            floor.id = c_string(format!("L{}", i + 1));
            let mut o = self.plan.edit().into_new_entity(c"levels", None);
            o.set_text(c"id", &floor.id);
            o.set_text(c"name", &name);
            o.set_text(c"kind", if below { c"basement" } else { c"floor" });
            o.set_number(c"floorThickness", gap);
            o.set_number(c"height", floor.height);
            o.set_number(c"elevation", floor.elevation);
        }
        let ceiling = self.floors[usize::from(basement)].height;
        self.plan
            .edit()
            .into_field(c"settings")
            .set_number(c"ceilingHeight", ceiling);
    }

    fn base_molding(&mut self, r: Record) -> bool {
        let name = r.child(122).and_then(|profile| profile.string(12, 120));
        let width = r.real(40);
        let height = r.real(48);
        if name != Some(c"Default Base Molding")
            || !(width > 0.0 && width < 12.0 && height > 0.0 && height < 48.0)
        {
            return false;
        }
        let mut settings = self.plan.edit().into_field(c"settings");
        let mut m = settings.field(c"moldings");
        let current = m.view();
        if !current.field(c"baseWidth").is_null() {
            if current.num(c"baseWidth") != width || current.num(c"baseHeight") != height {
                self.report.molding_varies = true;
            }
            return true;
        }
        m.set_text(c"baseProfile", c"base-flat");
        m.set_number(c"baseWidth", width);
        m.set_number(c"baseHeight", height);
        m.set_text(c"chairRailIn", c"none");
        m.set_text(c"crownIn", c"none");
        true
    }

    fn furnishings(&mut self, floor: usize) -> Result<(), Failure> {
        for i in self.floors[floor].walls.clone() {
            let wall = self.walls[i];
            for r in wall.record.children() {
                if !matches!(r.kind(), 9 | 10 | 55) {
                    continue;
                }
                self.items += 1;
                if self.items > MAX_ITEMS {
                    return Err(too_large());
                }
                if !self.opening(floor, wall.run, r) {
                    skip(self.report, r.kind());
                }
            }
        }
        let is_2994 = self.report.version == FORMAT_2994;
        for r in self.floors[floor].record.children() {
            if self.floors[floor].rejected.binary_search(&r.index).is_ok() {
                continue;
            }
            let ok = match r.kind() {
                6 | 23 | 25 => continue,
                15 | 123 => self.box_item(floor, r),
                21 => self.electrical(floor, r),
                46 => self.flight(floor, r),
                47 => self.landing(floor, r),
                50 => self.roof(floor, r),
                24 => is_2994 && self.dimension(floor, r),
                31 | 33 | 48 | 52 | 67 | 75 => is_2994 && self.cad(floor, r),
                93 => is_2994 && self.base_molding(r),
                320 => is_2994 && self.rich_text(floor, r),
                _ => false,
            };
            if !ok {
                skip(self.report, r.kind());
            } else {
                match r.kind() {
                    15 => self.report.cabinets += 1,
                    21 => self.report.electrical += 1,
                    46 => self.report.flights += 1,
                    47 => self.report.landings += 1,
                    123 => self.report.fixtures += 1,
                    _ => {}
                }
            }
            if self.vertices > MAX_VERTICES {
                return Err(too_large());
            }
        }
        Ok(())
    }
}

/* Stairs rebuilt from their marks */

/// A wall across the way off a stair, with any opening that is already there.
struct ExitWall {
    id: CString,
    thickness: f64,
    height: f64,
    offset: f64,
    distance: f64,
    beyond: i32,
    filled: bool,
}

#[derive(Clone, Copy, Default)]
struct Marks {
    n: i32,
    sign: i32,
    up: V,
    down: V,
}

impl<'a> BinaryPlanReader<'a> {
    /// Check the walls on both sides of a landing, and how wide a passage
    /// through them can be. Nothing has changed if either does not fit.
    fn exit_walls(
        &self,
        upper: &DetectedFaces,
        room: usize,
        top: V,
        dir: V,
        width: f64,
    ) -> Option<([ExitWall; 2], f64)> {
        const NAMES: &str =
            "~stairs~|~stair~|~stairwell~|~landing~|~hall~|~hallway~|~corridor~|~bridge~";
        upper.quad(room)?;
        let tag = upper.tag(room, &self.plan);
        if !tag.is_null() && !matches(tag.text(c"name").to_bytes(), NAMES) {
            return None;
        }
        let plan = self.plan.view();
        let mut ends = Vec::with_capacity(2);
        let mut clear = width;
        for e in upper.sides(room) {
            let walls = plan.field(c"walls");
            let w = walls.at(walls.child_index(e.wall)?);
            let a = w.point(c"a");
            let u = unit(w.direction());
            let alignment = dot(u, dir).abs();
            let side = alignment > 0.9999;
            if w.is(c"kind", c"divider") {
                return None;
            }
            let (s0, s1) = (dist(a, e.a), dist(a, e.b));
            let (s0, s1) = if s1 < s0 { (s1, s0) } else { (s0, s1) };
            let mut existing = None;
            for o in plan.field(c"openings").children() {
                if !o.is(c"wallId", w.id()) {
                    continue;
                }
                let pos = o.num(c"offset");
                let half = o.num(c"width") / 2.0;
                let window = o.is(c"kind", c"window");
                if pos + half <= s0 || pos - half >= s1 || (side && window) {
                    continue;
                }
                if side
                    || existing.is_some()
                    || window
                    || o.num(c"sill") > 0.0
                    || o.num(c"height") < 78.0
                {
                    return None;
                }
                existing = Some(o);
            }
            if side {
                continue;
            }
            let type_ = plan.field(c"wallTypes").find_id(w.text(c"typeId"));
            let kind = w.text(c"kind");
            if alignment > 0.01
                || ends.len() >= 2
                || !(kind.is_empty() || kind == c"wall")
                || !type_.is(c"use", c"interior")
            {
                return None;
            }
            let off = cross(sub(top, a), dir) / cross(u, dir);
            if (s1 - s0 - width).abs() > 12.0 || (off - (s0 + s1) / 2.0).abs() > 4.0 {
                return None;
            }
            let thickness = w.num(c"thickness");
            let height = w.num(c"height");
            let room_here = if let Some(o) = existing {
                o.num(c"width") - 2.0 * (o.num(c"offset") - off).abs()
            } else if height < 80.0 {
                return None;
            } else {
                2.0 * (off - s0).min(s1 - off) - thickness - 2.0
            };
            clear = clear.min(room_here);
            ends.push(ExitWall {
                id: w.id().to_owned(),
                thickness,
                height,
                offset: off,
                distance: dot(sub(w.along(off), top), dir),
                beyond: if e.left == room as i32 {
                    e.right
                } else {
                    e.left
                },
                filled: existing.is_some(),
            });
        }
        let mut ends: [ExitWall; 2] = ends.try_into().ok()?;
        if clear < 32.0 - 1e-6 {
            return None;
        }
        if ends[0].distance > ends[1].distance {
            ends.swap(0, 1);
        }
        let other = usize::try_from(ends[1].beyond).ok()?;
        let fits = ends[0].distance.abs() <= ends[0].thickness / 2.0 + 6.0
            && between(ends[1].distance, 30.0, (width * 2.5).min(120.0))
            && other != room
            && !upper.tag(other, &self.plan).is(c"type", c"open-below");
        fits.then_some((ends, clear))
    }

    fn passages(&mut self, upper: &DetectedFaces, room: usize, top: V, dir: V, width: f64) {
        let Some((ends, clear)) = self.exit_walls(upper, room, top, dir, width) else {
            return;
        };
        for end in ends.iter().filter(|end| !end.filled) {
            let mut o = self.plan.edit().into_new_entity(c"openings", None);
            o.set_text(c"wallId", &end.id);
            o.set_text(c"kind", c"opening");
            o.set_text(c"style", c"opening-wrapped");
            o.set_number(c"offset", end.offset);
            o.set_number(c"width", (clear + 1e-6).floor());
            o.set_number(c"height", end.height.min(84.0));
            o.set_number(c"sill", 0.0);
            self.report.passages += 1;
        }
    }

    /// Whether a wall of the upper floor stands in the way without an opening.
    fn exit_blocked(&self, floor: usize, top: V, axis: V) -> bool {
        let walls = self.plan.view().field(c"walls");
        let openings = self.plan.view().field(c"openings");
        self.floors[floor].placed.clone().any(|i| {
            let w = walls.at(i);
            if w.is(c"kind", c"divider") || dot(unit(w.direction()), axis).abs() > 0.1 {
                return false;
            }
            let a = w.point(c"a");
            let q = closest(top, a, w.point(c"b"));
            if dist(top, q) > w.num(c"thickness") / 2.0 + 6.0 {
                return false;
            }
            let off = dist(a, q);
            !openings.children().any(|o| {
                o.is(c"wallId", w.id())
                    && !o.is(c"kind", c"window")
                    && o.num(c"sill") == 0.0
                    && (o.num(c"offset") - off).abs() < o.num(c"width") / 2.0
            })
        })
    }

    /// Fit a straight flight to a room that holds one UP and one DN mark.
    fn marked_stair(
        &mut self,
        floor: usize,
        lower: &DetectedFaces,
        upper: &mut DetectedFaces,
        room: usize,
        marks: Marks,
    ) {
        let (up, down) = (marks.up, marks.down);
        let Some(p) = lower.quad(room) else {
            return;
        };
        let mut axis = V::default();
        for i in 0..4 {
            let edge = sub(p[(i + 1) % 4], p[i]);
            let next = sub(p[(i + 2) % 4], p[(i + 1) % 4]);
            if dot(unit(edge), unit(next)).abs() > 0.01 {
                return;
            }
            if length(edge) > length(axis) {
                axis = edge;
            }
        }
        let sign = if dot(axis, sub(down, up)) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let axis = mul(unit(axis), sign);
        let across = perp(axis);
        let empty = (f64::INFINITY, f64::NEG_INFINITY);
        let span = |(lo, hi): (f64, f64), x: f64| (lo.min(x), hi.max(x));
        let (left, right) = p.iter().map(|&q| dot(q, across)).fold(empty, span);
        let (start, end) = lower
            .sides(room)
            .flat_map(|e| [dot(e.a, axis), dot(e.b, axis)])
            .fold(empty, span);
        let width = right - left;
        let run = end - start;
        if !between(width, 24.0, 96.0)
            || !between(run, 1.5 * width, 480.0)
            || dot(up, axis) > start + 0.4 * run
            || dot(down, axis) < start + 0.6 * run
            || dot(sub(up, down), across).abs() > width / 3.0
        {
            return;
        }
        let rise = self.floors[floor + 1].elevation - self.floors[floor].elevation;
        let fewest = (rise / 7.75).ceil();
        let steps = fewest
            .max((rise / 6.75).round())
            .min((run / 10.0).floor() + 1.0);
        if fewest < 2.0 || steps < fewest || run / (steps - 1.0) > 18.0 {
            return;
        }
        let base = add(mul(axis, start), mul(across, (left + right) / 2.0));
        let top = add(base, mul(axis, run));
        let Some(arrival) = upper.arrival(top) else {
            return;
        };
        let shape = StairShape {
            pos: base,
            dir: axis,
            width,
            rise,
            landing: false,
        };
        let mut o = self.add_stair(floor, &shape);
        o.unset(c"rise");
        o.set_number(c"risers", steps);
        o.set_number(c"tread", run / (steps - 1.0));
        o.set_flag(c"reconstructed", true);
        o.set_flag(c"autoStairwell", true);
        o.set_text(c"displayAbove", c"always");
        self.report.rebuilt_stairs += 1;
        self.passages(upper, arrival, top, axis, width);
        if self.exit_blocked(floor + 1, top, axis) {
            self.report.blocked += 1;
        }
    }

    fn rebuild_stairs(
        &mut self,
        floor: usize,
        lower: &mut DetectedFaces,
        upper: &mut DetectedFaces,
    ) {
        if lower.limited() || upper.limited() {
            return;
        }
        let level = &self.floors[floor].id;
        let plan = self.plan.view();
        let drawn = plan
            .field(c"stairs")
            .children()
            .any(|s| s.is(c"levelId", level) && s.is(c"type", c"straight"));
        if drawn {
            return;
        }
        let before = self.report.rebuilt_stairs;
        let (mut up, mut down) = (0, 0);
        let mut marks = vec![Marks::default(); lower.rooms().len()];
        for note in plan.field(c"annotations").children() {
            if !note.is(c"levelId", level) {
                continue;
            }
            let sign = stair_mark(note.text(c"text").to_bytes());
            if sign == 0 {
                continue;
            }
            if sign > 0 {
                up += 1;
            } else {
                down += 1;
            }
            let p = add(note.point(c"at"), v(0.0, note.num(c"size") / 2.0));
            let Some(mark) = lower.room_at(p).and_then(|room| marks.get_mut(room)) else {
                continue;
            };
            mark.n += 1;
            mark.sign += sign;
            if sign > 0 {
                mark.up = p;
            } else {
                mark.down = p;
            }
        }
        for (room, &mark) in marks.iter().enumerate() {
            if mark.n == 2 && mark.sign == 0 {
                self.marked_stair(floor, lower, upper, room, mark);
            }
        }
        if up != 0 && down != 0 {
            self.report.unresolved += up + down - 2 * (self.report.rebuilt_stairs - before);
        }
    }

    /* The whole plan */

    /// A detail import only reads records directly on a floor. A nested
    /// line can be a wall axis or part of an object, not a drawing line.
    /// Accept geometry with a validated direction and length, or complete
    /// rich-text paragraphs, even if building records use another version.
    /// Points and embedded pictures have less structure, so keep them tied
    /// to the format with a known record layout.
    fn detail_floors(&mut self, file: Record<'a>) -> Result<(), Failure> {
        self.plan.edit().replace_object(c"settings");
        self.plan
            .edit()
            .replace(c"levels", json::Owned::empty_array());
        let floors = || file.children().filter(|r| r.kind() == 30);
        let views = floors().flat_map(|f| f.children()).filter(|view| {
            view.kind() == 79
                && view
                    .children()
                    .any(|r| matches!(r.kind(), 25 | 31 | 33 | 48 | 52 | 320))
        });
        for record in floors().chain(views) {
            if self.floors.len() >= MAX_FLOORS {
                return Err(too_large());
            }
            let (z, height) = self.floor_header(record);
            self.floors.push(Storey {
                record,
                rejected: Vec::new(),
                id: CString::default(),
                elevation: 0.,
                z,
                height: if height == 0. { 108. } else { height },
                walls: 0..0,
                placed: 0..0,
            });
        }
        if self.floors.is_empty() {
            return Err(wide_str!(
                "No readable floors found. Choose a binary .plan file."
            ));
        }
        self.levels();
        for floor in 0..self.floors.len() {
            let record = self.floors[floor].record;
            if record.kind() == 79 {
                let name = detail_view_name(record)
                    .unwrap_or_else(|| c_string(format!("Detail view {}", floor + 1)));
                let mut level = self.plan.edit().into_field(c"levels").into_at(floor as i32);
                level.set_text(c"name", &name);
                level.set_flag(c"detailView", true);
            }
            for r in record.children() {
                if !matches!(r.kind(), 25 | 31 | 33 | 48 | 52 | 67 | 75 | 320) {
                    continue;
                }
                self.items += 1;
                if self.items > MAX_ITEMS {
                    return Err(too_large());
                }
                match r.kind() {
                    25 if self.report.version == 4122 && r.len() > 420 => {
                        let pos = r.pair(246);
                        if within(pos, 100_000.) {
                            if let Some(text) = r.string(419, 4096).or_else(|| labels(r, 388).1) {
                                self.note(floor, pos, text, 0.);
                            }
                        }
                    }
                    25 => {
                        let pos = r.pair(50);
                        let layer = r.long(42) as i32;
                        if layer != 0 && layer != -3 && within(pos, 50_000.) {
                            if let Some(name) = labels(r, 72).1 {
                                self.note(floor, pos, name, 0.);
                            }
                        }
                    }
                    320 => {
                        self.rich_text(floor, r);
                    }
                    67 | 75 if self.report.version != FORMAT_2994 => {}
                    _ => {
                        self.cad(floor, r);
                    }
                }
                if self.vertices > MAX_VERTICES {
                    return Err(too_large());
                }
            }
        }
        Ok(())
    }

    fn convert(&mut self, template: json::Owned) -> Result<bool, Failure> {
        self.plan = template;
        self.plan
            .edit()
            .replace(c"levels", json::Owned::empty_array());
        let mut settings = self.plan.edit().into_field(c"settings");
        settings.set_flag(c"autoRoof", false);
        if self.pitch.is_finite() {
            settings.set_number(c"roofPitch", self.pitch);
        }
        settings.set_number(c"floorThickness", 12.0);
        self.levels();
        for floor in 0..self.floors.len() {
            self.build_walls(floor)?;
            self.furnishings(floor)?;
        }
        self.set_defaults();
        let mut previous: Option<DetectedFaces> = None;
        for floor in 0..self.floors.len() {
            let mut current = DetectedFaces::detect_floor(&mut self.plan, &self.floors[floor].id);
            self.room_labels(floor, &mut current);
            if let Some(previous) = &mut previous {
                self.rebuild_stairs(floor - 1, previous, &mut current);
            }
            previous = Some(current);
        }
        let plan = self.plan.view();
        let contents = [
            c"walls",
            c"objects",
            c"stairs",
            c"annotations",
            c"cadShapes",
            c"dimensions",
            c"roofPlanes",
        ];
        if contents.iter().all(|name| plan.field(name).count() == 0) {
            return Err(nothing_found());
        }
        Ok(plan.field(c"roofPlanes").count() == 0
            && self.pitch.is_finite()
            && !self.walls.is_empty())
    }
}

// A counted view title precedes the layer-set name. Look only at
// the header, so text from a child annotation cannot become the title.
fn detail_view_name(r: Record) -> Option<CString> {
    let end = r
        .first()
        .map_or(r.len(), |child| r.offset(Some(child)))
        .min(1800);
    let mut candidates = Vec::new();
    for offset in 8..end {
        let Some(name) = r.string(offset, 240) else {
            continue;
        };
        let tail = offset + 5 + name.to_bytes().len() as i32;
        if tail > end || name.to_bytes().len() < 2 {
            continue;
        }
        if offset >= 12 && r.long(offset - 4) == u32::MAX && offset < 650 {
            return Some(c_string(name.to_string_lossy().trim().to_string()));
        }
        if r.string(tail + 33, 256).is_some() || r.string(tail + 32, 256).is_some() {
            candidates.push((offset, name))
        }
    }
    let (_, name) = candidates
        .iter()
        .find(|(offset, _)| *offset >= 300)
        .or_else(|| candidates.last())?;
    Some(c_string(name.to_string_lossy().trim().to_string()))
}

/* File header */

/// Copy text without surrounding spaces, or control characters, to fit `out`.
fn header_value(s: &CStr, out: &mut [u16]) {
    let s = s.to_bytes();
    let s = &s[s.iter().take_while(|&&b| space(b)).count()..];
    let s = &s[..s.len().min(out.len() - 1)];
    let n = s.iter().rposition(|&b| b > 32).map_or(0, |i| i + 1);
    for (unit, &b) in out.iter_mut().zip(&s[..n]) {
        *unit = b.max(32).into();
    }
    out[n] = 0;
}

struct Metadata<'a> {
    /// Where the records start.
    end: i32,
    path: Option<&'a CStr>,
    product: Option<&'a CStr>,
    build: Option<&'a CStr>,
}

/// Read the list of names and values before the records. Some versions have
/// none. Details of the last save replace those of the first.
fn metadata(file: Bytes<'_>, start: i32) -> Option<Metadata<'_>> {
    let count = file.long(start);
    if !(1..=64).contains(&count) {
        return None;
    }
    let mut pos = start + 4;
    let mut next = |limit: u32| {
        let text = file.string(pos, limit)?;
        pos += 5 + text.to_bytes().len() as i32;
        Some(text)
    };
    let (mut path, mut product, mut build) = (None, None, None);
    for _ in 0..count {
        let key = next(128)?.to_bytes();
        let value = next(512)?;
        let key = &key[key.iter().take_while(|&&b| space(b)).count()..];
        let last = starts(key, b"Last Save ");
        if !last && !starts(key, b"First Save ") {
            continue;
        }
        let key = &key[if last { 10 } else { 11 }..];
        let n = key.iter().rposition(|&b| b != b':' && !space(b));
        let key = &key[..n.map_or(0, |i| i + 1)];
        for (name, field) in [
            ("File Path", &mut path),
            ("Product", &mut product),
            ("Build", &mut build),
        ] {
            if (last || field.is_none()) && key.eq_ignore_ascii_case(name.as_bytes()) {
                *field = Some(value);
            }
        }
    }
    Some(Metadata {
        end: pos,
        path,
        product,
        build,
    })
}

fn is_layout(path: &CStr) -> bool {
    let path = path.to_bytes();
    let extension = path.iter().rposition(|&b| b == b'.').map(|i| &path[i..]);
    extension
        .is_some_and(|s| starts(s, b".layout") && s[7..].iter().all(|b| b" \r\t\n".contains(b)))
}

fn blank_report() -> PlanImportReport {
    PlanImportReport {
        version: 0,
        skipped: 0,
        fitted: 0,
        rebuilt_roofs: 0,
        rebuilt_stairs: 0,
        passages: 0,
        walls: 0,
        custom_types: 0,
        unknown_types: 0,
        cabinets: 0,
        fixtures: 0,
        electrical: 0,
        unresolved: 0,
        rooms: 0,
        flights: 0,
        landings: 0,
        omitted: [0; 24],
        blocked: 0,
        shifted: false,
        molding_varies: false,
        product: [0; 128],
        build: [0; 64],
        error: null_mut(),
    }
}

struct ImportedDrawing {
    drawing: json::Owned,
    needs_roof: bool,
    /// The key of the detail view on each level, when only details are read.
    views: Vec<Option<ViewKey>>,
    /// The level for each floor number that a layout can name.
    floors: Vec<(i32, CString)>,
    shift: V,
    /// True for a layout, which can only be read for its details.
    sheet: bool,
}

fn import(
    bytes: &[u8],
    report: &mut PlanImportReport,
    library: PlanRef<'_>,
) -> Result<ImportedDrawing, Failure> {
    decode_drawing(bytes, report, library, false)
}

fn decode_drawing(
    bytes: &[u8],
    report: &mut PlanImportReport,
    library: PlanRef<'_>,
    details_only: bool,
) -> Result<ImportedDrawing, Failure> {
    let file = Bytes(bytes);
    if bytes.len() < 16 || !bytes.starts_with(&[1, 0xca]) {
        return Err(wide_str!("Choose a valid binary .plan file."));
    }
    if bytes.len() > MAX_BYTES {
        return Err(too_large());
    }
    report.version = file.long(2);
    let thumbnail = file.long(6) as usize;
    if thumbnail > bytes.len() - 10 {
        return Err(wide_str!("This .plan file is truncated."));
    }
    let mut start = 10 + thumbnail as i32;
    let mut sheet = false;
    if let Some(header) = metadata(file, start) {
        start = header.end;
        sheet = header.path.is_some_and(is_layout);
        if let Some(product) = header.product {
            header_value(product, &mut report.product);
        }
        if let Some(build) = header.build {
            header_value(build, &mut report.build);
        }
    }
    let items = index_records(bytes, start as usize, report.version)?;
    let mut reader = BinaryPlanReader {
        report,
        library,
        plan: json::Owned::empty_object(),
        definitions: if details_only {
            Vec::new()
        } else {
            wall_types(&items)
        },
        custom: Vec::new(),
        uses: HashMap::new(),
        walls: Vec::new(),
        floors: Vec::new(),
        items: 0,
        vertices: 0,
        image_bytes: 0,
        shift: V::default(),
        pitch: f64::NAN,
    };
    let root = Record {
        items: &items,
        index: 0,
    };
    if details_only {
        reader.detail_floors(root)?;
        let views = reader.floors.iter().map(|floor| {
            (floor.record.kind() == 79)
                .then(|| view_key(floor.record))
                .flatten()
        });
        return Ok(ImportedDrawing {
            views: views.collect(),
            floors: Vec::new(),
            shift: reader.shift,
            sheet,
            drawing: reader.plan,
            needs_roof: false,
        });
    }
    let found = reader.collect_floors(root);
    if sheet && reader.floors.len() <= 1 && reader.walls.is_empty() {
        return Err(wide_str!(
            "Choose a .plan drawing instead of a .layout sheet."
        ));
    }
    found?;
    let template = library
        .field(c"templates")
        .at(0)
        .field(c"plan")
        .duplicate()
        .ok_or::<Failure>(wide_str!("The blank drawing template is missing."))?;
    let needs_roof = reader.convert(template)?;
    let numbers = floor_numbers(root);
    let floors = reader.floors.iter().filter_map(|floor| {
        let number = numbers.iter().find(|n| n.0 == floor.record.index)?;
        Some((number.1, floor.id.clone()))
    });
    Ok(ImportedDrawing {
        views: Vec::new(),
        floors: floors.collect(),
        shift: reader.shift,
        sheet,
        drawing: reader.plan,
        needs_roof,
    })
}

struct PlanImport {
    report: PlanImportReport,
    result: Result<json::Owned, Failure>,
    floors: Vec<(i32, CString)>,
    shift: V,
}

impl PlanImport {
    /// # Safety
    /// The editor thread must own the active catalog and roof services.
    unsafe fn decode(bytes: Result<&[u8], Failure>) -> Self {
        let mut report = blank_report();
        let mut links = (Vec::new(), V::default());
        let result = bytes.and_then(|data| {
            // SAFETY: the catalog is borrowed for the duration of conversion.
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            let ImportedDrawing {
                mut drawing,
                needs_roof,
                floors,
                shift,
                ..
            } = import(data, &mut report, library)?;
            if needs_roof {
                rebuild_planes(library, drawing.edit(), c"keep");
                report.rebuilt_roofs = drawing.view().field(c"roofPlanes").count();
            }
            links = (floors, shift);
            Ok(drawing)
        });
        Self {
            report,
            result,
            floors: links.0,
            shift: links.1,
        }
    }

    /// # Safety
    /// The editor thread must own the active catalog and roof services.
    unsafe fn from_file(path: &[u16]) -> Self {
        let data = read_file(OsString::from_wide(path));
        // SAFETY: the file bytes remain owned here until conversion finishes.
        unsafe { Self::decode(data.as_deref().map_err(|e| *e)) }
    }

    fn describe(&self, out: &mut [u16; SUMMARY_CHARS]) {
        let (drawing, error) = match &self.result {
            Ok(plan) => (plan.view(), None),
            Err(message) => (PlanRef::empty(), Some(wide_content(message))),
        };
        summary_text(&self.report, drawing, error, out)
    }

    fn into_parts(mut self) -> (Option<json::Owned>, PlanImportReport) {
        let drawing = match self.result {
            Ok(drawing) => Some(drawing),
            Err(reason) => {
                // Only the C report stores a pointer. It names a permanent
                // terminated message and is read-only for the caller.
                self.report.error = reason.as_ptr().cast_mut();
                None
            }
        };
        (drawing, self.report)
    }
}

/// # Safety
/// Run on the editor thread with the catalog and roof services initialized.
pub(crate) unsafe fn import_binary_plan(
    path: &[u16],
    out: &mut [u16; SUMMARY_CHARS],
) -> Option<json::Owned> {
    match read_file(OsString::from_wide(path)) {
        Ok(data) => unsafe { project_drawing(&data, out) },
        Err(reason) => {
            PlanImport {
                report: blank_report(),
                result: Err(reason),
                floors: Vec::new(),
                shift: V::default(),
            }
            .describe(out);
            None
        }
    }
}

/// Read a private draft with just floor CAD and text. No scene, roof
/// rebuild or change to the open document is needed.
pub(crate) fn read_detail_source(path: &[u16]) -> Result<json::Owned, &'static [u16]> {
    let bytes = read_file(OsString::from_wide(path))?;
    detail_bytes(&bytes)
}
pub(crate) fn detail_bytes(bytes: &[u8]) -> Result<json::Owned, Failure> {
    let result = decode_drawing(bytes, &mut blank_report(), PlanRef::empty(), true)?;
    if result.sheet {
        return Err(wide_str!(
            "Choose a .plan drawing instead of a .layout sheet."
        ));
    }
    Ok(result.drawing)
}

/// # Safety
/// On the editor thread, supply a writable report and either null or a span
/// of size readable bytes. Ownership of the returned root passes to the caller.
#[no_mangle]
pub unsafe extern "C" fn parse_binary_plan(
    bytes: *mut u8,
    size: usize,
    report: *mut PlanImportReport,
) -> *mut Json {
    if report.is_null() || !editor_available() {
        return null_mut();
    }
    let input = if bytes.is_null() {
        Ok(&[][..])
    } else if size > MAX_BYTES {
        Err(too_large())
    } else {
        // SAFETY: the native caller provides these bytes and the size is bounded.
        Ok(unsafe { std::slice::from_raw_parts(bytes, size) })
    };
    // SAFETY: decode finishes reading before the caller's report is written.
    let (drawing, details) = unsafe { PlanImport::decode(input) }.into_parts();
    unsafe { report.write(details) };
    drawing.map_or(null_mut(), json::Owned::into_raw)
}

/// Read a whole file, unless it is empty or too large to import.
fn read_file(path: OsString) -> Result<Vec<u8>, Failure> {
    let unreadable: Failure = wide_str!("Unable to read the .plan file.");
    let file = std::fs::File::open(path).map_err(|_| unreadable)?;
    let size = file.metadata().map_err(|_| unreadable)?.len();
    if size > MAX_BYTES as u64 {
        return Err(too_large());
    }
    if size == 0 {
        return Err(unreadable);
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(size as usize)
        .map_err(|_| unreadable)?;
    bytes.resize(size as usize, 0);
    file.take(size)
        .read_exact(&mut bytes)
        .map_err(|_| unreadable)?;
    Ok(bytes)
}

/// # Safety
/// On the editor thread, supply a null or terminated path and a writable
/// report. Ownership of the returned root passes to the caller.
#[no_mangle]
pub unsafe extern "C" fn read_binary_plan(
    path: *mut u16,
    report: *mut PlanImportReport,
) -> *mut Json {
    if report.is_null() || !editor_available() {
        return null_mut();
    }
    // SAFETY: the path is read before the output report is initialized.
    let (drawing, details) = unsafe { PlanImport::from_file(wide_units(path)) }.into_parts();
    unsafe { report.write(details) };
    drawing.map_or(null_mut(), json::Owned::into_raw)
}

/* Summary */

/// Text in a fixed buffer, up to its terminator.
fn field_text(units: &[u16]) -> String {
    let n = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..n])
}

/// Up to four significant digits without trailing zeros.
fn short_number(x: f64) -> String {
    significant_text(x, 4)
}

/// The message to show for a finished or failed import.
fn summary(r: &PlanImportReport, plan: PlanRef<'_>, error: Option<&[u16]>) -> String {
    let mut out = String::new();
    if plan.is_null() {
        if let Some(error) = error {
            out += &String::from_utf16_lossy(error);
        } else {
            out += "Unable to import this .plan drawing.";
        }
    } else {
        let count = |name: &CStr| plan.field(name).count();
        let kinds = |kind: &CStr| {
            let openings = plan.field(c"openings").children();
            openings.filter(|o| o.is(c"kind", kind)).count() as i32
        };
        let (doors, windows) = (kinds(c"door"), kinds(c"window"));
        let build = field_text(&r.build);
        let comma = if build.is_empty() { "" } else { ", build " };
        out += &format!(
            "Import as a new plan?\n\nBinary plan{comma}{build} (format {})\n\
             {} floors, {} walls, {} custom wall types, {} named rooms\n\
             {doors} doors, {windows} windows, {} other openings\n\
             {} cabinets, {} fixtures and furnishings, {} electrical items\n\
             {} roof planes, {} stair flights, {} landings\n\
             {} dimensions, {} notes, {} CAD items",
            r.version,
            count(c"levels"),
            r.walls,
            r.custom_types,
            r.rooms,
            count(c"openings") - doors - windows - r.passages,
            r.cabinets,
            r.fixtures,
            r.electrical,
            count(c"roofPlanes") - r.rebuilt_roofs,
            r.flights,
            r.landings,
            count(c"dimensions"),
            count(c"annotations"),
            count(c"cadShapes"),
        );
    }
    if r.skipped != 0 {
        out += &format!("\n\nSkipped {} records", r.skipped);
        let omitted = CATEGORIES.iter().zip(r.omitted).filter(|(_, n)| *n != 0);
        for (i, ((_, label), n)) in omitted.enumerate() {
            out += if i % 4 != 0 { ", " } else { "\n" };
            out += &format!("{label} ({n})");
        }
    }
    if plan.is_null() {
        return out;
    }
    out += "\n";
    if r.unknown_types != 0 {
        out += &format!("\nUsed default construction for {} walls.", r.unknown_types);
    }
    if r.shifted {
        out += "\nMoved the drawing closer to the origin.";
    }
    if r.molding_varies {
        out += "\nBase sizes vary. The first floor with base molding sets the default.";
    }
    if r.fitted != 0 {
        out += &format!(
            "\nAdjusted {} openings to fit. Check their sizes and positions.",
            r.fitted
        );
    }
    if r.rebuilt_roofs != 0 {
        out += &format!(
            "\nEstimated {} roof planes from wall outlines at {} in 12. \
             Check overhangs and gables.",
            r.rebuilt_roofs,
            short_number(plan.settings().num(c"roofPitch"))
        );
    }
    if r.rebuilt_stairs != 0 {
        out += &format!(
            "\nEstimated {} stair flights and {} landing passages from UP and DN marks.",
            r.rebuilt_stairs, r.passages
        );
    }
    if r.blocked != 0 {
        out += "\nA wall crosses a stair exit. Check the upper landing.";
    }
    if r.unresolved != 0 {
        out += &format!("\nKept {} unmatched stair marks as notes.", r.unresolved);
    }
    out + "\nCheck styles, dimensions, door swings and materials. Terrain is omitted."
}

fn summary_text(
    report: &PlanImportReport,
    drawing: PlanRef<'_>,
    error: Option<&[u16]>,
    out: &mut [u16; SUMMARY_CHARS],
) {
    let text = summary(report, drawing, error);
    out.fill(0);
    for (dest, ch) in out[..SUMMARY_CHARS - 1].iter_mut().zip(text.encode_utf16()) {
        *dest = ch
    }
}

/// # Safety
/// The report and optional plan must remain readable until the output is
/// prepared. The output must have room for 2048 UTF-16 units.
#[no_mangle]
pub unsafe extern "C" fn binary_plan_summary(
    r: *mut PlanImportReport,
    p: *mut Json,
    out: *mut u16,
) {
    if r.is_null() || out.is_null() {
        return;
    }
    let mut text = [0; SUMMARY_CHARS];
    // SAFETY: Import reports use either null or a static terminated error.
    let report = unsafe { &*r };
    let error = (!report.error.is_null()).then(|| unsafe { wide_units(report.error) });
    summary_text(report, unsafe { PlanRef::from_raw(p) }, error, &mut text);
    // SAFETY: copy from independent, terminated storage after the last input use.
    unsafe { put_wide(out, SUMMARY_CHARS, wide_content(&text)) };
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A record of `len` bytes, including its header.
    pub(crate) fn record(kind: u16, len: usize) -> Vec<u8> {
        let mut r = vec![0; len];
        r[..2].copy_from_slice(&[0xcd, 0xab]);
        r[2..4].copy_from_slice(&kind.to_le_bytes());
        seal(&mut r);
        r
    }

    pub(crate) fn seal(r: &mut [u8]) {
        let size = r.len() as u32 - 4;
        put(r, 4, size.to_le_bytes());
    }

    pub(crate) fn put<const N: usize>(r: &mut [u8], at: usize, value: [u8; N]) {
        r[at..at + N].copy_from_slice(&value);
    }

    pub(crate) fn put_run(r: &mut [u8], at: usize, a: V, dir: V, len: f64) {
        for (i, x) in [a.x, -a.y, dir.x, -dir.y, len].into_iter().enumerate() {
            put(r, at + 8 * i, x.to_le_bytes());
        }
    }

    pub(crate) fn counted(s: &str) -> Vec<u8> {
        let mut out = (s.len() as u32).to_le_bytes().to_vec();
        out.extend_from_slice(s.as_bytes());
        out.push(0);
        out
    }

    fn index(file: &[u8]) -> Vec<Item<'_>> {
        index_records(file, 0, 0).expect("valid records")
    }

    fn only<'a>(items: &'a [Item<'a>]) -> Record<'a> {
        Record { items, index: 1 }
    }

    fn message(text: Failure) -> String {
        String::from_utf16_lossy(wide_content(text))
    }

    #[test]
    fn reads_outside_a_record_are_harmless() {
        let data = Bytes(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(data.long(4), 0x0807_0605);
        assert_eq!(data.word(6), 0x0807);
        for pos in [i32::MIN, -1, 8, i32::MAX - 64] {
            assert_eq!((data.byte(pos), data.word(pos), data.long(pos)), (0, 0, 0));
            assert!(data.real(pos).is_nan());
            assert!(data.run(pos).is_none());
            assert!(data.string(pos, 120).is_none());
        }
        assert_eq!(data.long(5), 0);
        assert!(data.real(1).is_nan());
    }

    #[test]
    fn strings_need_a_length_a_terminator_and_plain_text() {
        let text = counted("Oak\tDoor");
        assert_eq!(Bytes(&text).string(0, 8), Some(c"Oak\tDoor"));
        assert_eq!(Bytes(&text).string(0, 7), None);
        assert_eq!(Bytes(&text[..text.len() - 1]).string(0, 8), None);
        let mut open = text.clone();
        *open.last_mut().unwrap() = b'x';
        assert_eq!(Bytes(&open).string(0, 8), None);
        for bad in [0, 8, 14, 127, 200] {
            let mut text = text.clone();
            text[5] = bad;
            assert_eq!(Bytes(&text).string(0, 8), None);
        }
        assert_eq!(Bytes(&[0xff; 12]).string(0, u32::MAX), None);
    }

    #[test]
    fn records_nest_and_leave_spans_between_them() {
        let mut file = record(6, 20);
        file.extend(record(31, 12));
        file.extend([0; 5]);
        file.extend(record(93, 10));
        seal(&mut file);
        // A child cannot extend past its parent.
        file.extend([0xcd, 0xab, 10, 0, 200, 0, 0, 0]);
        file.extend(record(10, 8));
        let items = index(&file);
        assert_eq!(items.len(), 5);
        let wall = only(&items);
        let kinds: Vec<_> = wall.children().map(Record::kind).collect();
        assert_eq!(kinds, [31, 93]);
        assert_eq!(wall.offset(wall.child(93)), 37);
        assert_eq!(wall.offset(wall.child(7)), 47);
        // Nothing follows the last child, so there is no third span.
        assert_eq!(wall.spans().collect::<Vec<_>>(), [(8, 20), (32, 37)]);
        assert_eq!(wall.next().map(Record::kind), Some(10));
    }

    #[test]
    fn damaged_floor_records_are_reported() {
        let mut file = record(30, 24);
        put(&mut file, 4, 90u32.to_le_bytes());
        let error = index_records(&file, 0, 0).err().expect("truncated");
        assert!(message(error).contains("truncated floor"));
        put(&mut file, 2, 31u16.to_le_bytes());
        assert_eq!(index(&file).len(), 1);
    }

    #[test]
    fn pictures_hide_record_markers_only_on_a_format_2994_floor() {
        let mut picture = record(75, 24);
        picture[10..18].copy_from_slice(&record(6, 8));
        let mut file = record(30, 8);
        file.extend(&picture);
        seal(&mut file);
        assert_eq!(index_records(&file, 0, FORMAT_2994).unwrap().len(), 3);
        assert_eq!(index_records(&file, 0, 3589).unwrap().len(), 4);
    }

    #[test]
    fn name_patterns() {
        assert!(matches(b"Tub and SHOWER", "bath|tub*shower"));
        assert!(!matches(b"Shower and tub", "bath|tub*shower"));
        assert!(matches(b"pass-through", "pass?through"));
        assert!(!matches(b"passthrough", "pass?through"));
        assert!(matches(b"King Bed", "~bed~"));
        assert!(matches(b"bed", "~bed~"));
        assert!(!matches(b"Bedroom", "~bed~"));
        assert!(!matches(b"embed", "~bed~"));
        assert!(!matches(b"", "~bed~|door"));
        assert!(!matches(b"door", ""));
    }

    #[test]
    fn labels_join_text_and_choose_a_name() {
        let mut r = record(123, 8);
        for s in [
            "Default",
            "Draft Blueprint",
            "Sample, Inc.",
            "36x24",
            "=A1",
            "Oak Vanity",
            "Chrome",
        ] {
            r.extend(counted(s));
        }
        seal(&mut r);
        let items = index(&r);
        let (all, name) = labels(only(&items), 8);
        assert_eq!(all, b"36x24 Oak Vanity Chrome");
        assert_eq!(name, Some(c"Oak Vanity"));
        put(&mut r, 2, 25u16.to_le_bytes());
        let items = index(&r);
        assert_eq!(labels(only(&items), 8).1, Some(c"Chrome"));
    }

    #[test]
    fn wall_widths_from_names() {
        for (name, width) in [
            ("Invisible", 0.5),
            ("Deck Railing", 3.5),
            ("Brick-6", 10.4475),
            ("Siding-4", 4.5),
            ("Custom 7.25 \" core", 7.25),
            ("Core 1e1\"", 10.0),
            ("Type 99\" then 12\"", 12.0),
            ("Plain 8", 4.5),
        ] {
            assert_eq!(guess_width(name.as_bytes()), width, "{name}");
        }
        assert_eq!(decimal(b"2.x"), (2.0, 2));
        assert_eq!(decimal(b"5e+"), (5.0, 1));
    }

    #[test]
    fn stair_marks() {
        for (text, sign) in [
            ("UP", 1),
            ("\u{2191} up", 1),
            ("<- dn", 0),
            ("DN \u{2193}", -1),
            ("/down\\", -1),
            ("UPPER", 0),
            ("", 0),
        ] {
            assert_eq!(stair_mark(text.as_bytes()), sign, "{text}");
        }
    }

    #[test]
    fn rich_text_drops_bad_paragraphs() {
        let paragraph = |s: &[u32]| {
            let mut out = 1u32.to_le_bytes().to_vec();
            out.extend((s.len() as u32).to_le_bytes());
            out.extend(s.iter().flat_map(|c| c.to_le_bytes()));
            out
        };
        let mut part = record(329, 8);
        part.extend(paragraph(&[0x48, 0x1f600]));
        part.extend(paragraph(&[0x41, 0xd800]));
        part.extend(paragraph(&[0x42]));
        part.extend([0; 4]);
        seal(&mut part);
        let mut r = record(320, 8);
        r.extend(part);
        seal(&mut r);
        let items = index(&r);
        assert_eq!(paragraphs(only(&items)), "H\u{1f600}\nB");
    }

    #[test]
    fn detail_import_checks_the_record_and_ignores_unrelated_objects() {
        let mut line = record(31, 360);
        put_run(&mut line, 320, v(12., -4.), v(1., 0.), 44.);
        let mut bad_line = line.clone();
        put(&mut bad_line, 336, 3f64.to_le_bytes());
        let mut wall = record(6, 8);
        wall.extend(&line);
        seal(&mut wall);
        let mut rich = record(320, 100);
        for (i, n) in [(50, 12f64), (58, 17.), (82, 2.), (90, 12.)] {
            put(&mut rich, i, n.to_le_bytes());
        }
        let mut part = record(329, 32);
        put(&mut part, 8, 1u32.to_le_bytes());
        put(&mut part, 12, 4u32.to_le_bytes());
        for (i, ch) in "Sill".chars().enumerate() {
            put(&mut part, 16 + 4 * i, (ch as u32).to_le_bytes());
        }
        rich.extend(part);
        seal(&mut rich);
        let mut floor = record(30, 24);
        floor.extend(wall);
        floor.extend(bad_line);
        floor.extend(line);
        floor.extend(rich);
        seal(&mut floor);
        let mut file = vec![1, 0xca];
        file.resize(14, 0);
        file.extend(record(30, 24));
        file.extend(floor);
        for version in [2994u32, 3589, 3810] {
            put(&mut file, 2, version.to_le_bytes());
            let parsed =
                decode_drawing(&file, &mut blank_report(), PlanRef::empty(), true).unwrap();
            assert!(!parsed.needs_roof);
            let plan = parsed.drawing.view();
            assert!(plan.field(c"walls").is_null());
            assert_eq!(plan.field(c"levels").count(), 2);
            assert_eq!(plan.field(c"cadShapes").count(), 1);
            let shape = plan.field(c"cadShapes").at(0);
            assert!(shape.is(c"levelId", c"L2") && shape.is(c"kind", c"line"));
            assert_eq!(shape.field(c"pts").at(1).num(c"x"), 56.);
            assert_eq!(plan.field(c"annotations").count(), 1);
            assert!(plan.field(c"annotations").at(0).is(c"text", c"Sill"));
        }
        file.pop();
        assert!(decode_drawing(&file, &mut blank_report(), PlanRef::empty(), true).is_err());
    }

    #[test]
    fn named_detail_view_keeps_its_own_linework() {
        let mut line = record(31, 360);
        put_run(&mut line, 320, v(2., 5.), v(1., 0.), 16.);
        let mut view = record(79, 60);
        view.extend(u32::MAX.to_le_bytes());
        view.extend(counted("Window jamb"));
        view.extend(line);
        seal(&mut view);
        let mut floor = record(30, 24);
        floor.extend(view);
        seal(&mut floor);
        let mut file = vec![1, 0xca];
        file.resize(14, 0);
        put(&mut file, 2, 3810u32.to_le_bytes());
        file.extend(floor);
        let detail = detail_bytes(&file).unwrap();
        let level = detail.view().field(c"levels").at(1);
        assert!(level.flag(c"detailView"));
        assert!(level.is(c"name", c"Window jamb"));
        let shapes = detail.view().field(c"cadShapes");
        assert_eq!(shapes.count(), 1);
        assert!(shapes.at(0).is(c"levelId", level.id()));
    }

    #[test]
    fn jpeg_headers() {
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0];
        jpeg.extend([0xff, 0xc0, 0, 11, 8, 0, 16, 0, 32, 1, 1, 17, 0]);
        jpeg.extend([0xff, 0xd9]);
        assert!(usable_jpeg(&jpeg));
        assert!(!usable_jpeg(&jpeg[..jpeg.len() - 1]));
        assert!(!usable_jpeg(&[]));
        let mut empty = jpeg.clone();
        empty[14] = 0;
        assert!(!usable_jpeg(&empty));
        let mut huge = jpeg.clone();
        huge[13..17].fill(0xff);
        assert!(!usable_jpeg(&huge));
        jpeg[4] = 0xff;
        assert!(!usable_jpeg(&jpeg));
    }

    #[test]
    fn outlines_must_close() {
        let corners = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 60.0), v(0.0, 60.0)];
        let mut r = record(47, 12);
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            if i == 0 {
                put(&mut r, 8, 4u32.to_le_bytes());
            }
            let at = r.len();
            r.resize(at + 84, 0);
            r[at] = 31;
            r[at + 23] = 254;
            put_run(&mut r, at + 44, a, unit(sub(b, a)), dist(a, b));
        }
        r.extend([0; 30]);
        let end = r.len();
        put(&mut r, end - 26, 7.5f64.to_le_bytes());
        seal(&mut r);
        let items = index(&r);
        let mut vertices = 0;
        let found = landing(only(&items), v(10.0, 0.0), &mut vertices).expect("landing");
        assert_eq!(vertices, 4);
        assert_eq!((found.width, found.len, found.rise), (40.0, 60.0, 7.5));
        assert_eq!((found.center.x, found.center.y), (10.0, 30.0));
        // One wrong length leaves a gap.
        put(&mut r, 12 + 44 + 32, 41f64.to_le_bytes());
        let items = index(&r);
        assert!(landing(only(&items), V::default(), &mut vertices).is_none());
    }

    #[test]
    fn header_details_prefer_the_last_save() {
        let mut file = vec![0; 4];
        let pairs = [
            ("First Save Product:", "Old"),
            ("Last Save Product :", "  Draft\t12  "),
            ("First Save Build:", "22.1"),
            ("Last Save File Path:", "C:\\Plans\\House.LAYOUT \n"),
        ];
        put(&mut file, 0, (pairs.len() as u32).to_le_bytes());
        for (key, value) in pairs {
            file.extend(counted(key));
            file.extend(counted(value));
        }
        let found = metadata(Bytes(&file), 0).expect("metadata");
        assert_eq!(found.end as usize, file.len());
        assert!(found.path.is_some_and(is_layout));
        assert!(!is_layout(c"House.layout.plan"));
        let mut product = [7; 10];
        header_value(found.product.unwrap(), &mut product);
        assert_eq!(field_text(&product), "Draft 12");
        let mut build = [7; 4];
        header_value(found.build.unwrap(), &mut build);
        assert_eq!(field_text(&build), "22.");
        assert!(metadata(Bytes(&file[..file.len() - 1]), 0).is_none());
    }

    #[test]
    fn a_native_report_outlives_its_input_and_keeps_static_error_text() {
        let input = PlanImport {
            report: blank_report(),
            result: Err(too_large()),
            floors: Vec::new(),
            shift: V::default(),
        };
        let mut message = [7; SUMMARY_CHARS];
        input.describe(&mut message);
        assert_eq!(wide_content(&message), wide_content(too_large()));
        let (plan, report) = input.into_parts();
        assert!(plan.is_none());
        assert_eq!(report.error.cast_const(), too_large().as_ptr());
        assert_eq!(message[SUMMARY_CHARS - 1], 0);
    }

    #[test]
    fn bad_files_give_a_reason() {
        let fail = |bytes: &[u8]| {
            let mut report = blank_report();
            let library = PlanRef::empty();
            let error = import(bytes, &mut report, library).err();
            message(error.expect("failure"))
        };
        assert!(fail(&[]).contains("valid binary .plan"));
        let mut file = vec![0; 20];
        file[..2].copy_from_slice(&[1, 0xca]);
        assert!(fail(&file).contains("No readable floors"));
        put(&mut file, 6, 11u32.to_le_bytes());
        assert!(fail(&file).contains("truncated"));
        put(&mut file, 6, 0u32.to_le_bytes());
        let mut floor = record(30, 8);
        floor.extend(record(15, 8));
        seal(&mut floor);
        file.extend(floor);
        assert!(fail(&file).contains("template is missing"));
    }

    #[test]
    fn summary_lists_skipped_records() {
        let mut report = blank_report();
        for kind in [6, 9, 9, 10, 15, 999] {
            skip(&mut report, kind);
        }
        let none = PlanRef::empty();
        let text = summary(&report, none, Some(&utf16::<9>("Too large")));
        let expected = "Too large\n\nSkipped 6 records\nwalls (1), doors (2), windows (1), \
                        cabinets (1)\nother records (1)";
        assert_eq!(text, expected);
    }

    #[test]
    fn read_plan_file_with_unicode_path() {
        use std::io::Write;
        let name = std::env::temp_dir().join(format!(
            "architect-ä¸»-{}-{}.plan",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut file = std::fs::File::create_new(&name).unwrap();
        let empty = read_file(name.clone().into_os_string());
        file.write_all(b"truncated plan").unwrap();
        std::mem::drop(file);
        let loaded = read_file(name.clone().into_os_string());
        std::fs::remove_file(&name).unwrap();
        assert!(empty.is_err());
        assert_eq!(loaded.unwrap(), b"truncated plan");
    }
}

/// Ask for one plan of a project archive and read it.
///
/// # Safety
/// Run on the editor thread. The chooser can run other editor commands.
pub(crate) unsafe fn project_choice(path: &DrawingPath) -> Option<Vec<u8>> {
    use crate::project_import::archive::{Archive, MAX_ENTRY};
    let fail = |reason: &str| {
        let text: Vec<u16> = reason.encode_utf16().chain([0]).collect();
        // SAFETY: the text is terminated and lives until the message closes.
        unsafe { notice(text.as_ptr().cast_mut()) };
    };
    let file = OsString::from_wide(path.units());
    let mut archive = match Archive::open(std::path::Path::new(&file)) {
        Ok(archive) => archive,
        Err(reason) => {
            fail(reason);
            return None;
        }
    };
    let plans: Vec<usize> = (0..archive.entries.len())
        .filter(|&i| archive.entries[i].extension() == "plan")
        .collect();
    if plans.is_empty() || plans.len() > 256 {
        fail("Choose a project with 1 to 256 plans.");
        return None;
    }
    let rows = plans
        .iter()
        .map(|&i| {
            let entry = &archive.entries[i];
            let name = c_string(entry.leaf().replace('\0', ""));
            let note = entry.problem.map_or_else(
                || format!("{:.1} MB   {}", entry.size as f64 / 1048576., entry.path),
                str::to_owned,
            );
            ListChoice::new(
                &name,
                &c_string(note),
                i as i32,
                entry.problem.is_none() && (16..=MAX_ENTRY).contains(&entry.size),
            )
        })
        .collect();
    let selected = unsafe {
        ChoicePrompt::new(
            wide_str!("Choose Project Plan"),
            rows,
            0,
            wide_str!("Import"),
        )
        .show(null_mut())
    };
    let index = usize::try_from(selected).ok()?;
    match archive.read(index) {
        Ok(bytes) => Some(bytes),
        Err(reason) => {
            fail(reason);
            None
        }
    }
}

/// Add the plan's CAD detail views as reusable details. The count is for
/// views that could not be converted.
fn attach_views(
    data: &[u8],
    library: PlanRef,
    model: &mut Result<json::Owned, Failure>,
) -> (Vec<DetailView>, usize) {
    let none = (Vec::new(), 0);
    let mut report = blank_report();
    let Ok(source) = decode_drawing(data, &mut report, PlanRef::empty(), true) else {
        return none;
    };
    let (mut drawing, keys) = (source.drawing, source.views);
    let views: Vec<_> = drawing
        .view()
        .field(c"levels")
        .children()
        .enumerate()
        .filter(|(_, level)| level.flag(c"detailView"))
        .map(|(i, level)| (i, level.text(c"name").to_owned(), level.id().to_owned()))
        .collect();
    let mut details = Vec::new();
    let mut lost = 0;
    for (i, name, level) in views {
        let index = crate::blocks::collect_detail(library, drawing.edit(), i as i32, &name, false);
        let Some(index) = index else {
            lost += 1;
            continue;
        };
        // One part before and after the move gives the detail's origin.
        let plan = drawing.view();
        let def = plan.field(c"cadBlockDefs").at(index);
        let on_level = |row: &PlanRef<'_>| row.is(c"levelId", &level);
        let first = plan.field(c"cadShapes").children().find(on_level);
        let origin = match first {
            Some(shape) => sub(
                shape.field(c"pts").at(0).xy(),
                def.field(c"shapes").at(0).field(c"pts").at(0).xy(),
            ),
            None => plan
                .field(c"annotations")
                .children()
                .find(|row| on_level(row) && row.is(c"kind", c"text"))
                .map_or(V::default(), |note| {
                    sub(note.point(c"at"), def.field(c"texts").at(0).point(c"at"))
                }),
        };
        details.push(DetailView {
            key: keys.get(i).copied().flatten(),
            id: def.id().to_owned(),
            name,
            origin,
        });
    }
    if details.is_empty() {
        return (details, lost);
    }
    let Some(mut draft) = model
        .as_ref()
        .ok()
        .and_then(|p| p.view().duplicate())
        .or_else(|| library.field(c"templates").at(0).field(c"plan").duplicate())
    else {
        return none;
    };
    draft.edit().default_array(c"cadBlockDefs");
    for item in drawing.view().field(c"cadBlockDefs").children() {
        let Some(copy) = item.duplicate() else {
            return none;
        };
        if !draft.edit().field(c"cadBlockDefs").append_owned(copy) {
            return none;
        }
    }
    if draft.view().encode_bounded(32 * 1024 * 1024).is_none() {
        return (Vec::new(), lost + details.len());
    }
    *model = Ok(draft);
    (details, lost)
}

pub(crate) unsafe fn project_drawing(
    data: &[u8],
    out: &mut [u16; SUMMARY_CHARS],
) -> Option<json::Owned> {
    let mut loaded = unsafe { PlanImport::decode(Ok(data)) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let geometry = loaded.result.is_ok();
    let details = attach_views(data, library, &mut loaded.result).0.len();
    loaded.describe(out);
    if details > 0 {
        let description = if geometry {
            String::from_utf16_lossy(wide_content(out))
        } else {
            "No supported building geometry. Open the details in a new plan?".into()
        };
        let text=format!("{description}\n\n{details} detail views available in CAD > Detail Browser. Check converted lines and notes against the original.");
        out.fill(0);
        for (dest, ch) in out[..SUMMARY_CHARS - 1].iter_mut().zip(text.encode_utf16()) {
            *dest = ch
        }
    }
    loaded.result.ok()
}

#[cfg(test)]
pub(crate) fn sample_model(data: &[u8], library: PlanRef<'_>) -> Option<json::Owned> {
    import(data, &mut blank_report(), library).ok().map(|d| d.drawing)
}

#[cfg(test)]
#[test]
fn project_import_samples() {
    let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
        return;
    };
    let library = json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap();
    let mut count = 0;
    for file in std::fs::read_dir(root).unwrap().flatten() {
        let file = file.path();
        if file.extension().is_none_or(|e| e != "caproj") {
            continue;
        }
        let mut archive = crate::project_import::archive::Archive::open(&file).unwrap();
        for i in 0..archive.entries.len() {
            if archive.entries[i].extension() != "plan" {
                continue;
            }
            let data = archive.read(i).unwrap();
            let plan = detail_bytes(&data)
                .map_err(|s| String::from_utf16_lossy(s))
                .unwrap();
            let mut report = blank_report();
            let full = import(&data, &mut report, library.view());
            let views = plan.view().field(c"levels");
            let shapes = plan.view().field(c"cadShapes").count();
            let notes = plan.view().field(c"annotations").count();
            eprintln!(
                "Sample {}: {} views, {} shapes, {} notes, {} walls, model {:?}",
                count,
                views.count(),
                shapes,
                notes,
                report.walls,
                full.err().map(String::from_utf16_lossy)
            );
            if archive.entries[i].leaf().ends_with("All Details.plan") {
                assert!(shapes > 2500);
                let mut model = Err(nothing_found());
                let n = attach_views(&data, library.view(), &mut model).0.len();
                eprintln!("Converted {n} reusable details");
                assert!(n >= 20);
                crate::standards::detail_library::check_detail_transfer(
                    library.view(),
                    model.as_ref().unwrap().view(),
                );
                assert!(
                    views
                        .children()
                        .filter(|l| !l.text(c"name").to_bytes().starts_with(b"Detail view"))
                        .count()
                        > 15
                );
            }
            count += 1;
        }
    }
    assert!(count > 0)
}
