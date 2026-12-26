//! ASCII DXF decoding. Rust callers keep the owned layers, paths and labels.
//! Only a native export constructs a flat item array with borrowed pointers.
use crate::*;
use core::ffi::CStr;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ffi::{CString, OsString};
use std::io::Read;
use std::ops::Range;
use std::os::windows::ffi::OsStringExt;

const MAX_PAIRS: usize = 2000000;
const MAX_RECORDS: usize = 500000;
const MAX_ITEMS: usize = 400000;
const MAX_VERTICES: usize = 1000000;
const MAX_BLOCKS: usize = 16384;
const MAX_VISITS: i32 = 3200000;
const MAX_NESTING: usize = 16;
const MAX_LABEL: usize = 1048576;
const MAX_LABEL_BYTES: usize = 8388608;
/// Most boundaries in one hatch.
const MAX_LOOPS: usize = 8192;
/// Highest spline degree evaluated exactly.
const MAX_DEGREE: usize = 32;

#[no_mangle]
pub static dxf_units: [DxfUnit; 6] = [
    DxfUnit {
        id: StaticText::new(c"in"),
        code: 1,
        scale: 1.0f64,
    },
    DxfUnit {
        id: StaticText::new(c"ft"),
        code: 2,
        scale: 12.0f64,
    },
    DxfUnit {
        id: StaticText::new(c"mm"),
        code: 4,
        scale: 1.0f64 / 25.4f64,
    },
    DxfUnit {
        id: StaticText::new(c"cm"),
        code: 5,
        scale: 1.0f64 / 2.54f64,
    },
    DxfUnit {
        id: StaticText::new(c"m"),
        code: 6,
        scale: 1.0f64 / 0.0254f64,
    },
    DxfUnit {
        id: StaticText::new(c"yd"),
        code: 10,
        scale: 36.0f64,
    },
];

/// Index in `dxf_units` of a drawing's units: its own code when known, or else
/// the likeliest unit for its size.
fn guessed_unit(codes: [i32; 6], units: i32, measurement: i32, extent: Bounds) -> usize {
    if let Some(i) = codes.iter().position(|&code| code == units) {
        return i;
    }
    let size = sub(extent.hi, extent.lo);
    let span = fmax(size.x, size.y);
    let metric = measurement == 1;
    if span <= 0.0 {
        return if metric { 2 } else { 0 };
    }
    match (metric, span < 200.0, span < 5000.0) {
        (true, true, _) => 4,
        (true, false, true) => 3,
        (false, true, _) => 1,
        (false, false, true) => 0,
        _ => 2,
    }
}

pub(crate) fn drawing_unit(name: &CStr) -> &'static DxfUnit {
    dxf_units
        .iter()
        .find(|u| u.id.text() == name)
        .unwrap_or(&dxf_units[0])
}

pub(crate) struct DxfHeader {
    pub(crate) count: i32,
    pub(crate) units: i32,
    pub(crate) measurement: i32,
    pub(crate) skipped: i32,
    pub(crate) points: usize,
    pub(crate) text_bytes: usize,
    pub(crate) extent: Bounds,
    pub(crate) version: [i8; 48],
}

impl From<&DxfFile> for DxfHeader {
    fn from(file: &DxfFile) -> Self {
        Self {
            count: file.count,
            units: file.units,
            measurement: file.measurement,
            skipped: file.skipped,
            points: file.points,
            text_bytes: file.text_bytes,
            extent: file.extent,
            version: file.version,
        }
    }
}

pub(crate) fn guess_unit(d: &DxfHeader) -> &'static DxfUnit {
    let i = guessed_unit(dxf_units.map(|u| u.code), d.units, d.measurement, d.extent);
    &dxf_units[i]
}

/// # Safety
/// The name must be null or point to NUL-terminated text.
#[no_mangle]
pub unsafe extern "C" fn dxf_unit(name: *const i8) -> *const DxfUnit {
    if name.is_null() {
        return &dxf_units[0];
    }
    // SAFETY: the name is live and terminated for this lookup.
    drawing_unit(unsafe { CStr::from_ptr(name) })
}

/// # Safety
/// The file must be null or point to a live, initialized drawing.
#[no_mangle]
pub unsafe extern "C" fn dxf_guess(d: *const DxfFile) -> *const DxfUnit {
    // SAFETY: the file is borrowed only for this lookup.
    unsafe { d.as_ref() }
        .map(|file| guess_unit(&DxfHeader::from(file)))
        .unwrap_or(&dxf_units[0])
}

/// One DXF group: its code and the offset of its NUL-terminated value in
/// `Records::text`. Eight bytes keep the largest drawings within budget.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Pair {
    code: i32,
    at: u32,
}

/// Every group of a drawing, read once and kept for the whole decode. Each value
/// in `text` ends with a NUL, so it can go straight to C string functions.
struct Records {
    text: Vec<u8>,
    pairs: Vec<Pair>,
    /// Index in `pairs` of each record's code 0 group, in file order.
    heads: Vec<u32>,
}

impl Records {
    fn len(&self) -> usize {
        self.heads.len()
    }

    /// Record `i`: the groups after its code 0 group, up to the next record.
    fn get(&self, i: usize) -> Rec<'_> {
        let head = self.heads[i] as usize;
        let end = self
            .heads
            .get(i + 1)
            .map_or(self.pairs.len(), |&next| next as usize);
        Rec {
            name: text_at(&self.text, self.pairs[head].at),
            pairs: &self.pairs[head + 1..end],
            text: &self.text,
        }
    }
}

/// The NUL-terminated string starting at `at`, or "" when `at` is out of range.
fn text_at(text: &[u8], at: u32) -> &CStr {
    text.get(at as usize..)
        .and_then(|rest| CStr::from_bytes_until_nul(rest).ok())
        .unwrap_or(c"")
}

/// A record (one entity, table entry or section header) as a view into `Records`.
#[derive(Copy, Clone)]
struct Rec<'a> {
    name: &'a CStr,
    pairs: &'a [Pair],
    text: &'a [u8],
}

impl<'a> Rec<'a> {
    fn len(self) -> usize {
        self.pairs.len()
    }

    fn value(self, p: Pair) -> &'a CStr {
        text_at(self.text, p.at)
    }

    /// The record's groups in file order, as (code, value).
    fn groups(self) -> impl Iterator<Item = (i32, &'a CStr)> {
        self.pairs.iter().map(move |&p| (p.code, self.value(p)))
    }
}

/// A block definition: its name, base point and the records it holds.
#[derive(Copy, Clone)]
struct Block<'a> {
    name: &'a CStr,
    base: V,
    first: usize,
    end: usize,
}

#[derive(Copy, Clone, Default)]
struct Map2 {
    u: V,
    v: V,
    origin: V,
}
const IDENTITY: Map2 = Map2 {
    u: V { x: 1.0, y: 0.0 },
    v: V { x: 0.0, y: 1.0 },
    origin: V { x: 0.0, y: 0.0 },
};

/// What an entity inherits from the block insertion it is drawn through.
#[derive(Copy, Clone)]
struct Instance {
    map: Map2,
    layer: usize,
    weight: i32,
    depth: usize,
    color: u32,
    dash: &'static CStr,
}

/// One drawing layer. `layer_list` writes it out as a JSON object.
struct Layer<'a> {
    name: &'a CStr,
    rgb: u32,
    on: bool,
    /// Frozen flag and line type, once a LAYER table entry gives them.
    table: Option<(bool, &'a CStr)>,
    weight: Option<i32>,
    dash: &'static CStr,
    /// Items on this layer.
    used: u32,
}

/// One imported item with its own storage. The pointers and the vertex count in
/// the scalar record stay unset until the host requests a native view.
#[derive(Clone, Default)]
pub(crate) struct DxfShape {
    pub(crate) item: DxfItem,
    pub(crate) dash: &'static CStr,
    pub(crate) path: Vec<DxfVertex>,
    pub(crate) label: Option<CString>,
}

/// The state of one decode. `failed` marks a corrupt or oversized drawing, and
/// every loop stops once it is set.
struct Decoder<'a> {
    records: &'a Records,
    blocks: Vec<Block<'a>>,
    visits: i32,
    budget: usize,
    /// The blocks being expanded, outermost first, as indices in `blocks`.
    chain: [usize; MAX_NESTING],
    /// Upper-cased names of line types with gaps.
    dashed: HashSet<Vec<u8>>,
    layers: Vec<Layer<'a>>,
    /// Index in `layers` of each layer name.
    layer_index: HashMap<&'a CStr, usize>,
    items: Vec<DxfShape>,
    units: i32,
    measurement: i32,
    skipped: i32,
    points: usize,
    text_bytes: usize,
    extent: Bounds,
    version: [i8; 48],
    failed: bool,
}

/// Decode `\U+XXXX` escapes in a name, in place. `s` holds the name up to its
/// first NUL; names without a NUL, or longer than 64 KiB, are left alone.
fn decode_name(s: &mut [u8]) {
    let Some(len) = s.iter().position(|&b| b == 0) else {
        return;
    };
    if len >= 65536 || !s[..len].windows(3).any(|w| w == b"\\U+") {
        return;
    }
    let Ok(name) = std::str::from_utf8(&s[..len]) else {
        return;
    };
    let mut units: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let n = decode_codes(&mut units, false);
    let decoded = String::from_utf16_lossy(&units[..n]);
    // Seven escape bytes become at most three, so the result always fits.
    if decoded.len() <= len {
        s[..decoded.len()].copy_from_slice(decoded.as_bytes());
        s[decoded.len()] = 0;
    }
}

/// C `isspace` in the default "C" locale.
fn c_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Take the next line of `text` starting at `*pos`, like `line_text`: lines end at
/// CR, LF or CRLF, text ends at a NUL or the slice end, and `trim` drops trailing
/// C whitespace. Returns None at the end of the text.
fn next_line<'a>(text: &'a [u8], pos: &mut usize, trim: bool) -> Option<&'a [u8]> {
    let start = *pos;
    if start >= text.len() || text[start] == 0 {
        return None;
    }
    let rest = &text[start..];
    let stop = rest
        .iter()
        .position(|&b| b == b'\r' || b == b'\n' || b == 0)
        .unwrap_or(rest.len());
    let mut next = start + stop;
    if next < text.len() && text[next] != 0 {
        let c = text[next];
        next += 1;
        if c == b'\r' && text.get(next) == Some(&b'\n') {
            next += 1;
        }
    }
    *pos = next;
    let mut line = &rest[..stop];
    while trim {
        match line {
            [head @ .., last] if c_space(*last) => line = head,
            _ => break,
        }
    }
    Some(line)
}

/// Split C `strtol`/`strtoul` input into (negative, digits, rest) after leading
/// C whitespace and an optional sign. Returns None when no digit follows.
fn number_parts(s: &[u8]) -> Option<(bool, &[u8], &[u8])> {
    let mut i = s.iter().take_while(|&&b| c_space(b)).count();
    let negative = s.get(i) == Some(&b'-');
    if matches!(s.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let digits = s[i..].iter().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    Some((negative, &s[i..i + digits], &s[i + digits..]))
}

/// A whole field read like `strtol(s, &end, 10)` with `*end == 0`. Out-of-range
/// values saturate like the 32-bit Windows `long`.
fn whole_long(s: &[u8]) -> Option<i32> {
    let (negative, digits, rest) = number_parts(s)?;
    if !rest.is_empty() {
        return None;
    }
    let mut n: i64 = 0;
    for &d in digits {
        n = (n * 10 + (d - b'0') as i64).min(1 << 40);
    }
    let n = if negative { -n } else { n };
    Some(n.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

/// A whole field read like `strtoul(s, &end, 10)` with `*end == 0`: overflow gives
/// the maximum and a minus sign negates modulo 2^32.
fn whole_ulong(s: &[u8]) -> Option<u32> {
    let (negative, digits, rest) = number_parts(s)?;
    if !rest.is_empty() {
        return None;
    }
    let mut n: u64 = 0;
    for &d in digits {
        n = (n * 10 + (d - b'0') as u64).min(1 << 40);
    }
    if n > u32::MAX as u64 {
        return Some(u32::MAX);
    }
    let n = n as u32;
    Some(if negative { n.wrapping_neg() } else { n })
}

fn starts_with_ci(s: &[u8], prefix: &[u8]) -> bool {
    s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/* Older drawings may contain local text in both labels and layer names.
Read only the ASCII header tags before converting the drawing as a unit. */

fn drawing_codepage(text: &[u8]) -> u32 {
    let text = &text[..text.len().min(65536)];
    let mut p = 0;
    let mut header = false;
    let mut pending = 0;
    let mut version = 0;
    let mut page = 0u32;
    while p < text.len() && text[p] != 0 {
        let key = match next_line(text, &mut p, true) {
            Some(k) if !k.is_empty() => k,
            _ => continue,
        };
        let code = whole_long(key);
        let value = next_line(text, &mut p, true);
        let (code, value) = match (code, value) {
            (Some(c), Some(v)) => (c, v),
            _ => break,
        };
        let skip = value
            .iter()
            .take_while(|&&b| b == b' ' || b == b'\t')
            .count();
        let value = &value[skip..];
        if code == 999 {
            continue;
        }
        if code == 0 && header {
            break;
        }
        if code == 2 && value.eq_ignore_ascii_case(b"HEADER") {
            header = true;
        }
        if !header {
            continue;
        }
        if code == 9 {
            pending = if value.eq_ignore_ascii_case(b"$DWGCODEPAGE") {
                3
            } else if value.eq_ignore_ascii_case(b"$ACADVER") {
                1
            } else {
                0
            };
            continue;
        }
        if code == 1 && pending == 1 && starts_with_ci(value, b"AC") {
            if let Some(rev) = whole_long(&value[2..]).filter(|&r| r > 0 && r <= 9999) {
                version = rev;
            }
        }
        if code == 3 && pending == 3 {
            let digits = if starts_with_ci(value, b"ANSI_") {
                Some(&value[5..])
            } else if starts_with_ci(value, b"DOS") {
                Some(&value[3..])
            } else {
                None
            };
            if value.eq_ignore_ascii_case(b"BIG5") {
                page = 950;
            } else if value.eq_ignore_ascii_case(b"GB2312") {
                page = 936;
            } else if value.eq_ignore_ascii_case(b"KSC5601") {
                page = 949;
            } else if value.eq_ignore_ascii_case(b"JOHAB") {
                page = 1361;
            } else if value.eq_ignore_ascii_case(b"MAC-ROMAN") {
                page = 10000;
            } else if let Some(cp) = digits.and_then(whole_ulong) {
                if matches!(cp, 1250..=1258 | 874 | 932 | 936 | 949 | 950 | 1361 | 437 | 850..=869)
                    && IsValidCodePage(cp) != 0
                {
                    page = cp;
                }
            }
        }
        pending = 0;
        if version != 0 && page != 0 {
            break;
        }
    }
    if version >= 1021 {
        0
    } else {
        page
    }
}

/// Largest drawing accepted, before and after conversion to UTF-8.
const MAX_SOURCE: usize = 32 * 1024 * 1024;

/// Convert text in a Windows code page to UTF-16. None when Windows rejects the
/// text or memory runs out.
fn from_codepage(text: &[u8], codepage: u32) -> Option<Vec<u16>> {
    let size = i32::try_from(text.len()).ok()?;
    let mut wide: Vec<u16> = Vec::new();
    wide.try_reserve_exact(text.len()).ok()?;
    wide.resize(text.len(), 0);
    let source = text.as_ptr().cast_mut().cast();
    // SAFETY: reads `size` bytes of `text` and writes at most `size` units to
    // `wide`, which holds that many.
    let n = unsafe { MultiByteToWideChar(codepage, 0, source, size, wide.as_mut_ptr(), size) };
    wide.truncate(usize::try_from(n).ok().filter(|&n| n > 0)?);
    Some(wide)
}

/// Convert a text drawing to NUL-terminated UTF-8. Bytes that are not valid
/// UTF-8 are read in the drawing's code page (or 1252). None for empty, binary,
/// oversized or NUL-containing input, or when memory runs out.
fn drawing_utf8(input: &[u8]) -> Option<Vec<u8>> {
    if input.is_empty() || input.len() > MAX_SOURCE || input.contains(&0) {
        return None;
    }
    let unmarked = input.strip_prefix(b"\xef\xbb\xbf");
    let s = unmarked.unwrap_or(input);
    if s.is_empty() || s.starts_with(b"AutoCAD Binary DXF") {
        return None;
    }
    let codepage = if unmarked.is_some() || s.is_ascii() {
        0
    } else {
        drawing_codepage(s)
    };
    let mut out = Vec::new();
    if codepage == 0 && std::str::from_utf8(s).is_ok() {
        out.try_reserve_exact(s.len() + 1).ok()?;
        out.extend_from_slice(s);
        out.push(0);
        return Some(out);
    }
    let wide = from_codepage(s, if codepage != 0 { codepage } else { 1252 })?;
    let chars = || {
        char::decode_utf16(wide.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
    };
    let length: usize = chars().map(char::len_utf8).sum();
    if length > MAX_SOURCE {
        return None;
    }
    out.try_reserve_exact(length + 1).ok()?;
    for c in chars() {
        out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }
    out.push(0);
    Some(out)
}

/// Read a whole field as a number like C `strtod`. A missing field, trailing
/// text, or a value that is not finite or is beyond 1e12 gives `fallback`.
fn real_value(value: Option<&CStr>, fallback: f64) -> f64 {
    let Some(value) = value else {
        return fallback;
    };
    match numeric_prefix(value) {
        Some((val, [])) if val.is_finite() && val.abs() <= 1e12 => val,
        _ => fallback,
    }
}

/// Split UTF-8 drawing text into groups: a code line, then a value line. Codes
/// must be whole numbers from 0 to 1071; 999 comments are dropped, and reading
/// stops after the EOF record. Values are NUL-terminated in place, with names
/// (codes 2, 6, 8) unescaped. None when the text is malformed, has no records,
/// or passes the pair or record limits.
fn read_records(mut text: Vec<u8>) -> Option<Records> {
    if text.last() != Some(&0) {
        text.try_reserve_exact(1).ok()?;
        text.push(0);
    }
    if text.len() > u32::MAX as usize {
        return None;
    }
    let mut pairs: Vec<Pair> = Vec::new();
    let mut heads: Vec<u32> = Vec::new();
    let mut pos = 0usize;
    while text[pos] != 0 {
        let code = match next_line(&text, &mut pos, true) {
            Some(code) if !code.is_empty() => code,
            _ => continue,
        };
        let key = whole_long(code).filter(|key| (0..=1071).contains(key))?;
        let trim = key != 1 && key != 3;
        let mut at = pos;
        // The text ends with a NUL, so `end` stays inside it.
        let end = at + next_line(&text, &mut pos, trim)?.len();
        text[end] = 0;
        if trim {
            at += text[at..end]
                .iter()
                .take_while(|&&b| b == b' ' || b == b'\t')
                .count();
        }
        if key == 2 || key == 6 || key == 8 {
            decode_name(&mut text[at..=end]);
        }
        if key == 999 {
            continue;
        }
        if pairs.len() >= MAX_PAIRS {
            return None;
        }
        pairs.try_reserve(1).ok()?;
        pairs.push(Pair {
            code: key,
            at: at as u32,
        });
        if key == 0 {
            if heads.len() >= MAX_RECORDS {
                return None;
            }
            heads.try_reserve(1).ok()?;
            heads.push((pairs.len() - 1) as u32);
            if text[at..end].eq_ignore_ascii_case(b"EOF") {
                break;
            }
        }
    }
    if heads.is_empty() {
        return None;
    }
    Some(Records { text, pairs, heads })
}

fn field_value<'a>(r: Rec<'a>, key: i32) -> Option<&'a CStr> {
    r.groups()
        .find(|&(code, _)| code == key)
        .map(|(_, value)| value)
}

fn token<'a>(r: Rec<'a>, key: i32) -> &'a CStr {
    field_value(r, key).unwrap_or(c"")
}

fn value_or(r: Rec, key: i32, fallback: f64) -> f64 {
    real_value(field_value(r, key), fallback)
}

fn value_at(r: Rec, key: i32) -> f64 {
    value_or(r, key, 0.0f64)
}

fn integer(r: Rec, key: i32, fallback: i32) -> i32 {
    clamp(
        value_or(r, key, fallback as f64),
        -1000000000i32 as f64,
        1000000000.0f64,
    ) as i32
}

fn position(r: Rec, key: i32) -> V {
    v(value_at(r, key), value_at(r, key + 10))
}

/// Case-insensitive ASCII comparison, like `_stricmp(a, b) == 0` in the C locale.
fn same_name(a: &CStr, b: &CStr) -> bool {
    a.to_bytes().eq_ignore_ascii_case(b.to_bytes())
}

fn entity(r: Rec, name: &CStr) -> bool {
    same_name(r.name, name)
}

fn map_dir(m: Map2, p: V) -> V {
    return add(mul(m.u, p.x), mul(m.v, p.y));
}

fn map_pos(m: Map2, p: V) -> V {
    return add(m.origin, map_dir(m, p));
}

fn composition(outer: Map2, inner: Map2) -> Map2 {
    return Map2 {
        u: map_dir(outer, inner.u),
        v: map_dir(outer, inner.v),
        origin: map_pos(outer, inner.origin),
    };
}

/// Name order like `_stricmp` in the C locale, which only folds ASCII letters.
pub(crate) fn name_order(a: &CStr, b: &CStr) -> Ordering {
    let folded = a.to_bytes().iter().map(u8::to_ascii_lowercase);
    folded.cmp(b.to_bytes().iter().map(u8::to_ascii_lowercase))
}

fn similarity(m: Map2) -> f64 {
    let x: f64 = length(m.u);
    let y: f64 = length(m.v);
    return if x >= 1e-12f64
        && y >= 1e-12f64
        && fabs(x - y) <= 1e-06f64 * fmax(x, y)
        && fabs(dot(m.u, m.v)) <= 1e-06f64 * x * y
    {
        x
    } else {
        0.0f64
    };
}

fn extrusion(r: Rec) -> Map2 {
    let mut x: f64 = value_at(r, 210);
    let mut y: f64 = value_at(r, 220);
    let mut z: f64 = value_or(r, 230, 1.0f64);
    let len: f64 = sqrt(x * x + y * y + z * z);
    if len < 1e-12f64 || (fabs(x) < 1e-12f64 && fabs(y) < 1e-12f64 && z > 0.0f64) {
        return IDENTITY;
    }
    x /= len;
    y /= len;
    z /= len;
    let vertical: bool = fabs(x) < 1.0f64 / 64.0f64 && fabs(y) < 1.0f64 / 64.0f64;
    let mut ax: f64 = if (vertical as i32) != 0 { z } else { (-y) };
    let mut ay: f64 = if (vertical as i32) != 0 { 0.0f64 } else { x };
    let mut az: f64 = if (vertical as i32) != 0 { (-x) } else { 0.0f64 };
    let size: f64 = sqrt(ax * ax + ay * ay + az * az);
    ax /= size;
    ay /= size;
    az /= size;
    return Map2 {
        u: v(ax, ay),
        v: v(y * az - z * ay, z * ax - x * az),
        origin: V::default(),
    };
}

fn positive_sweep(mut d: f64) -> f64 {
    d = fmod(d, 2.0f64 * 3.141592653589793f64);
    if d < 0.0f64 {
        d += 2.0f64 * 3.141592653589793f64;
    }
    return if d <= 1e-12f64 {
        (2.0f64 * 3.141592653589793f64)
    } else {
        d
    };
}

/// Arc from `a` to `b` for a DXF bulge, as (center, radius, start angle, sweep).
/// None when the bulge or the chord is too small to form an arc.
pub(crate) fn bulge_arc(a: V, b: V, bulge: f64) -> Option<(V, f64, f64, f64)> {
    let span0 = sub(b, a);
    if fabs(bulge) < 1e-09 || length(span0) < 1e-09 {
        return None;
    }
    let center = add(
        mul(add(a, b), 0.5),
        mul(perp(span0), (1.0 / bulge - bulge) * 0.25),
    );
    let arm = sub(a, center);
    Some((
        center,
        dist(a, center),
        atan2(arm.y, arm.x),
        4.0 * atan(bulge),
    ))
}

#[no_mangle]
pub unsafe extern "C" fn dxf_bulge(
    a: V,
    b: V,
    bulge: f64,
    center: *mut V,
    radius: *mut f64,
    start: *mut f64,
    sweep: *mut f64,
) -> bool {
    let Some((c, r, s, w)) = bulge_arc(a, b, bulge) else {
        return false;
    };
    // SAFETY: callers pass valid, writable out pointers, as the C ABI requires.
    *center = c;
    *radius = r;
    *start = s;
    *sweep = w;
    true
}

pub(crate) fn arc_bounds(out: &mut Bounds, c: V, radius: f64, mut angle: f64, mut sweep: f64) {
    if sweep < 0.0 {
        angle += sweep;
        sweep = -sweep;
    }
    grow(out, add(c, rotate(v(radius, 0.0), angle)));
    grow(out, add(c, rotate(v(radius, 0.0), angle + sweep)));
    for i in 0..4 {
        let a = (i as f64) * 3.141592653589793 * 0.5;
        if positive_sweep(a - angle) <= sweep + 1e-10 {
            grow(out, add(c, rotate(v(radius, 0.0), a)));
        }
    }
}

/// Grow `out` to cover one imported item, including the extremes of its arcs.
pub(crate) fn dxf_item_bounds(out: &mut Bounds, item: &DxfItem, vertices: &[DxfVertex]) {
    if item.kind == IMPORT_CIRCLE || item.kind == IMPORT_ARC {
        let sweep = if item.kind == IMPORT_CIRCLE {
            2.0 * 3.141592653589793
        } else {
            item.sweep
        };
        arc_bounds(out, item.anchor, item.radius, item.angle, sweep);
    } else if item.kind == IMPORT_PATH {
        let n = vertices.len();
        for (i, vertex) in vertices.iter().enumerate() {
            grow(out, vertex.pos);
            if vertex.bulge != 0.0 && (item.closed || i + 1 < n) {
                if let Some((c, r, a, s)) =
                    bulge_arc(vertex.pos, vertices[(i + 1) % n].pos, vertex.bulge)
                {
                    arc_bounds(out, c, r, a, s);
                }
            }
        }
    } else {
        grow(out, item.anchor);
    }
}

fn norm_angle(mut a: f64) -> f64 {
    a = fmod(a, 2.0f64 * 3.141592653589793f64);
    if a < 0.0f64 {
        a += 2.0f64 * 3.141592653589793f64;
    }
    return if a >= 2.0f64 * 3.141592653589793f64 - 1e-12f64 {
        0.0f64
    } else {
        a
    };
}

fn direction_of(p: V) -> f64 {
    return norm_angle(atan2(p.y, p.x));
}

fn same_pos(a: V, b: V) -> bool {
    return fabs(a.x - b.x) < 1e-09f64 && fabs(a.y - b.y) < 1e-09f64;
}

fn upright(r: Rec) -> bool {
    value_or(r, 230, 1.0f64) > 0.0f64
        && fabs(value_at(r, 210)) < 1e-09f64
        && fabs(value_at(r, 220)) < 1e-09f64
}

fn mesh_face(r: Rec) -> bool {
    let vf: i32 = integer(r, 70, 0);
    return (vf & 128) != 0 && (vf & 64) == 0;
}

/* Work in UTF-16 so pairs of DXF Unicode escapes survive as one character. */

fn hex_digit(c: u16) -> i32 {
    if ((c as i32) >= (48u16 as i32) && (c as i32) <= (57u16 as i32)) {
        return (c as i32) - (48u16 as i32);
    }
    if ((c as i32) >= (65u16 as i32) && (c as i32) <= (70u16 as i32)) {
        return ((c as i32) - (65u16 as i32)) + 10;
    }
    if ((c as i32) >= (97u16 as i32) && (c as i32) <= (102u16 as i32)) {
        return ((c as i32) - (97u16 as i32)) + 10;
    }
    return -1i32;
}

/// Read element `i` of a UTF-16 text buffer, treating positions past the end as NUL.
fn unit_at(s: &[u16], i: usize) -> u16 {
    s.get(i).copied().unwrap_or(0)
}

/// True when `c` is one of the ASCII characters in `set` (like `wcschr` for a non-NUL `c`).
fn among(set: &[u8], c: u16) -> bool {
    c != 0 && c < 128 && set.contains(&(c as u8))
}

/// Decode `\U+XXXX` escapes and, for labels, `%%` control codes in place. Text ends at
/// the first NUL or the end of the slice. The result is NUL-terminated when room
/// remains, and its length is returned.
fn decode_codes(s: &mut [u16], label: bool) -> usize {
    let mut r = 0;
    let mut w = 0;
    while unit_at(s, r) != 0 {
        if s[r] == 92 && unit_at(s, r + 1) == 85 && unit_at(s, r + 2) == 43 {
            let mut code: i32 = 0;
            let mut i = 3;
            while i <= 6 {
                let x = hex_digit(unit_at(s, r + i));
                if x < 0 {
                    break;
                }
                code = code * 16 + x;
                i += 1;
            }
            if i == 7 {
                s[w] = if code != 0 { code as u16 } else { 65533 };
                w += 1;
                r += 7;
                continue;
            }
        }
        if label && s[r] == 37 && unit_at(s, r + 1) == 37 && unit_at(s, r + 2) != 0 {
            let c = s[r + 2];
            if among(b"dDpPcC%", c) {
                s[w] = match c {
                    37 => 37,
                    112 | 80 => 177,
                    100 | 68 => 176,
                    _ => 8960,
                };
                w += 1;
                r += 3;
                continue;
            }
            if among(b"uUoOkK", c) {
                r += 3;
                continue;
            }
            let digit = |u: u16| (48..=57).contains(&u);
            if digit(c) && digit(unit_at(s, r + 3)) && digit(unit_at(s, r + 4)) {
                let code =
                    100 * (c as i32 - 48) + 10 * (s[r + 3] as i32 - 48) + (s[r + 4] as i32 - 48);
                s[w] = if code != 0 { code as u16 } else { 65533 };
                w += 1;
                r += 5;
                continue;
            }
        }
        s[w] = s[r];
        w += 1;
        r += 1;
    }
    if w < s.len() {
        s[w] = 0;
    }
    w
}

fn white(c: u16) -> bool {
    return (c as i32) == 32 || (c as i32) == 9 || (c as i32) == 13;
}

/// Position of the first `ch` at or after `from`, stopping at NUL or the slice end.
fn find_wide(s: &[u16], from: usize, ch: u16) -> Option<usize> {
    let mut i = from;
    while unit_at(s, i) != 0 {
        if s[i] == ch {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Remove MTEXT formatting codes in place, keeping paragraph breaks and stacked
/// fractions. Text ends at the first NUL or the slice end. The result is
/// NUL-terminated when room remains, and its length is returned.
fn strip_mtext(s: &mut [u16]) -> usize {
    let mut r = 0;
    let mut w = 0;
    let mut end: Option<usize> = None;
    fn trim(s: &[u16], mut w: usize) -> usize {
        while w > 0 && white(s[w - 1]) {
            w -= 1;
        }
        w
    }
    while unit_at(s, r) != 0 {
        if s[r] == 123 || s[r] == 125 {
            r += 1;
            continue;
        }
        if s[r] == 92 && unit_at(s, r + 1) != 0 {
            let key = s[r + 1];
            if among(b"\\{}~", key) {
                s[w] = if key == 126 { 32 } else { key };
                w += 1;
                r += 2;
                continue;
            }
            if among(b"PNX", key) {
                w = trim(s, w);
                if w > 0 {
                    s[w] = 10;
                    w += 1;
                }
                r += 2;
                continue;
            }
            if among(b"LlOoKk", key) {
                r += 2;
                continue;
            }
            if among(b"ACcFfHQTWpS", key) {
                if end.map_or(true, |e| e < r) {
                    end = find_wide(s, r, 59);
                }
                if let Some(e) = end.filter(|&e| e > r) {
                    if key == 83 {
                        r += 2;
                        while r < e && white(s[r]) {
                            r += 1;
                        }
                        while r < e && !among(b"^/#", s[r]) {
                            s[w] = s[r];
                            w += 1;
                            r += 1;
                        }
                        if r < e {
                            w = trim(s, w);
                            s[w] = 47;
                            w += 1;
                            r += 1;
                            while r < e && white(s[r]) {
                                r += 1;
                            }
                            while r < e {
                                s[w] = s[r];
                                w += 1;
                                r += 1;
                            }
                            w = trim(s, w);
                        }
                    }
                    r = e + 1;
                    end = None;
                    continue;
                }
                /* No terminator: keep the rest of the text verbatim. */
                while unit_at(s, r) != 0 {
                    s[w] = s[r];
                    w += 1;
                    r += 1;
                }
                break;
            }
        }
        s[w] = s[r];
        w += 1;
        r += 1;
    }
    while w > 0 && (white(s[w - 1]) || s[w - 1] == 10) {
        w -= 1;
    }
    if w < s.len() {
        s[w] = 0;
    }
    w
}

/// Break lines at spaces once they reach `limit` characters. Text ends at the
/// first NUL or the slice end.
fn wrap_label(s: &mut [u16], limit: i32) {
    if limit < 4 {
        return;
    }
    let limit = limit as usize;
    let mut line = 0;
    let mut space: Option<usize> = None;
    let mut i = 0;
    while unit_at(s, i) != 0 {
        if s[i] == 10 {
            line = i + 1;
            space = None;
        } else if s[i] == 32 {
            space = Some(i);
        } else if let Some(sp) = space.filter(|&sp| sp > line && i - line >= limit) {
            s[sp] = 10;
            line = sp + 1;
            space = None;
        }
        i += 1;
    }
}

/// The groups of a record not yet read, consumed in order like HATCH data.
struct Cursor<'a> {
    rest: Rec<'a>,
}

fn next_key(s: &Cursor, key: i32) -> bool {
    s.rest.pairs.first().is_some_and(|p| p.code == key)
}

fn seek_key(s: &mut Cursor, key: i32) -> bool {
    while !s.rest.pairs.is_empty() && !next_key(s, key) {
        s.rest.pairs = &s.rest.pairs[1..];
    }
    !s.rest.pairs.is_empty()
}

fn consume(s: &mut Cursor, key: i32, fallback: f64) -> f64 {
    if !next_key(s, key) {
        return fallback;
    }
    let p = s.rest.pairs[0];
    s.rest.pairs = &s.rest.pairs[1..];
    real_value(Some(s.rest.value(p)), fallback)
}

fn qty(s: &mut Cursor, key: i32) -> i32 {
    let val: f64 = consume(s, key, 0.0f64);
    clamp(val, 0.0f64, s.rest.len() as f64) as i32
}

fn pair_pos(s: &mut Cursor, key: i32) -> V {
    let x: f64 = consume(s, key, 0.0f64);
    v(x, consume(s, key + 10, 0.0f64))
}

/// One closed boundary of a hatch.
struct Loop {
    shape: DxfShape,
    bounds: Bounds,
    /// Twice the signed area.
    area: f64,
    /// The smallest boundary around this one.
    parent: Option<usize>,
    /// Whether an odd number of boundaries surround this one.
    hole: bool,
}

fn in_loop(p: V, path: &[DxfVertex]) -> bool {
    let Some(last) = path.last() else {
        return false;
    };
    let mut inside = false;
    let mut b = last.pos;
    for vertex in path {
        let a = vertex.pos;
        if (a.y > p.y) != (b.y > p.y) && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        b = a;
    }
    inside
}

fn flat_vertex(pos: V) -> DxfVertex {
    DxfVertex {
        pos,
        ..Default::default()
    }
}

/// Whether a spline has a supported degree and the knots its points require.
fn spline_fits(degree: usize, points: usize, knots: usize) -> bool {
    (1..=MAX_DEGREE).contains(&degree) && points > degree && knots == points + degree + 1
}

#[no_mangle]
pub unsafe extern "C" fn dxf_bounds(out: *mut Bounds, item: *mut DxfItem) {
    // SAFETY: callers pass valid bounds and item pointers, and a path item owns
    // `n` initialized vertices at `v`.
    let (out, item, vertices) = unsafe {
        let item = &*item;
        let path = item.kind == IMPORT_PATH && item.n > 0 && !item.v.is_null();
        let vertices: &[DxfVertex] = if path {
            std::slice::from_raw_parts(item.v, item.n as usize)
        } else {
            &[]
        };
        (&mut *out, item, vertices)
    };
    dxf_item_bounds(out, item, vertices);
}

/// The dash style for a line type name, judged by the words in it. `dashed` holds
/// the drawing's own line types that have gaps.
fn dash_style(dashed: &HashSet<Vec<u8>>, name: &CStr) -> &'static CStr {
    let name = name.to_bytes();
    let key = name[..name.len().min(255)].to_ascii_uppercase();
    let has = |words: &[&str]| {
        words
            .iter()
            .any(|word| key.windows(word.len()).any(|w| w == word.as_bytes()))
    };
    if matches!(&key[..], b"" | b"CONTINUOUS" | b"BYLAYER" | b"BYBLOCK") {
        c""
    } else if has(&["HIDDEN"]) {
        c"hidden"
    } else if has(&["CENTER", "CENTRE", "PHANTOM", "DASHDOT", "DIVIDE"]) {
        c"center"
    } else if has(&["DOT"]) {
        c"dot"
    } else if has(&["DASH"]) || dashed.contains(&key) {
        c"dashed"
    } else {
        c""
    }
}

fn true_rgb(r: Rec) -> u32 {
    clamp(value_at(r, 420), 0.0f64, 16777215.0f64) as u32
}

/// False when a coordinate group (codes 10-59, 110-149, 210-239) does not hold a
/// finite number within range, which marks a corrupt drawing.
fn finite_coordinates(r: Rec) -> bool {
    r.groups().all(|(key, value)| {
        !matches!(key, 10..=59 | 110..=149 | 210..=239)
            || real_value(Some(value), f64::NAN).is_finite()
    })
}

impl<'a> Decoder<'a> {
    fn new(records: &'a Records) -> Self {
        Self {
            records,
            blocks: Vec::new(),
            visits: 0,
            budget: 64000000,
            chain: [0; MAX_NESTING],
            dashed: HashSet::new(),
            layers: Vec::new(),
            layer_index: HashMap::new(),
            items: Vec::new(),
            units: 0,
            measurement: -1,
            skipped: 0,
            points: 0,
            text_bytes: 0,
            extent: Bounds::default(),
            version: [0; 48],
            failed: false,
        }
    }

    /// The index of a layer, added when the drawing has not named it yet. Fails
    /// the decode and returns None for a name or layer count over the limits.
    fn layer(&mut self, name: &'a CStr) -> Option<usize> {
        let name = if name.is_empty() { c"0" } else { name };
        if name.count_bytes() > 480 {
            self.failed = true;
            return None;
        }
        if let Some(&index) = self.layer_index.get(name) {
            return Some(index);
        }
        let index = self.layers.len();
        if index >= IMPORT_LAYER_LIMIT as usize {
            self.failed = true;
            return None;
        }
        self.layers.push(Layer {
            name,
            rgb: 0x1f1f1f,
            on: true,
            table: None,
            weight: None,
            dash: c"",
            used: 0,
        });
        self.layer_index.insert(name, index);
        Some(index)
    }

    fn table_entry(&mut self, r: Rec<'a>) {
        let name = token(r, 2);
        if name.is_empty() {
            return;
        }
        if entity(r, c"LAYER") {
            let Some(index) = self.layer(name) else {
                return;
            };
            let l = &mut self.layers[index];
            let aci = integer(r, 62, 7);
            let lw = integer(r, 370, -3);
            l.rgb = if field_value(r, 420).is_some() {
                true_rgb(r)
            } else {
                cad_aci(aci)
            };
            l.on = aci >= 0;
            l.table = Some(((integer(r, 70, 0) & 1) != 0, token(r, 6)));
            if lw >= 0 {
                l.weight = Some(lw);
            }
        } else if entity(r, c"LTYPE") {
            let name = name.to_bytes();
            if self.dashed.len() >= IMPORT_LAYER_LIMIT as usize || name.len() > 255 {
                return;
            }
            let gap = |(code, value)| code == 49 && real_value(Some(value), 0.0) < 0.0;
            if r.groups().any(gap) {
                // Upper-cased like the key in `dash_style`.
                self.dashed.insert(name.to_ascii_uppercase());
            }
        }
    }

    fn read_header(&mut self, r: Rec) {
        let mut key: &CStr = c"";
        for (code, value) in r.groups() {
            if code == 9 {
                key = value;
            } else if code == 70 {
                let x = clamp(real_value(Some(value), 0.0), 0.0, 10000.0) as i32;
                if same_name(key, c"$INSUNITS") {
                    self.units = x;
                } else if same_name(key, c"$MEASUREMENT") {
                    self.measurement = x;
                }
            } else if code == 1 && same_name(key, c"$ACADVER") {
                self.version = [0; 48];
                // Keep the last byte as the terminator.
                for (out, &b) in self.version[..47].iter_mut().zip(value.to_bytes()) {
                    *out = b as i8;
                }
            }
        }
    }

    /// Add the block definitions among the records in `range`. False when there
    /// are too many.
    fn read_blocks(&mut self, range: Range<usize>) -> bool {
        let recs = self.records;
        let mut k = range.start;
        while k < range.end {
            let head = recs.get(k);
            if !entity(head, c"BLOCK") {
                k += 1;
                continue;
            }
            let first = k + 1;
            while k < range.end && !entity(recs.get(k), c"ENDBLK") {
                k += 1;
            }
            let mut name = token(head, 2);
            if name.is_empty() {
                name = token(head, 3);
            }
            if !name.is_empty() && (integer(head, 70, 0) & 4) == 0 {
                if self.blocks.len() >= MAX_BLOCKS {
                    return false;
                }
                self.blocks.push(Block {
                    name,
                    base: position(head, 10),
                    first,
                    end: k,
                });
            }
            k += 1;
        }
        true
    }

    /// Read the header, tables and blocks. Returns the records of the last
    /// ENTITIES section, or None when the drawing cannot be used.
    fn scan_file(&mut self) -> Option<Range<usize>> {
        let recs = self.records;
        let mut section = false;
        let mut entities = 0..0;
        let mut i = 0;
        while i < recs.len() && !self.failed {
            let r = recs.get(i);
            i += 1;
            if !entity(r, c"SECTION") {
                continue;
            }
            section = true;
            let name = token(r, 2);
            let from = i;
            while i < recs.len() {
                let next = recs.get(i);
                if entity(next, c"ENDSEC") || entity(next, c"SECTION") || entity(next, c"EOF") {
                    break;
                }
                i += 1;
            }
            let body = from..i;
            if (same_name(name, c"ENTITIES") || same_name(name, c"BLOCKS"))
                && !body.clone().all(|k| finite_coordinates(recs.get(k)))
            {
                return None;
            }
            if same_name(name, c"HEADER") {
                self.read_header(r);
            } else if same_name(name, c"TABLES") {
                for k in body {
                    if self.failed {
                        break;
                    }
                    self.table_entry(recs.get(k));
                }
            } else if same_name(name, c"BLOCKS") {
                if !self.read_blocks(body) {
                    return None;
                }
            } else if same_name(name, c"ENTITIES") {
                entities = body;
            }
        }
        // The order of repeated names decides which definition `crt_search` returns.
        crt_sort(&mut self.blocks, |a, b| name_order(a.name, b.name));
        for l in &mut self.layers {
            if let Some((_, linetype)) = l.table {
                l.dash = dash_style(&self.dashed, linetype);
            }
        }
        (section && !self.failed).then_some(entities)
    }

    /// The layer, color and line style of an entity. None once the decode fails.
    fn style_item(&mut self, r: Rec<'a>, ctx: &Instance) -> Option<DxfShape> {
        let name = token(r, 8);
        let line = token(r, 6);
        let layer = if ctx.depth != 0 && (name.is_empty() || name == c"0") {
            ctx.layer
        } else {
            self.layer(name)?
        };
        let aci = integer(r, 62, 256);
        let lw = integer(r, 370, -1);
        let rgb = if field_value(r, 420).is_some() {
            true_rgb(r)
        } else if aci == 0 && ctx.depth != 0 {
            ctx.color
        } else if aci != 0 && aci != 256 {
            cad_aci(aci)
        } else {
            self.layers[layer].rgb
        };
        Some(DxfShape {
            item: DxfItem {
                layer: layer as i32,
                weight: if lw == -2 { ctx.weight } else { lw },
                rgb,
                ..Default::default()
            },
            dash: if same_name(line, c"BYBLOCK") {
                ctx.dash
            } else {
                dash_style(&self.dashed, line)
            },
            ..Default::default()
        })
    }

    /// Keep a finished item. Paths with fewer than two points are dropped, and an
    /// item without finite bounds or over the limits fails the decode.
    fn emit_item(&mut self, e: DxfShape) {
        if e.item.kind == IMPORT_PATH && e.path.len() < 2 {
            return;
        }
        let bytes = e.label.as_ref().map_or(0, |s| s.count_bytes());
        let mut b = Bounds::default();
        dxf_item_bounds(&mut b, &e.item, &e.path);
        let sum = b.hi.x + b.hi.y + b.lo.x + b.lo.y + e.item.radius + e.item.angle + e.item.height;
        if self.failed
            || !b.valid
            || !sum.is_finite()
            || length(b.hi) > 1e12
            || length(b.lo) > 1e12
            || self.items.len() >= MAX_ITEMS
            || e.path.len() > MAX_VERTICES - self.points
            || bytes > MAX_LABEL_BYTES - self.text_bytes
        {
            self.failed = true;
            return;
        }
        self.points += e.path.len();
        self.text_bytes += bytes;
        grow(&mut self.extent, b.lo);
        grow(&mut self.extent, b.hi);
        self.layers[e.item.layer as usize].used += 1;
        self.items.push(e);
    }

    /// Take `n` steps from the work budget. False once the decode has failed.
    fn spend(&mut self, n: usize) -> bool {
        match self.budget.checked_sub(n) {
            Some(left) => self.budget = left,
            None => self.failed = true,
        }
        !self.failed
    }

    /// Add a vertex. With `unique`, one at the position of the last vertex only
    /// replaces its bulge.
    fn append_vertex(&mut self, path: &mut Vec<DxfVertex>, vertex: DxfVertex, unique: bool) {
        if self.failed {
            return;
        }
        if let Some(last) = path.last_mut() {
            if unique && same_pos(last.pos, vertex.pos) {
                last.bulge = vertex.bulge;
                return;
            }
        }
        if path.len() >= MAX_VERTICES || !self.spend(1) {
            self.failed = true;
            return;
        }
        path.push(vertex);
    }

    fn add_pos(&mut self, path: &mut Vec<DxfVertex>, pos: V) {
        self.append_vertex(path, flat_vertex(pos), true);
    }

    /// Replace every bulge with short straight segments.
    fn flatten_path(&mut self, path: &mut Vec<DxfVertex>, closed: bool) {
        let source = std::mem::take(path);
        for (i, a) in source.iter().enumerate() {
            if self.failed {
                break;
            }
            self.append_vertex(path, DxfVertex { bulge: 0.0, ..*a }, false);
            if i + 1 == source.len() && !closed {
                continue;
            }
            let b = source[(i + 1) % source.len()];
            let Some((c, radius, start, sweep)) = bulge_arc(a.pos, b.pos, a.bulge) else {
                continue;
            };
            let n = fmax(2.0, ceil((fabs(sweep) * 24.0) / 3.141592653589793)) as i32;
            for k in 1..n {
                let angle = start + (sweep * (k as f64)) / (n as f64);
                let vertex = DxfVertex {
                    pos: add(c, rotate(v(radius, 0.0), angle)),
                    z: a.z + ((b.z - a.z) * (k as f64)) / (n as f64),
                    bulge: 0.0,
                };
                self.append_vertex(path, vertex, false);
            }
        }
    }

    /// Map a path to the drawing. Arcs only survive a map that keeps circles round.
    fn transform_path(&mut self, path: &mut Vec<DxfVertex>, closed: bool, m: Map2) {
        if similarity(m) == 0.0 && path.iter().any(|p| p.bulge != 0.0) {
            self.flatten_path(path, closed);
        }
        let reversed = cross(m.u, m.v) < 0.0;
        for p in path {
            p.pos = map_pos(m, p.pos);
            if reversed {
                p.bulge = -p.bulge;
            }
        }
    }

    fn conic(&mut self, mut e: DxfShape, r: Rec, m: Map2) {
        let ellipse = entity(r, c"ELLIPSE");
        let arc = entity(r, c"ARC");
        let c = position(r, 10);
        let major = if ellipse {
            position(r, 11)
        } else {
            v(value_at(r, 40), 0.0)
        };
        let ratio = if ellipse { value_or(r, 40, 1.0) } else { 1.0 };
        let scale = similarity(m);
        if length(major) < 1e-12 || ratio <= 0.0 || (!ellipse && major.x <= 0.0) {
            self.skipped += 1;
            return;
        }
        let flipped = ellipse && value_or(r, 230, 1.0) < 0.0;
        let minor = mul(perp(major), if flipped { -ratio } else { ratio });
        let full = 2.0 * 3.141592653589793;
        let (mut start, end) = if ellipse {
            (value_at(r, 41), value_or(r, 42, full))
        } else if arc {
            (
                (value_at(r, 50) * 3.141592653589793) / 180.0,
                (value_at(r, 51) * 3.141592653589793) / 180.0,
            )
        } else {
            (0.0, full)
        };
        let mut sweep = positive_sweep(end - start);
        e.item.anchor = map_pos(m, c);
        e.item.radius = length(map_dir(m, major));
        if !ellipse && scale > 0.0 {
            e.item.kind = if arc { IMPORT_ARC } else { IMPORT_CIRCLE };
            if arc {
                e.item.sweep = sweep;
                let from = if cross(m.u, m.v) < 0.0 { end } else { start };
                e.item.angle = direction_of(map_dir(m, rotate(major, from)));
            }
        } else {
            e.item.closed = !arc && sweep >= full - 1e-06;
            if e.item.closed {
                start = 0.0;
                sweep = full;
                if scale > 0.0 {
                    e.item.ellipse = true;
                    e.item.angle = direction_of(map_dir(m, major));
                    e.item.height = length(map_dir(m, minor));
                }
            }
            let n = fmax(
                if ellipse { 8.0 } else { 4.0 },
                ceil((sweep * 36.0) / 3.141592653589793 - 1e-12),
            ) as i32;
            let points = n + i32::from(!e.item.closed);
            e.path = (0..points)
                .map(|k| {
                    let a = start + (sweep * (k as f64)) / (n as f64);
                    let point = add(c, add(mul(major, cos(a)), mul(minor, sin(a))));
                    flat_vertex(map_pos(m, point))
                })
                .collect();
        }
        self.emit_item(e);
    }

    fn lightweight_path(&mut self, mut e: DxfShape, r: Rec, ctx: &Instance, leader: bool) {
        e.item.closed = !leader && (integer(r, 70, 0) & 1) != 0;
        let z = if ctx.depth == 0 && !leader && upright(r) {
            value_at(r, 38)
        } else {
            0.0
        };
        let mut pending: Option<DxfVertex> = None;
        for (code, value) in r.groups() {
            if self.failed {
                break;
            }
            if code == 10 {
                let next = DxfVertex {
                    pos: v(real_value(Some(value), 0.0), 0.0),
                    z,
                    bulge: 0.0,
                };
                if let Some(done) = pending.replace(next) {
                    self.append_vertex(&mut e.path, done, !leader);
                }
            } else if let Some(a) = &mut pending {
                if code == 20 {
                    a.pos.y = real_value(Some(value), 0.0);
                } else if !leader && code == 42 {
                    a.bulge = real_value(Some(value), 0.0);
                }
            }
        }
        if let Some(done) = pending {
            self.append_vertex(&mut e.path, done, !leader);
        }
        let map = if leader {
            ctx.map
        } else {
            composition(ctx.map, extrusion(r))
        };
        self.transform_path(&mut e.path, e.item.closed, map);
        self.emit_item(e);
    }

    /// A polygon mesh (rows and columns) or a polyface mesh (indexed faces).
    fn poly_mesh(
        &mut self,
        mut style: DxfShape,
        r: Rec,
        ctx: &Instance,
        flags: i32,
        body: Range<usize>,
    ) {
        let recs = self.records;
        let mut verts: Vec<DxfVertex> = Vec::new();
        style.item.mesh = ctx.depth == 0;
        for i in body.clone() {
            if self.failed {
                break;
            }
            let vtx = recs.get(i);
            if (flags & 64) != 0 && mesh_face(vtx) {
                continue;
            }
            let z = if ctx.depth != 0 {
                0.0
            } else {
                value_at(vtx, 30)
            };
            let vertex = DxfVertex {
                pos: map_pos(ctx.map, position(vtx, 10)),
                z,
                bulge: 0.0,
            };
            self.append_vertex(&mut verts, vertex, false);
        }
        if (flags & 64) != 0 {
            for i in body {
                if self.failed {
                    break;
                }
                let face = recs.get(i);
                if !mesh_face(face) {
                    continue;
                }
                let mut e = style.clone();
                e.item.closed = true;
                for key in 71..=74 {
                    // Vertices count from 1, and a minus sign marks a hidden edge.
                    let index = integer(face, key, 0).unsigned_abs() as usize;
                    if let Some(&vertex) = index.checked_sub(1).and_then(|i| verts.get(i)) {
                        self.append_vertex(&mut e.path, vertex, false);
                    }
                }
                self.emit_item(e);
            }
        } else if !verts.is_empty() {
            let count = verts.len();
            let cols = clamp(integer(r, 72, 1) as f64, 1.0, count as f64) as usize;
            let most = (count + cols - 1) / cols;
            let rows = clamp(integer(r, 71, 1) as f64, 1.0, most as f64) as usize;
            for k in 0..rows + cols {
                if self.failed {
                    break;
                }
                let mut e = style.clone();
                let (first, step, n, closed) = if k < rows {
                    (k * cols, 1, cols, 32)
                } else {
                    (k - rows, cols, rows, 1)
                };
                e.item.closed = (flags & closed) != 0;
                for vertex in verts.iter().skip(first).step_by(step).take(n) {
                    self.append_vertex(&mut e.path, *vertex, false);
                }
                self.emit_item(e);
            }
        }
    }

    /// An old-style polyline, whose vertices are the records in `body`.
    fn polyline(&mut self, mut e: DxfShape, r: Rec, ctx: &Instance, body: Range<usize>) {
        let flags = integer(r, 70, 0);
        if (flags & (16 | 64)) != 0 {
            self.poly_mesh(e, r, ctx, flags, body);
            return;
        }
        let recs = self.records;
        let poly3d = (flags & 8) != 0;
        let elevation = if ctx.depth == 0 && upright(r) {
            value_at(r, 30)
        } else {
            0.0
        };
        e.item.closed = (flags & 1) != 0;
        for i in body {
            if self.failed {
                break;
            }
            let vertex = recs.get(i);
            if (integer(vertex, 70, 0) & 16) != 0 {
                continue;
            }
            let vertex = DxfVertex {
                pos: position(vertex, 10),
                z: if ctx.depth == 0 && poly3d {
                    value_at(vertex, 30)
                } else {
                    elevation
                },
                bulge: if poly3d { 0.0 } else { value_at(vertex, 42) },
            };
            self.append_vertex(&mut e.path, vertex, true);
        }
        let map = if poly3d {
            ctx.map
        } else {
            composition(ctx.map, extrusion(r))
        };
        self.transform_path(&mut e.path, e.item.closed, map);
        self.emit_item(e);
    }

    fn solid_face(&mut self, mut e: DxfShape, r: Rec, ctx: &Instance) {
        let fill = !entity(r, c"3DFACE");
        let mesh = ctx.depth == 0 && !fill;
        e.item.fill = fill;
        e.item.mesh = mesh;
        e.item.closed = true;
        let fourth = field_value(r, 13).is_some()
            && (!same_pos(position(r, 12), position(r, 13))
                || (mesh && field_value(r, 33).is_some() && value_at(r, 32) != value_at(r, 33)));
        // Solids list their corners in a Z pattern, faces in order.
        let keys: &[i32] = match (fourth, fill) {
            (false, _) => &[10, 11, 12],
            (true, true) => &[10, 11, 13, 12],
            (true, false) => &[10, 11, 12, 13],
        };
        for &key in keys {
            let vertex = DxfVertex {
                pos: position(r, key),
                z: if mesh { value_at(r, key + 20) } else { 0.0 },
                bulge: 0.0,
            };
            self.append_vertex(&mut e.path, vertex, false);
        }
        let map = if fill {
            composition(ctx.map, extrusion(r))
        } else {
            ctx.map
        };
        self.transform_path(&mut e.path, true, map);
        self.emit_item(e);
    }

    /// The text of a label without its formatting codes. None when it is blank or
    /// over the limits.
    fn label_value(&mut self, r: Rec, multi: bool, height: f64) -> Option<CString> {
        let parts = || {
            let more = r.groups().filter(|&(code, _)| multi && code == 3);
            more.map(|(_, value)| value).chain([token(r, 1)])
        };
        let bytes: usize = parts().map(CStr::count_bytes).sum();
        if bytes == 0 {
            return None;
        }
        if bytes > MAX_LABEL || !self.spend(bytes) {
            self.failed = true;
            return None;
        }
        let mut raw: Vec<u8> = Vec::with_capacity(bytes);
        parts().for_each(|part| raw.extend_from_slice(part.to_bytes()));
        let mut units: Vec<u16> = String::from_utf8_lossy(&raw)
            .encode_utf16()
            .chain([0])
            .collect();
        let mut n = decode_codes(&mut units, true);
        if multi {
            n = strip_mtext(&mut units);
            if height > 0.0 {
                let limit = value_at(r, 41) / (height * 0.62);
                wrap_label(&mut units, clamp(limit, 0.0, MAX_LABEL as f64) as i32);
            }
        }
        let text = &units[..n];
        if text.iter().all(|&c| among(b" \r\n\t", c)) {
            return None;
        }
        CString::new(String::from_utf16_lossy(text)).ok()
    }

    fn text_entity(&mut self, mut e: DxfShape, r: Rec, mut m: Map2) {
        let multi = entity(r, c"MTEXT");
        if entity(r, c"ATTRIB") && (integer(r, 70, 0) & 1) != 0 {
            return;
        }
        let h = value_or(r, 40, 1.0);
        let mut a = (value_at(r, 50) * 3.141592653589793) / 180.0;
        e.label = self.label_value(r, multi, h);
        if e.label.is_none() {
            return;
        }
        e.item.kind = IMPORT_LABEL;
        let mut pivot = position(r, 10);
        if multi {
            let attachment = integer(r, 71, 1).clamp(1, 9) - 1;
            e.item.align = attachment % 3;
            e.item.baseline = 2 - attachment / 3;
            if field_value(r, 11).is_some() {
                a = atan2(value_at(r, 21), value_at(r, 11));
            }
        } else {
            let horizontal = integer(r, 72, 0);
            let vertical = integer(r, 73, 0);
            if (horizontal != 0 || vertical != 0)
                && horizontal != 3
                && horizontal != 5
                && field_value(r, 11).is_some()
            {
                pivot = position(r, 11);
            }
            e.item.align = match horizontal {
                1 | 4 => 1,
                2 => 2,
                _ => 0,
            };
            e.item.baseline = match (horizontal, vertical) {
                (4, _) | (_, 2) => 1,
                (_, 3) => 2,
                _ => 0,
            };
            m = composition(m, extrusion(r));
        }
        let dir = v(cos(a), sin(a));
        e.item.anchor = map_pos(m, pivot);
        e.item.angle = direction_of(map_dir(m, dir));
        let scale = length(map_dir(m, perp(dir)));
        e.item.height = if h > 0.0 {
            h * (if scale > 0.0 { scale } else { 1.0 })
        } else {
            1.0
        };
        self.emit_item(e);
    }

    /// Evaluate a rational spline in homogeneous coordinates with de Boor's
    /// algorithm. Control vertices use z as the weight, not a survey elevation.
    /// Without usable knots the control points become a plain path.
    fn sample_spline(
        &mut self,
        out: &mut Vec<DxfVertex>,
        ctrl: &[DxfVertex],
        degree: i32,
        knots: &[f64],
        limit: usize,
        unique: bool,
    ) {
        let count = ctrl.len();
        let degree = usize::try_from(degree).unwrap_or(0);
        if !spline_fits(degree, count, knots.len()) || knots[count] <= knots[degree] {
            for c in ctrl {
                self.append_vertex(out, flat_vertex(c.pos), unique);
            }
            return;
        }
        let n = (count * 8).max(16).min(limit);
        if !self.spend(((n + 1) * degree * (degree + 1)) / 2) {
            return;
        }
        let start = knots[degree];
        let end = knots[count];
        let dt = end - start;
        let mut k = degree;
        for s in 0..=n {
            if self.failed {
                break;
            }
            let t = if s == n {
                end
            } else {
                start + (dt * (s as f64)) / (n as f64)
            };
            while k < count - 1 && knots[k + 1] <= t && knots[k + 1] < end {
                k += 1;
            }
            let mut coords = [V::default(); MAX_DEGREE + 1];
            let mut w = [0.0f64; MAX_DEGREE + 1];
            for (j, vertex) in ctrl[k - degree..=k].iter().enumerate() {
                w[j] = vertex.z;
                coords[j] = mul(vertex.pos, vertex.z);
            }
            for step in 1..=degree {
                for j in (step..=degree).rev() {
                    let i = k - degree + j;
                    let delta = knots[i + degree - step + 1] - knots[i];
                    let u = if delta != 0.0 {
                        (t - knots[i]) / delta
                    } else {
                        0.0
                    };
                    coords[j] = add(mul(coords[j - 1], 1.0 - u), mul(coords[j], u));
                    w[j] = (1.0 - u) * w[j - 1] + u * w[j];
                }
            }
            let weight = w[degree];
            let divisor = if weight != 0.0 { 1.0 / weight } else { 1.0 };
            let point = mul(coords[degree], divisor);
            self.append_vertex(out, flat_vertex(point), unique);
        }
    }

    /// Draw a smooth curve through fit points, eight segments between each pair.
    fn sample_fit_points(&mut self, out: &mut Vec<DxfVertex>, fit: &[DxfVertex]) {
        if fit.len() < 3 {
            for p in fit {
                self.add_pos(out, p.pos);
            }
            return;
        }
        self.add_pos(out, fit[0].pos);
        for i in 0..fit.len() - 1 {
            if self.failed {
                break;
            }
            let a = fit[i.saturating_sub(1)].pos;
            let b = fit[i].pos;
            let c = fit[i + 1].pos;
            let end = fit[(i + 2).min(fit.len() - 1)].pos;
            for s in 1..=8 {
                let t = (s as f64) / 8.0;
                let t2 = t * t;
                let t3 = t2 * t;
                let pos = add(
                    add(
                        mul(a, ((-t) + 2.0 * t2) - t3),
                        mul(b, (2.0 - 5.0 * t2) + 3.0 * t3),
                    ),
                    add(mul(c, (t + 4.0 * t2) - 3.0 * t3), mul(end, (-t2) + t3)),
                );
                self.append_vertex(out, flat_vertex(mul(pos, 0.5)), false);
            }
        }
    }

    fn spline_entity(&mut self, mut e: DxfShape, r: Rec, m: Map2) {
        let mut ctrl: Vec<DxfVertex> = Vec::new();
        let mut fit: Vec<DxfVertex> = Vec::new();
        let mut knots: Vec<f64> = Vec::new();
        let mut weights: Vec<f64> = Vec::new();
        let degree = integer(r, 71, 3);
        for (code, value) in r.groups() {
            if self.failed {
                break;
            }
            let x = |fallback| real_value(Some(value), fallback);
            match code {
                10 | 11 => {
                    let vertex = DxfVertex {
                        pos: v(x(0.0), 0.0),
                        z: 1.0,
                        bulge: 0.0,
                    };
                    let path = if code == 10 { &mut ctrl } else { &mut fit };
                    self.append_vertex(path, vertex, false);
                }
                20 | 21 => {
                    let path = if code == 20 { &mut ctrl } else { &mut fit };
                    if let Some(last) = path.last_mut() {
                        last.pos.y = x(0.0);
                    }
                }
                40 => knots.push(x(0.0)),
                41 => weights.push(x(1.0)),
                _ => {}
            }
        }
        if weights.len() == ctrl.len() {
            for (c, &weight) in ctrl.iter_mut().zip(&weights) {
                c.z = weight;
            }
        }
        e.item.closed = (integer(r, 70, 0) & 1) != 0;
        let order = usize::try_from(degree).unwrap_or(0);
        if fit.len() >= 2 && !spline_fits(order, ctrl.len(), knots.len()) {
            self.sample_fit_points(&mut e.path, &fit);
        } else {
            self.sample_spline(&mut e.path, &ctrl, degree, &knots, 512, false);
        }
        self.transform_path(&mut e.path, e.item.closed, m);
        self.emit_item(e);
    }

    fn boundary_spline(&mut self, s: &mut Cursor, path: &mut Vec<DxfVertex>) {
        let degree = clamp(consume(s, 94, 3.0), 1.0, 33.0) as i32;
        let rational = consume(s, 73, 0.0) != 0.0;
        consume(s, 74, 0.0);
        let nk = qty(s, 95) as usize;
        let nc = qty(s, 96);
        let mut knots: Vec<f64> = Vec::new();
        let mut ctrl: Vec<DxfVertex> = Vec::new();
        let mut fit: Vec<DxfVertex> = Vec::new();
        while knots.len() < nk && next_key(s, 40) {
            knots.push(consume(s, 40, 0.0));
        }
        for _ in 0..nc {
            if !next_key(s, 10) || self.failed {
                break;
            }
            let vertex = DxfVertex {
                pos: pair_pos(s, 10),
                z: if rational { consume(s, 42, 1.0) } else { 1.0 },
                bulge: 0.0,
            };
            self.append_vertex(&mut ctrl, vertex, false);
        }
        // Group 97 counts fit points here, or the boundary's source objects later.
        if next_key(s, 97)
            && (real_value(s.rest.groups().next().map(|(_, value)| value), -1.0) == 0.0
                || s.rest.pairs.get(1).is_some_and(|p| p.code == 11))
        {
            for _ in 0..qty(s, 97) {
                if !next_key(s, 11) || self.failed {
                    break;
                }
                let pos = pair_pos(s, 11);
                self.append_vertex(&mut fit, flat_vertex(pos), false);
            }
        }
        if next_key(s, 12) {
            pair_pos(s, 12);
        }
        if next_key(s, 13) {
            pair_pos(s, 13);
        }
        if fit.len() >= 2 && !spline_fits(degree as usize, ctrl.len(), knots.len()) {
            self.sample_fit_points(path, &fit);
        } else {
            self.sample_spline(path, &ctrl, degree, &knots, 256, true);
        }
    }

    fn boundary_arc(&mut self, s: &mut Cursor, path: &mut Vec<DxfVertex>, ellipse: bool) {
        let c = pair_pos(s, 10);
        let major = if ellipse {
            pair_pos(s, 11)
        } else {
            v(consume(s, 40, 0.0), 0.0)
        };
        let ratio = if ellipse { consume(s, 40, 1.0) } else { 1.0 };
        let minor = mul(perp(major), ratio);
        let mut a = (consume(s, 50, 0.0) * 3.141592653589793) / 180.0;
        let mut end = (consume(s, 51, 0.0) * 3.141592653589793) / 180.0;
        if ellipse && ratio > 0.0 {
            a = atan2(sin(a), ratio * cos(a));
            end = atan2(sin(end), ratio * cos(end));
        }
        let dir = if consume(s, 73, 1.0) != 0.0 {
            1.0
        } else {
            -1.0
        };
        let sweep = positive_sweep(end - a);
        let n = fmax(
            if ellipse { 6.0 } else { 4.0 },
            ceil((sweep * 30.0) / 3.141592653589793 - 1e-12),
        ) as i32;
        for i in 0..=n {
            let t = dir * (a + (sweep * (i as f64)) / (n as f64));
            self.add_pos(path, add(c, add(mul(major, cos(t)), mul(minor, sin(t)))));
        }
    }

    /// Read one closed HATCH boundary from its groups.
    fn boundary(&mut self, s: &mut Cursor, path: &mut Vec<DxfVertex>) {
        let flags = clamp(consume(s, 92, 0.0), 0.0, 65535.0) as i32;
        if (flags & 2) != 0 {
            let bulges = consume(s, 72, 0.0) != 0.0;
            consume(s, 73, 0.0);
            for _ in 0..qty(s, 93) {
                if !next_key(s, 10) || self.failed {
                    break;
                }
                let vertex = DxfVertex {
                    pos: pair_pos(s, 10),
                    z: 0.0,
                    bulge: if bulges { consume(s, 42, 0.0) } else { 0.0 },
                };
                self.append_vertex(path, vertex, false);
            }
            if bulges {
                self.flatten_path(path, true);
            }
        } else {
            for _ in 0..qty(s, 93) {
                if !next_key(s, 72) || self.failed {
                    break;
                }
                let kind = consume(s, 72, 0.0);
                if kind == 1.0 {
                    self.add_pos(path, pair_pos(s, 10));
                    self.add_pos(path, pair_pos(s, 11));
                } else if kind == 2.0 || kind == 3.0 {
                    self.boundary_arc(s, path, kind == 3.0);
                } else if kind == 4.0 {
                    self.boundary_spline(s, path);
                } else {
                    break;
                }
            }
        }
        if let [first, .., last] = &path[..] {
            if same_pos(first.pos, last.pos) {
                path.pop();
            }
        }
        if next_key(s, 97) {
            for _ in 0..qty(s, 97) {
                if !next_key(s, 330) {
                    break;
                }
                consume(s, 330, 0.0);
            }
        }
    }

    /// Join a hole to the nearest outer vertex with a doubled, zero-area edge.
    /// The resulting contour retains islands under even-odd and winding fills.
    fn bridge_hole(&mut self, outer: &mut Vec<DxfVertex>, hole: &[DxfVertex]) {
        let Some(&entry) = hole.first() else {
            return;
        };
        let n = outer.len() + hole.len() + 2;
        if n > MAX_VERTICES || !self.spend(n) {
            self.failed = true;
            return;
        }
        let mut best = 0;
        let mut shortest = f64::INFINITY;
        for (i, p) in outer.iter().enumerate() {
            let distance = dist(p.pos, entry.pos);
            if distance < shortest {
                shortest = distance;
                best = i;
            }
        }
        let exit = outer[best];
        let detour = hole.iter().copied().chain([entry, exit]);
        outer.splice(best + 1..best + 1, detour);
    }

    /// Nest the boundaries of a hatch, then emit each outer one with its holes cut.
    fn emit_hatches(&mut self, mut loops: Vec<Loop>) {
        let n = loops.len();
        if n > MAX_LOOPS || !self.spend(n * n) {
            self.failed = true;
            return;
        }
        for i in 0..n {
            let area = fabs(loops[i].area);
            let probe = loops[i].shape.path[0].pos;
            let mut hole = false;
            let mut parent: Option<usize> = None;
            for (j, b) in loops.iter().enumerate() {
                if fabs(b.area) <= area
                    || probe.x < b.bounds.lo.x
                    || probe.x > b.bounds.hi.x
                    || probe.y < b.bounds.lo.y
                    || probe.y > b.bounds.hi.y
                {
                    continue;
                }
                if !self.spend(b.shape.path.len()) {
                    return;
                }
                if !in_loop(probe, &b.shape.path) {
                    continue;
                }
                hole = !hole;
                if parent.map_or(true, |p| fabs(b.area) < fabs(loops[p].area)) {
                    parent = Some(j);
                }
            }
            loops[i].hole = hole;
            loops[i].parent = parent;
        }
        for i in 0..n {
            if self.failed {
                break;
            }
            if loops[i].hole {
                continue;
            }
            let mut outer = std::mem::take(&mut loops[i].shape);
            // Holes run against their outer boundary.
            let mut turn = loops[i].area < 0.0;
            for hole in &mut loops {
                if self.failed {
                    break;
                }
                if hole.parent != Some(i) || !hole.hole {
                    continue;
                }
                if std::mem::take(&mut turn) {
                    outer.path.reverse();
                }
                if hole.area >= 0.0 {
                    hole.shape.path.reverse();
                }
                self.bridge_hole(&mut outer.path, &hole.shape.path);
            }
            self.emit_item(outer);
        }
    }

    fn hatch_entity(&mut self, style: DxfShape, r: Rec, m: Map2) {
        let mut s = Cursor { rest: r };
        if !seek_key(&mut s, 91) {
            return;
        }
        let paths = qty(&mut s, 91);
        let mut loops: Vec<Loop> = Vec::new();
        let mut total = 0;
        for _ in 0..paths {
            if self.failed || !seek_key(&mut s, 92) {
                break;
            }
            let mut shape = style.clone();
            shape.item.closed = true;
            self.boundary(&mut s, &mut shape.path);
            if shape.path.len() < 3 || self.failed {
                continue;
            }
            total += shape.path.len();
            if total > MAX_VERTICES || loops.len() >= MAX_LOOPS {
                self.failed = true;
                break;
            }
            self.transform_path(&mut shape.path, true, m);
            let path = &shape.path;
            let mut bounds = Bounds::default();
            let mut area = 0.0;
            for (i, p) in path.iter().enumerate() {
                grow(&mut bounds, p.pos);
                area += cross(p.pos, path[(i + 1) % path.len()].pos);
            }
            loops.push(Loop {
                shape,
                bounds,
                area,
                parent: None,
                hole: false,
            });
        }
        // The pattern follows the boundaries.
        let lines = Rec {
            name: c"",
            ..s.rest
        };
        let solid = integer(r, 70, 0) == 1
            || same_name(token(r, 2), c"SOLID")
            || integer(lines, 450, 0) == 1;
        let degrees = value_or(lines, 53, value_or(lines, 52, 45.0));
        let angle = (degrees * 3.141592653589793) / 180.0;
        let dir = v(cos(angle), sin(angle));
        let mut spacing = fabs(cross(dir, v(value_at(lines, 45), value_at(lines, 46))));
        if !(spacing > 0.0) {
            spacing = fmax(value_or(lines, 41, 1.0), 1e-06);
        }
        let scale = sqrt(fabs(cross(m.u, m.v)));
        for l in &mut loops {
            let e = &mut l.shape.item;
            e.fill = solid;
            if !solid {
                e.hatch = true;
                e.angle = direction_of(map_dir(m, dir));
                e.spacing = spacing * (if scale != 0.0 { scale } else { 1.0 });
            }
        }
        if !self.failed {
            self.emit_hatches(loops);
        }
    }

    /// Draw a block reference or dimension. Unknown blocks, blocks inside
    /// themselves and references nested too deeply are skipped.
    fn insert_block(&mut self, e: DxfShape, r: Rec, ctx: &Instance) {
        let name = token(r, 2);
        let index = crt_search(&self.blocks, |b| name_order(name, b.name))
            .filter(|index| ctx.depth < MAX_NESTING && !self.chain[..ctx.depth].contains(index));
        let Some(index) = index else {
            self.skipped += 1;
            return;
        };
        let block = self.blocks[index];
        self.chain[ctx.depth] = index;
        let mut child = Instance {
            map: ctx.map,
            layer: e.item.layer as usize,
            weight: e.item.weight,
            depth: ctx.depth + 1,
            color: e.item.rgb,
            dash: e.dash,
        };
        if entity(r, c"DIMENSION") {
            self.expand(block.first..block.end, &child);
            return;
        }
        let angle = (value_at(r, 50) * 3.141592653589793) / 180.0;
        let scale = |key| {
            let x = value_or(r, key, 1.0);
            if x == 0.0 {
                1.0
            } else {
                x
            }
        };
        let (sx, sy) = (scale(41), scale(42));
        let dir = v(cos(angle), sin(angle));
        let base = composition(
            composition(ctx.map, extrusion(r)),
            Map2 {
                u: dir,
                v: perp(dir),
                origin: position(r, 10),
            },
        );
        let cols = integer(r, 70, 1).clamp(1, 100);
        let rows = integer(r, 71, 1).clamp(1, 100);
        let dx = value_at(r, 44);
        let dy = value_at(r, 45);
        if !self.spend((rows * cols) as usize) {
            return;
        }
        for j in 0..rows {
            for k in 0..cols {
                if self.failed {
                    return;
                }
                let offset = v(
                    (k as f64) * dx - sx * block.base.x,
                    (j as f64) * dy - sy * block.base.y,
                );
                let cell = Map2 {
                    u: v(sx, 0.0),
                    v: v(0.0, sy),
                    origin: offset,
                };
                child.map = composition(base, cell);
                self.expand(block.first..block.end, &child);
            }
        }
    }

    /// Decode the entities in a range of records.
    fn expand(&mut self, range: Range<usize>, ctx: &Instance) {
        let recs = self.records;
        let mut i = range.start;
        while i < range.end && !self.failed {
            let r = recs.get(i);
            i += 1;
            self.visits += 1;
            if self.visits > MAX_VISITS || !self.spend(r.len() + 1) {
                self.failed = true;
                return;
            }
            let poly = entity(r, c"POLYLINE");
            let start = i;
            while poly && i < range.end && entity(recs.get(i), c"VERTEX") {
                if !self.spend(recs.get(i).len() + 1) {
                    return;
                }
                i += 1;
            }
            if entity(r, c"SEQEND") || entity(r, c"ATTDEF") || integer(r, 60, 0) == 1 {
                continue;
            }
            if ctx.depth == 0 && integer(r, 67, 0) == 1 {
                self.skipped += 1;
                continue;
            }
            let Some(mut e) = self.style_item(r, ctx) else {
                return;
            };
            let m = ctx.map;
            // Only top-level entities carry survey elevations.
            let elevation = |key| {
                if ctx.depth != 0 {
                    0.0
                } else {
                    value_at(r, key)
                }
            };
            if entity(r, c"LINE") {
                let end = |k| DxfVertex {
                    pos: map_pos(m, position(r, 10 + k)),
                    z: elevation(30 + k),
                    bulge: 0.0,
                };
                e.path = vec![end(0), end(1)];
                self.emit_item(e);
            } else if entity(r, c"POINT") {
                e.item.kind = IMPORT_POINT;
                e.item.anchor = map_pos(m, position(r, 10));
                e.item.z = elevation(30);
                self.emit_item(e);
            } else if poly {
                self.polyline(e, r, ctx, start..i);
            } else if entity(r, c"LWPOLYLINE") {
                self.lightweight_path(e, r, ctx, false);
            } else if entity(r, c"LEADER") {
                self.lightweight_path(e, r, ctx, true);
            } else if entity(r, c"CIRCLE") || entity(r, c"ARC") {
                self.conic(e, r, composition(m, extrusion(r)));
            } else if entity(r, c"ELLIPSE") {
                self.conic(e, r, m);
            } else if entity(r, c"TEXT") || entity(r, c"MTEXT") || entity(r, c"ATTRIB") {
                self.text_entity(e, r, m);
            } else if entity(r, c"3DFACE") || entity(r, c"SOLID") || entity(r, c"TRACE") {
                self.solid_face(e, r, ctx);
            } else if entity(r, c"SPLINE") {
                self.spline_entity(e, r, m);
            } else if entity(r, c"HATCH") {
                self.hatch_entity(e, r, composition(m, extrusion(r)));
            } else if entity(r, c"INSERT") || entity(r, c"DIMENSION") {
                self.insert_block(e, r, ctx);
            } else {
                self.skipped += 1;
            }
        }
    }

    /// Decode the whole drawing. False when it is corrupt, over a limit or empty.
    fn run(&mut self) -> bool {
        let Some(entities) = self.scan_file() else {
            return false;
        };
        let Some(layer) = self.layer(c"0") else {
            return false;
        };
        let top = Instance {
            map: IDENTITY,
            layer,
            weight: -1,
            depth: 0,
            color: 0,
            dash: c"",
        };
        self.expand(entities, &top);
        !self.failed && !self.items.is_empty()
    }

    fn finish(self) -> DecodedDxf {
        let header = DxfHeader {
            count: self.items.len() as i32,
            units: self.units,
            measurement: self.measurement,
            skipped: self.skipped,
            points: self.points,
            text_bytes: self.text_bytes,
            extent: self.extent,
            version: self.version,
        };
        DecodedDxf {
            header,
            layers: layer_list(&self.layers),
            shapes: self.items,
        }
    }
}

/// All references into a decoded drawing are tied to this owner.
pub(crate) struct DecodedDxf {
    pub(crate) header: DxfHeader,
    pub(crate) layers: json::Owned,
    pub(crate) shapes: Vec<DxfShape>,
}

impl DecodedDxf {
    pub(crate) fn read(path: &[u16]) -> Option<Self> {
        Self::decode(&read_source(path)?)
    }

    pub(crate) fn decode(input: &[u8]) -> Option<Self> {
        if input.is_empty() || input.len() > MAX_SOURCE {
            return None;
        }
        let records = drawing_utf8(input).and_then(read_records)?;
        let mut decoder = Decoder::new(&records);
        decoder.run().then(|| decoder.finish())
    }

    /// The native host releases all storage with free_dxf, even if it
    /// changes counts or pointers in the public view.
    pub(crate) fn into_native(self) -> *mut DxfFile {
        let mut layers = self.layers;
        let mut paths = Vec::new();
        let mut labels = Vec::new();
        // The vectors and strings move. Their heap buffers stay put and are
        // never resized after the item takes its pointer.
        let mut items: Vec<DxfItem> = self
            .shapes
            .into_iter()
            .map(|mut shape| {
                let mut item = shape.item;
                item.dash = shape.dash.as_ptr().cast_mut();
                item.n = shape.path.len() as i32;
                if !shape.path.is_empty() {
                    item.v = shape.path.as_mut_ptr();
                    paths.push(shape.path);
                }
                if let Some(label) = shape.label {
                    item.label = label.as_ptr().cast_mut();
                    labels.push(label);
                }
                item
            })
            .collect();
        let h = self.header;
        let file = DxfFile {
            layers: layers.as_mut_ptr(),
            items: items.as_mut_ptr(),
            count: h.count,
            capacity: h.count,
            units: h.units,
            measurement: h.measurement,
            skipped: h.skipped,
            points: h.points,
            text_bytes: h.text_bytes,
            extent: h.extent,
            version: h.version,
        };
        Box::into_raw(Box::new(NativeDrawing {
            file,
            layers,
            items,
            paths,
            labels,
        }))
        .cast()
    }
}

// The first field is the view used by the existing DXF and DWG callers.
// Keep ownership independent of the pointers and counts in that view.
#[repr(C)]
struct NativeDrawing {
    file: DxfFile,
    layers: json::Owned,
    items: Vec<DxfItem>,
    paths: Vec<Vec<DxfVertex>>,
    labels: Vec<CString>,
}

/// The drawing's layers as a new JSON array, which the caller owns.
fn layer_list(layers: &[Layer]) -> json::Owned {
    let mut list = json::Owned::empty_array();
    let mut rows = list.edit();
    for l in layers {
        let mut row = rows.append_object();
        let color = CString::new(format!("#{:06x}", l.rgb & 0xffffff)).unwrap_or_default();
        row.set_text(c"name", l.name);
        row.set_text(c"color", &color);
        row.set_flag(c"on", l.on);
        if let Some((frozen, linetype)) = l.table {
            row.set_flag(c"frozen", frozen);
            row.set_text(c"ltype", linetype);
        }
        if let Some(weight) = l.weight {
            row.set_number(c"lw", weight as f64);
        }
        if !l.dash.is_empty() {
            row.set_text(c"dash", l.dash);
        }
        if l.used != 0 {
            row.set_number(c"count", l.used as f64);
        }
    }
    list
}

/// # Safety
/// `f` must be null or a drawing from `parse_dxf` or `read_dxf` that has not been
/// released. Nothing may use it afterwards.
#[no_mangle]
pub unsafe extern "C" fn free_dxf(f: *mut DxfFile) {
    if !f.is_null() {
        // SAFETY: into_native returns the first field of this repr(C)
        // allocation. Its private owners release all resources exactly once.
        unsafe { std::mem::drop(Box::from_raw(f.cast::<NativeDrawing>())) };
    }
}

/// # Safety
/// `data` must be null or point to `size` readable bytes that do not change during
/// the call. The caller releases the result with `free_dxf`.
#[no_mangle]
pub unsafe extern "C" fn parse_dxf(data: *mut i8, size: usize) -> *mut DxfFile {
    if data.is_null() || size == 0 || size > MAX_SOURCE {
        return null_mut();
    }
    // SAFETY: the caller passes `size` readable bytes at `data`.
    DecodedDxf::decode(unsafe { std::slice::from_raw_parts(data.cast::<u8>(), size) })
        .map_or(null_mut(), DecodedDxf::into_native)
}

/// Read a whole file of at most `MAX_SOURCE` bytes.
fn read_source(path: &[u16]) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(OsString::from_wide(path)).ok()?;
    let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
    if len == 0 || len > MAX_SOURCE {
        return None;
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).ok()?;
    bytes.resize(len, 0);
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

/// # Safety
/// `path` must be null or NUL-terminated UTF-16. The caller releases the result
/// with `free_dxf`.
#[no_mangle]
pub unsafe extern "C" fn read_dxf(path: *mut u16) -> *mut DxfFile {
    // SAFETY: the caller passes terminated text that does not change during the call.
    let path = unsafe { crate::files::wide_units(path) };
    DecodedDxf::read(path).map_or(null_mut(), DecodedDxf::into_native)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn text(s: &[u16]) -> String {
        let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
        String::from_utf16(&s[..n]).unwrap()
    }

    #[test]
    fn decodes_unicode_and_control_codes() {
        let mut s = wide("A\\U+00B0B%%d%%p%%c%%%%%u%%123\\U+12");
        let n = decode_codes(&mut s, true);
        assert_eq!(text(&s), "A\u{b0}B\u{b0}\u{b1}\u{2300}%{\\U+12");
        assert_eq!(n, text(&s).encode_utf16().count());
        let mut s = wide("%%d\\U+0000");
        decode_codes(&mut s, false);
        assert_eq!(text(&s), "%%d\u{fffd}");
        let mut unterminated: Vec<u16> = "\\U+0041x".encode_utf16().collect();
        assert_eq!(decode_codes(&mut unterminated, false), 2);
    }

    #[test]
    fn strips_mtext_formatting() {
        let mut s = wide("{\\fArial|b0;Hello}  \\Pworld\\~x\\\\");
        strip_mtext(&mut s);
        assert_eq!(text(&s), "Hello\nworld x\\");
        let mut s = wide("\\S 1 ^ 2;in\\P\\P");
        strip_mtext(&mut s);
        assert_eq!(text(&s), "1/2in");
        let mut s = wide("a\\Hunterminated");
        strip_mtext(&mut s);
        assert_eq!(text(&s), "a\\Hunterminated");
    }

    #[test]
    fn wraps_long_lines_at_spaces() {
        let mut s = wide("one two three four");
        wrap_label(&mut s, 6);
        assert_eq!(text(&s), "one\ntwo\nthree\nfour");
        let mut s = wide("one two");
        wrap_label(&mut s, 3);
        assert_eq!(text(&s), "one two");
    }

    #[test]
    fn reads_codepage_from_header() {
        let dxf = b"0\r\nSECTION\r\n2\r\nHEADER\r\n9\r\n$ACADVER\r\n1\r\nAC1015\r\n9\r\n$DWGCODEPAGE\r\n3\r\nANSI_1251\r\n0\r\nENDSEC\r\n";
        assert_eq!(drawing_codepage(dxf), 1251);
        let modern = b"0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1021\n9\n$DWGCODEPAGE\n3\nANSI_1251\n0\nENDSEC\n";
        assert_eq!(drawing_codepage(modern), 0);
        let big5 = b"  2 \nheader\n9\n$dwgcodepage\n3\n  big5\n";
        assert_eq!(drawing_codepage(big5), 950);
        assert_eq!(
            drawing_codepage(b"0\nSECTION\n2\nHEADER\n9\n$DWGCODEPAGE\n3\nANSI_9999\n"),
            0
        );
        assert_eq!(drawing_codepage(b"x\n2\nHEADER\n"), 0);
    }

    #[test]
    fn parses_numbers_like_the_c_library() {
        assert_eq!(whole_long(b" -42"), Some(-42));
        assert_eq!(whole_long(b"+7"), Some(7));
        assert_eq!(whole_long(b"7x"), None);
        assert_eq!(whole_long(b"-"), None);
        assert_eq!(whole_long(b"99999999999"), Some(i32::MAX));
        assert_eq!(whole_ulong(b"1252"), Some(1252));
        assert_eq!(whole_ulong(b"-1"), Some(u32::MAX));
    }

    #[test]
    fn bulge_and_arc_bounds() {
        let (c, r, start, sweep) = bulge_arc(v(0.0, 0.0), v(2.0, 0.0), 1.0).unwrap();
        assert!(dist(c, v(1.0, 0.0)) < 1e-12);
        assert!((r - 1.0).abs() < 1e-12);
        assert!((start - 3.141592653589793).abs() < 1e-12);
        assert!((sweep - 3.141592653589793).abs() < 1e-12);
        assert!(bulge_arc(v(0.0, 0.0), v(0.0, 0.0), 1.0).is_none());
        assert!(bulge_arc(v(0.0, 0.0), v(1.0, 0.0), 0.0).is_none());

        let mut b = Bounds::default();
        let item = DxfItem {
            kind: IMPORT_PATH,
            ..Default::default()
        };
        let path = [
            DxfVertex {
                pos: v(0.0, 0.0),
                z: 0.0,
                bulge: 1.0,
            },
            DxfVertex {
                pos: v(2.0, 0.0),
                z: 0.0,
                bulge: 0.0,
            },
        ];
        dxf_item_bounds(&mut b, &item, &path);
        assert!(b.valid);
        assert!((b.lo.y + 1.0).abs() < 1e-12 && b.hi.y.abs() < 1e-12);
        assert!(b.lo.x.abs() < 1e-12 && (b.hi.x - 2.0).abs() < 1e-12);
    }

    fn records(dxf: &[u8]) -> Records {
        read_records(dxf.to_vec()).expect("records")
    }

    fn groups(r: Rec) -> Vec<(i32, String)> {
        r.groups()
            .map(|(code, value)| (code, value.to_str().unwrap().to_owned()))
            .collect()
    }

    #[test]
    fn splits_records_and_groups() {
        let recs = records(
            b"999\r\nnote\r\n  0  \r\nsection\r\n2\r\n \tENTITIES \r\n0\nLINE\n8\nWalls\n1\n  keep  \n10\n1.5\n0\neof\n0\nIGNORED\n",
        );
        assert_eq!(recs.len(), 3);
        assert_eq!(size_of::<Pair>(), 8);
        let section = recs.get(0);
        assert!(entity(section, c"SECTION"));
        assert_eq!(groups(section), [(2, "ENTITIES".to_owned())]);
        let line = recs.get(1);
        assert_eq!(line.name, c"LINE");
        assert_eq!(
            groups(line),
            [
                (8, "Walls".to_owned()),
                (1, "  keep  ".to_owned()),
                (10, "1.5".to_owned()),
            ]
        );
        assert!(entity(recs.get(2), c"EOF"));
        assert_eq!(recs.get(2).len(), 0);
        // Groups before the first record belong to none, and blank code lines skip.
        let recs = records(b"5\nA1\n\n0\nPOINT\n10\n2");
        assert_eq!(recs.len(), 1);
        assert_eq!(groups(recs.get(0)), [(10, "2".to_owned())]);
    }

    #[test]
    fn rejects_malformed_records() {
        assert!(read_records(b"x\nLINE\n".to_vec()).is_none());
        assert!(read_records(b"1072\nLINE\n".to_vec()).is_none());
        assert!(read_records(b"-1\nLINE\n".to_vec()).is_none());
        assert!(read_records(b"0\n".to_vec()).is_none());
        assert!(read_records(b"8\nWalls\n".to_vec()).is_none());
        assert!(read_records(Vec::new()).is_none());
        let mut many = Vec::new();
        for _ in 0..=MAX_RECORDS {
            many.extend_from_slice(b"0\nX\n");
        }
        assert!(read_records(many).is_none());
    }

    #[test]
    fn decodes_escaped_names_in_place() {
        let recs = records(b"0\nLAYER\n2\nCaf\\U+00E9\n1\nA\\U+00E9\n");
        let r = recs.get(0);
        assert_eq!(token(r, 2).to_str().unwrap(), "Caf\u{e9}");
        assert_eq!(token(r, 1).to_str().unwrap(), "A\\U+00E9");
        let mut name = *b"\\U+0041\0tail";
        decode_name(&mut name);
        assert_eq!(text_at(&name, 0), c"A");
        let mut open = *b"\\U+0041";
        decode_name(&mut open);
        assert_eq!(&open, b"\\U+0041");
    }

    #[test]
    fn reads_the_first_matching_field_and_handles_invalid_numbers() {
        let recs =
            records(b"0\nline\n10\n 2.5\n20\n3x\n40\n1e13\n62\n99999999999\n70\n-7.9\n10\n9\n");
        let r = recs.get(0);
        assert!(entity(r, c"LINE") && !entity(r, c"LIN"));
        assert_eq!(value_at(r, 10), 2.5);
        assert_eq!(value_or(r, 20, 4.0), 4.0);
        assert_eq!(value_or(r, 40, 1.0), 1.0);
        assert_eq!(value_or(r, 41, 6.0), 6.0);
        assert_eq!(integer(r, 62, 0), 1000000000);
        assert_eq!(integer(r, 70, 0), -7);
        assert!(field_value(r, 30).is_none());
        assert_eq!(token(r, 30), c"");
        assert_eq!(position(r, 10).x, 2.5);
        assert!(!finite_coordinates(r));
        assert_eq!(real_value(Some(c""), 3.0), 3.0);
        assert_eq!(real_value(Some(c"inf"), 3.0), 3.0);
        assert_eq!(real_value(Some(c"-1e12"), 3.0), -1e12);
        assert_eq!(real_value(None, 3.0), 3.0);
        assert!(same_name(c"$InsUnits", c"$INSUNITS"));
    }

    #[test]
    fn walks_hatch_groups_in_order() {
        let recs = records(b"0\nHATCH\n2\nSOLID\n91\n5\n92\n2\n10\n1\n20\n2\n53\n30\n");
        let r = recs.get(0);
        let mut s = Cursor { rest: r };
        assert!(seek_key(&mut s, 91));
        assert_eq!(qty(&mut s, 91), 4);
        assert_eq!(consume(&mut s, 10, -1.0), -1.0);
        assert_eq!(consume(&mut s, 92, 0.0), 2.0);
        let p = pair_pos(&mut s, 10);
        assert_eq!((p.x, p.y), (1.0, 2.0));
        let lines = Rec {
            name: c"",
            ..s.rest
        };
        assert_eq!(value_at(lines, 53), 30.0);
        assert!(field_value(lines, 2).is_none());
        assert!(!seek_key(&mut s, 91));
        assert!(!next_key(&s, 53));
    }

    #[test]
    fn converts_drawings_to_utf8() {
        assert_eq!(drawing_utf8(b"\xef\xbb\xbf0\nEOF").unwrap(), b"0\nEOF\0");
        assert_eq!(
            drawing_utf8(b"0\nCaf\xc3\xa9").unwrap(),
            b"0\nCaf\xc3\xa9\0"
        );
        assert_eq!(drawing_utf8(b"0\nCaf\xe9").unwrap(), b"0\nCaf\xc3\xa9\0");
        assert!(drawing_utf8(b"AutoCAD Binary DXF\r\n").is_none());
        assert!(drawing_utf8(b"\xef\xbb\xbf").is_none());
        assert!(drawing_utf8(b"0\n\0").is_none());
        assert!(drawing_utf8(b"").is_none());
    }

    unsafe extern "C" fn by_tag(a: *mut c_void, b: *mut c_void) -> i32 {
        // SAFETY: the search below only passes pairs from its own arrays.
        unsafe { (*a.cast::<[i32; 2]>())[0] - (*b.cast::<[i32; 2]>())[0] }
    }

    #[test]
    fn searches_like_the_windows_crt() {
        for n in 0..40i32 {
            for run in 1..6 {
                // Sorted keys with repeats, and gaps between them.
                let mut items: Vec<[i32; 2]> = (0..n).map(|i| [i / run * 2, i]).collect();
                for key in -1..=2 * n {
                    let mut wanted = [key, -1];
                    let first = items.as_mut_ptr();
                    // SAFETY: the array holds `n` pairs, and `by_tag` reads pairs.
                    let hit = unsafe {
                        bsearch(
                            (&raw mut wanted).cast(),
                            first.cast(),
                            n as usize,
                            size_of::<[i32; 2]>(),
                            by_tag as *mut c_void,
                        )
                    };
                    let expected = (!hit.is_null())
                        .then(|| (hit as usize - first as usize) / size_of::<[i32; 2]>());
                    assert_eq!(crt_search(&items, |item| key.cmp(&item[0])), expected);
                }
            }
        }
    }

    #[test]
    fn orders_names_like_stricmp() {
        assert!(name_order(c"Door_1", c"DOOR_1").is_eq());
        // `_` sorts before lower case letters, which both sides fold to.
        assert!(name_order(c"A_", c"AB").is_lt());
        assert!(name_order(c"a", c"AB").is_lt());
        assert!(name_order(c"\xc3\xa9", c"z").is_gt());
        assert!(name_order(c"", c"").is_eq());
    }

    #[test]
    fn picks_dash_styles_by_name() {
        let dashed = HashSet::from([b"FENCE".to_vec()]);
        for (name, style) in [
            (c"", c""),
            (c"Continuous", c""),
            (c"ByLayer", c""),
            (c"hidden2", c"hidden"),
            (c"ACAD_DashDot", c"center"),
            (c"Centre", c"center"),
            (c"DOTX2", c"dot"),
            (c"dashed", c"dashed"),
            (c"fence", c"dashed"),
            (c"wall", c""),
        ] {
            assert_eq!(dash_style(&dashed, name), style, "{name:?}");
        }
    }

    /// Decode a drawing made of space-separated groups, one `code value` per line.
    fn decode(groups: &str) -> Option<(Vec<DxfShape>, Vec<(String, u32, &'static CStr)>, i32)> {
        let text = groups.trim().replace('|', "\n");
        let records = records(text.as_bytes());
        let mut d = Decoder::new(&records);
        d.run().then(|| {
            let layer = |l: &Layer| (l.name.to_str().unwrap().to_owned(), l.used, l.dash);
            (
                std::mem::take(&mut d.items),
                d.layers.iter().map(layer).collect(),
                d.skipped,
            )
        })
    }

    fn places(shape: &DxfShape) -> Vec<(f64, f64)> {
        shape.path.iter().map(|p| (p.pos.x, p.pos.y)).collect()
    }

    #[test]
    fn expands_blocks_with_inherited_layers() {
        let (items, layers, skipped) = decode(
            "0|SECTION|2|TABLES|0|LAYER|2|Doors|62|1|6|HIDDEN|0|ENDSEC|\
             0|SECTION|2|BLOCKS|0|BLOCK|2|Door|10|1|20|1|0|LINE|8|0|10|1|20|1|11|3|21|1|\
             0|INSERT|2|DOOR|0|ENDBLK|0|ENDSEC|\
             0|SECTION|2|ENTITIES|0|INSERT|8|Doors|2|door|10|10|20|5|41|2|0|INSERT|2|None|\
             0|ENDSEC|0|EOF",
        )
        .unwrap();
        // The unknown block and the block inside itself are both skipped.
        assert_eq!(skipped, 2);
        assert_eq!(items.len(), 1);
        assert_eq!(places(&items[0]), [(10.0, 5.0), (14.0, 5.0)]);
        assert_eq!(items[0].item.rgb, 0xff0000);
        assert_eq!(
            layers,
            [("Doors".to_owned(), 1, c"hidden"), ("0".to_owned(), 0, c"")]
        );
    }

    #[test]
    fn bridges_hatch_holes() {
        let square = |lo: f64, hi: f64| {
            format!("92|2|72|0|73|1|93|4|10|{lo}|20|{lo}|10|{hi}|20|{lo}|10|{hi}|20|{hi}|10|{lo}|20|{hi}|97|0|")
        };
        let (items, _, _) = decode(&format!(
            "0|SECTION|2|ENTITIES|0|HATCH|2|SOLID|70|1|91|2|{}{}0|ENDSEC|0|EOF",
            square(0.0, 10.0),
            square(2.0, 4.0)
        ))
        .unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].item.fill && items[0].item.closed);
        assert_eq!(
            places(&items[0]),
            [
                (0.0, 0.0),
                (2.0, 4.0),
                (4.0, 4.0),
                (4.0, 2.0),
                (2.0, 2.0),
                (2.0, 4.0),
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
            ]
        );
    }

    #[test]
    fn samples_splines_through_their_ends() {
        let (items, _, _) = decode(
            "0|SECTION|2|ENTITIES|0|SPLINE|71|2|40|0|40|0|40|0|40|1|40|1|40|1|\
             10|0|20|0|10|1|20|2|10|2|20|0|0|SPLINE|71|3|11|0|21|0|11|1|21|1|0|ENDSEC|0|EOF",
        )
        .unwrap();
        let curve = places(&items[0]);
        assert_eq!(curve.len(), 25);
        assert_eq!(
            (curve[0], curve[12], curve[24]),
            ((0.0, 0.0), (1.0, 1.0), (2.0, 0.0))
        );
        // Too few knots: the fit points are joined directly.
        assert_eq!(places(&items[1]), [(0.0, 0.0), (1.0, 1.0)]);
    }

    #[test]
    fn stops_at_the_layer_limits() {
        let long = "x".repeat(481);
        let line = "10|0|20|0|11|1|21|1|";
        let entity = |layer: &str| format!("0|LINE|8|{layer}|{line}");
        let wrap = |body: String| format!("0|SECTION|2|ENTITIES|{body}0|ENDSEC|0|EOF");
        assert!(decode(&wrap(entity(&long))).is_none());
        assert!(decode(&wrap(entity(&long[1..]))).is_some());
        // The default layer takes one of the places.
        let many = |n: i32| wrap((1..n).map(|i| entity(&format!("L{i}"))).collect());
        assert!(decode(&many(IMPORT_LAYER_LIMIT)).is_some());
        assert!(decode(&many(IMPORT_LAYER_LIMIT + 1)).is_none());
    }

    #[test]
    fn hands_over_native_drawings() {
        let text =
            b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n9\n$ACADVER\n1\nAC1015\n0\nENDSEC\n\
            0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\nNotes\n10\n1\n20\n2\n40\n3\n1\nCaf\\U+00E9 %%d\n\
            0\nLINE\n10\n0\n20\n0\n11\n4\n21\n0\n0\nENDSEC\n0\nEOF\n";
        let owned = DecodedDxf::decode(text).unwrap();
        assert_eq!(owned.shapes.len(), 2);
        assert_eq!(
            owned.shapes[0].label.as_deref(),
            Some(c"Caf\xc3\xa9 \xc2\xb0")
        );
        assert!(owned.shapes[0].item.label.is_null() && owned.shapes[1].item.v.is_null());
        assert_eq!(owned.shapes[1].path[1].pos.x, 4.);
        let file = owned.into_native();
        assert!(!file.is_null());
        // SAFETY: the drawing stays live until free_dxf, and nothing edits it.
        unsafe {
            let items = std::slice::from_raw_parts((*file).items, (*file).count as usize);
            assert_eq!(items.len(), 2);
            assert_eq!(CStr::from_ptr(items[0].label), c"Caf\xc3\xa9 \xc2\xb0");
            assert!(items[0].v.is_null() && items[1].label.is_null());
            assert_eq!((items[1].n, (*file).points), (2, 2));
            assert_eq!((*items[1].v.add(1)).pos.x, 4.0);
            assert_eq!(
                CStr::from_ptr((&raw const (*file).version).cast()),
                c"AC1015"
            );
            assert_eq!((*dxf_guess(file)).id.text(), c"mm");
            let layers = PlanRef::from_raw((*file).layers);
            assert_eq!(layers.count(), 2);
            assert_eq!(layers.at(0).text(c"name"), c"0");
            assert_eq!(layers.at(1).text(c"color"), c"#1f1f1f");
            assert_eq!(layers.at(1).num(c"count"), 1.0);
            free_dxf(file);
        }
        assert!(DecodedDxf::decode(b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n").is_none());
    }

    #[test]
    fn guesses_units_from_size() {
        let codes = [1, 2, 4, 5, 6, 10];
        let guess = |units, measurement, span| {
            let mut extent = Bounds::default();
            grow(&mut extent, v(0.0, 0.0));
            grow(&mut extent, v(span, 1.0));
            guessed_unit(codes, units, measurement, extent)
        };
        assert_eq!(guess(10, 1, 50.0), 5);
        assert_eq!(
            [50.0, 900.0, 9000.0].map(|span| guess(0, 1, span)),
            [4, 3, 2]
        );
        assert_eq!(
            [50.0, 900.0, 9000.0].map(|span| guess(0, -1, span)),
            [1, 0, 2]
        );
        assert_eq!(guessed_unit(codes, 0, 1, Bounds::default()), 2);
        assert_eq!(guessed_unit(codes, 0, 0, Bounds::default()), 0);
    }
}
