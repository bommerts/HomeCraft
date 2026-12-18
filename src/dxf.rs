use crate::*;
use core::ffi::CStr;
const MAX_PAIRS: i32 = 2000000;
const MAX_RECORDS: i32 = 500000;
const MAX_ITEMS: i32 = 400000;
const MAX_VERTICES: i32 = 1000000;
const MAX_BLOCKS: i32 = 16384;
const MAX_VISITS: i32 = 3200000;
const MAX_NESTING: i32 = 16;
const MAX_LABEL: i32 = 1048576;
const MAX_LABEL_BYTES: i32 = 8388608;
#[no_mangle]
pub static mut dxf_units: [DxfUnit; 6] = [
    DxfUnit {
        id: c"in".as_ptr().cast_mut(),
        code: 1,
        scale: 1.0f64,
    },
    DxfUnit {
        id: c"ft".as_ptr().cast_mut(),
        code: 2,
        scale: 12.0f64,
    },
    DxfUnit {
        id: c"mm".as_ptr().cast_mut(),
        code: 4,
        scale: 1.0f64 / 25.4f64,
    },
    DxfUnit {
        id: c"cm".as_ptr().cast_mut(),
        code: 5,
        scale: 1.0f64 / 2.54f64,
    },
    DxfUnit {
        id: c"m".as_ptr().cast_mut(),
        code: 6,
        scale: 1.0f64 / 0.0254f64,
    },
    DxfUnit {
        id: c"yd".as_ptr().cast_mut(),
        code: 10,
        scale: 36.0f64,
    },
];
#[no_mangle]
pub unsafe extern "C" fn dxf_unit(name: *mut i8) -> *mut DxfUnit {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[DxfUnit; 6]>() / size_of::<DxfUnit>()) as i32)) {
            if !name.is_null() && strcmp(name, dxf_units[i as usize].id) == 0 {
                return (&raw mut dxf_units as *mut DxfUnit).offset(i as isize);
            }
            i += 1;
        }
    }
    return &raw mut dxf_units as *mut DxfUnit;
}

#[no_mangle]
pub unsafe extern "C" fn dxf_guess(d: *mut DxfFile) -> *mut DxfUnit {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[DxfUnit; 6]>() / size_of::<DxfUnit>()) as i32)) {
            if (*d).units == dxf_units[i as usize].code {
                return (&raw mut dxf_units as *mut DxfUnit).offset(i as isize);
            }
            i += 1;
        }
    }
    let size: V = sub((*d).extent.hi, (*d).extent.lo);
    let span0: f64 = fmax(size.x, size.y);
    if span0 <= 0.0f64 {
        return (&raw mut dxf_units as *mut DxfUnit)
            .offset((if (*d).measurement == 1 { 2 } else { 0 }) as isize);
    }
    if (*d).measurement == 1 {
        return (&raw mut dxf_units as *mut DxfUnit).offset(
            ((if span0 < 200.0f64 {
                4
            } else {
                (if span0 < 5000.0f64 { 3 } else { 2 })
            }) as isize),
        );
    }
    return (&raw mut dxf_units as *mut DxfUnit).offset(
        ((if span0 < 200.0f64 {
            1
        } else {
            (if span0 < 5000.0f64 { 0 } else { 2 })
        }) as isize),
    );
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
    fn len(&self) -> i32 {
        self.heads.len() as i32
    }

    /// Record `i`: the groups after its code 0 group, up to the next record.
    fn get(&self, i: i32) -> Rec<'_> {
        let i = i as usize;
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
    fn len(self) -> i32 {
        self.pairs.len() as i32
    }

    fn value(self, p: Pair) -> &'a CStr {
        text_at(self.text, p.at)
    }

    /// The record's groups in file order, as (code, value).
    fn groups(self) -> impl Iterator<Item = (i32, &'a CStr)> {
        self.pairs.iter().map(move |&p| (p.code, self.value(p)))
    }
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Block {
    pub name: *mut i8,
    pub base: V,
    pub first: i32,
    pub end: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Map2 {
    pub u: V,
    pub v: V,
    pub origin: V,
}
const IDENTITY: Map2 = Map2 {
    u: V { x: 1.0, y: 0.0 },
    v: V { x: 0.0, y: 1.0 },
    origin: V { x: 0.0, y: 0.0 },
};
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Instance {
    pub map: Map2,
    pub layer: i32,
    pub weight: i32,
    pub depth: i32,
    pub color: u32,
    pub dash: *mut i8,
}
struct Decoder<'a> {
    pub file: *mut DxfFile,
    pub records: &'a Records,
    pub blocks: *mut Block,
    pub nb: i32,
    pub visits: i32,
    pub budget: i32,
    pub chain: [*mut Block; 16],
    pub linetypes: *mut Json,
    pub layer_hash: [i32; 8192],
    pub failed: bool,
}
/// Decode `\U+XXXX` escapes in a name, in place. `s` holds the name up to its
/// first NUL; names without a NUL, or longer than 64 KiB, are left alone.
fn decode_name(s: &mut [u8]) {
    let Some(len) = s.iter().position(|&b| b == 0) else {
        return;
    };
    if !s[..len].windows(3).any(|w| w == b"\\U+") {
        return;
    }
    let capacity = len + 1;
    if capacity > 65536 {
        return;
    }
    let mut w: Vec<u16> = vec![0; capacity];
    // SAFETY: `s` is NUL-terminated within its slice, so the -1 length reads at
    // most `capacity` bytes, and `w` has room for `capacity` units.
    let units = unsafe {
        MultiByteToWideChar(
            65001u32,
            8u32,
            s.as_mut_ptr().cast(),
            -1i32,
            w.as_mut_ptr(),
            capacity as i32,
        )
    };
    if units > 0 {
        decode_codes(&mut w[..units as usize], false);
        // SAFETY: decode_codes leaves `w` NUL-terminated within its slice, and the
        // output is limited to `capacity` bytes, which `s` holds.
        unsafe {
            WideCharToMultiByte(
                65001u32,
                0u32,
                w.as_mut_ptr(),
                -1i32,
                s.as_mut_ptr().cast(),
                capacity as i32,
                null_mut::<i8>(),
                null_mut::<i32>(),
            );
        }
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
                    // SAFETY: IsValidCodePage only inspects its integer argument.
                    && unsafe { IsValidCodePage(cp) } != 0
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

/// Convert a text drawing to NUL-terminated UTF-8. Bytes that are not valid
/// UTF-8 are read in the drawing's code page (or 1252). None for empty, binary,
/// oversized or NUL-containing input, or when memory runs out.
fn drawing_utf8(input: &[u8]) -> Option<Vec<u8>> {
    if input.is_empty() || input.len() > MAX_SOURCE || input.contains(&0) {
        return None;
    }
    let marked = input.starts_with(b"\xef\xbb\xbf");
    let s = if marked { &input[3..] } else { input };
    if s.is_empty() || s.starts_with(b"AutoCAD Binary DXF") {
        return None;
    }
    let size = s.len();
    let source: *mut i8 = s.as_ptr().cast_mut().cast();
    // SAFETY: reads `size` bytes of `s`; with no output buffer it only counts.
    let chars = unsafe { MultiByteToWideChar(65001u32, 8u32, source, size as i32, null_mut(), 0) };
    let codepage = if marked || chars as usize == size {
        0u32
    } else {
        drawing_codepage(s)
    };
    if codepage == 0 && chars != 0 {
        let mut copy = Vec::new();
        copy.try_reserve_exact(size + 1).ok()?;
        copy.extend_from_slice(s);
        copy.push(0);
        return Some(copy);
    }
    let mut wide: Vec<u16> = Vec::new();
    wide.try_reserve_exact(size).ok()?;
    wide.resize(size, 0);
    // SAFETY: reads `size` bytes of `s` and writes at most `size` units to `wide`.
    let n = unsafe {
        MultiByteToWideChar(
            if codepage != 0 { codepage } else { 1252u32 },
            0u32,
            source,
            size as i32,
            wide.as_mut_ptr(),
            size as i32,
        )
    };
    let length = if n > 0 {
        // SAFETY: reads the `n` units just written; with no output it only counts.
        unsafe {
            WideCharToMultiByte(
                65001u32,
                0u32,
                wide.as_mut_ptr(),
                n,
                null_mut(),
                0,
                null_mut(),
                null_mut(),
            )
        }
    } else {
        0
    };
    if length <= 0 || length as usize > MAX_SOURCE {
        return None;
    }
    let mut out: Vec<u8> = Vec::new();
    out.try_reserve_exact(length as usize + 1).ok()?;
    out.resize(length as usize + 1, 0);
    // SAFETY: reads `n` units of `wide` and writes at most `length` bytes, leaving
    // the final zero byte of `out` as the terminator.
    unsafe {
        WideCharToMultiByte(
            65001u32,
            0u32,
            wide.as_mut_ptr(),
            n,
            out.as_mut_ptr().cast(),
            length,
            null_mut(),
            null_mut(),
        );
    }
    Some(out)
}

/// Read a whole field as a number like C `strtod`. A missing field, trailing
/// text, or a value that is not finite or is beyond 1e12 gives `fallback`.
fn real_value(value: Option<&CStr>, fallback: f64) -> f64 {
    let Some(value) = value else {
        return fallback;
    };
    let start = value.as_ptr();
    let mut end: *mut i8 = null_mut();
    // SAFETY: `value` is NUL-terminated, so strtod reads only within it and sets
    // `end` to a position inside it.
    let val = unsafe { strtod(start, &mut end) };
    let used = (end as usize).wrapping_sub(start as usize);
    if used != 0 && used == value.to_bytes().len() && val.is_finite() && val.abs() <= 1e12 {
        val
    } else {
        fallback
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
        if pairs.len() >= MAX_PAIRS as usize {
            return None;
        }
        pairs.try_reserve(1).ok()?;
        pairs.push(Pair {
            code: key,
            at: at as u32,
        });
        if key == 0 {
            if heads.len() >= MAX_RECORDS as usize {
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

fn arc_bounds(out: &mut Bounds, c: V, radius: f64, mut angle: f64, mut sweep: f64) {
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
fn item_bounds(out: &mut Bounds, item: &DxfItem, vertices: &[DxfVertex]) {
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

#[no_mangle]
pub unsafe extern "C" fn dxf_bounds(out: *mut Bounds, item: *mut DxfItem) {
    // SAFETY: callers pass valid bounds and item pointers, and a path item owns
    // `n` initialized vertices at `v`.
    let item = &*item;
    let vertices: &[DxfVertex] = if item.kind == IMPORT_PATH && item.n > 0 && !item.v.is_null() {
        core::slice::from_raw_parts(item.v, item.n as usize)
    } else {
        &[]
    };
    item_bounds(&mut *out, item, vertices);
}

unsafe fn store_color(o: *mut Json, key: *mut i8, rgb: u32) {
    let mut value: [i8; 8] = [0; 8];
    snprintf(
        &raw mut value as *mut i8,
        size_of::<[i8; 8]>(),
        c"#%06x".as_ptr().cast_mut(),
        rgb & 16777215u32,
    );
    setstr(o, key, &raw mut value as *mut i8);
}

unsafe fn layer_index(d: *mut Decoder, mut name: *mut i8) -> i32 {
    let a: *mut Json = (*(*d).file).layers;
    let mut h: u32 = 0u32;
    if (*name) == 0 {
        name = c"0".as_ptr().cast_mut();
    }
    if strlen(name) > 480usize {
        (*d).failed = true;
        return 0;
    }
    {
        let mut s: *mut i8 = name;
        while (*s) != 0 {
            h = (h ^ u32::from(*s as u8)).wrapping_mul(16777619);
            s = s.add(1);
        }
    }
    h %= (((size_of::<[i32; 8192]>() / size_of::<i32>()) as i32) as u32);
    while (*d).layer_hash[h as usize] != 0 {
        let index: i32 = (*d).layer_hash[h as usize] - 1;
        if is(at(a, index), c"name".as_ptr().cast_mut(), name) {
            return index;
        }
        h = ((h + 1u32) % (((size_of::<[i32; 8192]>() / size_of::<i32>()) as i32) as u32));
    }
    if count(a) >= IMPORT_LAYER_LIMIT {
        (*d).failed = true;
        return 0;
    }
    let l: *mut Json = push(a, node(OBJECT));
    setstr(l, c"name".as_ptr().cast_mut(), name);
    setstr(
        l,
        c"color".as_ptr().cast_mut(),
        c"#1f1f1f".as_ptr().cast_mut(),
    );
    setbool(l, c"on".as_ptr().cast_mut(), true);
    (*d).layer_hash[h as usize] = count(a);
    return count(a) - 1;
}

unsafe fn dash_style(d: *mut Decoder, name: *mut i8) -> *mut i8 {
    let mut key: [i8; 256] = [0; 256];
    let mut n: i32 = 0;
    while ((*name.offset(n as isize) as i32) != 0
        && n < ((size_of::<[i8; 256]>() / size_of::<i8>()) as i32) - 1)
    {
        key[n as usize] = toupper((*name.offset(n as isize) as u8) as i32) as i8;
        n += 1;
    }
    key[n as usize] = 0 as i8;
    if n == 0
        || strcmp(&raw mut key as *mut i8, c"CONTINUOUS".as_ptr().cast_mut()) == 0
        || strcmp(&raw mut key as *mut i8, c"BYLAYER".as_ptr().cast_mut()) == 0
        || strcmp(&raw mut key as *mut i8, c"BYBLOCK".as_ptr().cast_mut()) == 0
    {
        return c"".as_ptr().cast_mut();
    }
    if !strstr(&raw mut key as *mut i8, c"HIDDEN".as_ptr().cast_mut()).is_null() {
        return c"hidden".as_ptr().cast_mut();
    }
    if !strstr(&raw mut key as *mut i8, c"CENTER".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut key as *mut i8, c"CENTRE".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut key as *mut i8, c"PHANTOM".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut key as *mut i8, c"DASHDOT".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut key as *mut i8, c"DIVIDE".as_ptr().cast_mut()).is_null()
    {
        return c"center".as_ptr().cast_mut();
    }
    if !strstr(&raw mut key as *mut i8, c"DOT".as_ptr().cast_mut()).is_null() {
        return c"dot".as_ptr().cast_mut();
    }
    if !strstr(&raw mut key as *mut i8, c"DASH".as_ptr().cast_mut()).is_null()
        || (flag((*d).linetypes, &raw mut key as *mut i8) as i32) != 0
    {
        return c"dashed".as_ptr().cast_mut();
    }
    return c"".as_ptr().cast_mut();
}

fn true_rgb(r: Rec) -> u32 {
    clamp(value_at(r, 420), 0.0f64, 16777215.0f64) as u32
}

unsafe fn table_entry(d: *mut Decoder, r: Rec) {
    let name = token(r, 2);
    if name.is_empty() {
        return;
    }
    if entity(r, c"LAYER") {
        let index: i32 = layer_index(d, name.as_ptr().cast_mut());
        if (*d).failed {
            return;
        }
        let l: *mut Json = at((*(*d).file).layers, index);
        let aci: i32 = integer(r, 62, 7);
        let lw: i32 = integer(r, 370, -3i32);
        store_color(
            l,
            c"color".as_ptr().cast_mut(),
            if field_value(r, 420).is_some() {
                true_rgb(r)
            } else {
                cad_aci(aci)
            },
        );
        setbool(l, c"on".as_ptr().cast_mut(), aci >= 0);
        setbool(
            l,
            c"frozen".as_ptr().cast_mut(),
            (integer(r, 70, 0) & 1) != 0,
        );
        setstr(
            l,
            c"ltype".as_ptr().cast_mut(),
            token(r, 6).as_ptr().cast_mut(),
        );
        if lw >= 0 {
            setnum(l, c"lw".as_ptr().cast_mut(), lw as f64);
        }
    } else if entity(r, c"LTYPE") {
        let name = name.to_bytes();
        if count((*d).linetypes) >= IMPORT_LAYER_LIMIT || name.len() > 255 {
            return;
        }
        if r.groups()
            .any(|(code, value)| code == 49 && real_value(Some(value), 0.0f64) < 0.0f64)
        {
            // Upper-cased like dash_style's key; the name fits with its NUL.
            let mut key: [i8; 256] = [0; 256];
            for (k, &b) in key.iter_mut().zip(name) {
                *k = b.to_ascii_uppercase() as i8;
            }
            setbool((*d).linetypes, key.as_mut_ptr(), true);
        }
    }
}

unsafe fn read_header(d: *mut Decoder, r: Rec) {
    let mut key: &CStr = c"";
    for (code, value) in r.groups() {
        if code == 9 {
            key = value;
        } else if code == 70 {
            let x: i32 = clamp(real_value(Some(value), 0.0f64), 0.0f64, 10000.0f64) as i32;
            if same_name(key, c"$INSUNITS") {
                (*(*d).file).units = x;
            } else if same_name(key, c"$MEASUREMENT") {
                (*(*d).file).measurement = x;
            }
        } else if code == 1 && same_name(key, c"$ACADVER") {
            snprintf(
                &raw mut (*(*d).file).version as *mut i8,
                size_of::<[i8; 48]>(),
                c"%s".as_ptr().cast_mut(),
                value.as_ptr(),
            );
        }
    }
}

unsafe extern "C" fn by_block(a: *mut c_void, b: *mut c_void) -> i32 {
    return _stricmp((*(a as *mut Block)).name, (*(b as *mut Block)).name);
}

/// False when a coordinate group (codes 10-59, 110-149, 210-239) does not hold a
/// finite number within range, which marks a corrupt drawing.
fn finite_coordinates(r: Rec) -> bool {
    r.groups().all(|(key, value)| {
        !matches!(key, 10..=59 | 110..=149 | 210..=239)
            || real_value(Some(value), f64::NAN).is_finite()
    })
}

unsafe fn scan_file(d: *mut Decoder, first: *mut i32, end: *mut i32) -> bool {
    (*first) = {
        let value = 0;
        (*end) = value;
        value
    };
    let mut section: bool = false;
    let mut cap: i32 = 0;
    let recs: &Records = (*d).records;
    {
        let mut i: i32 = 0;
        'cycle1: while i < recs.len() && !(*d).failed {
            {
                let r: Rec = recs.get(i);
                if !entity(r, c"SECTION") {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                section = true;
                let name = token(r, 2);
                let from: i32 = i + 1;
                while i + 1 < recs.len()
                    && !entity(recs.get(i + 1), c"ENDSEC")
                    && !entity(recs.get(i + 1), c"SECTION")
                    && !entity(recs.get(i + 1), c"EOF")
                {
                    i += 1;
                }
                if same_name(name, c"ENTITIES") || same_name(name, c"BLOCKS") {
                    if !(from..=i).all(|k| finite_coordinates(recs.get(k))) {
                        return false;
                    }
                }
                if same_name(name, c"HEADER") {
                    read_header(d, r);
                } else if same_name(name, c"TABLES") {
                    {
                        let mut k: i32 = from;
                        while k <= i && !(*d).failed {
                            table_entry(d, recs.get(k));
                            k += 1;
                        }
                    }
                } else if same_name(name, c"BLOCKS") {
                    {
                        let mut k: i32 = from;
                        'cycle6: while k <= i {
                            {
                                let head: Rec = recs.get(k);
                                if !entity(head, c"BLOCK") {
                                    {
                                        k += 1;
                                        continue 'cycle6;
                                    }
                                }
                                let start: i32 = k + 1;
                                while k <= i && !entity(recs.get(k), c"ENDBLK") {
                                    k += 1;
                                }
                                let mut key = token(head, 2);
                                if key.is_empty() {
                                    key = token(head, 3);
                                }
                                if key.is_empty() || (integer(head, 70, 0) & 4) != 0 {
                                    {
                                        k += 1;
                                        continue 'cycle6;
                                    }
                                }
                                if (*d).nb >= MAX_BLOCKS {
                                    return false;
                                }
                                if (*d).nb == cap {
                                    cap = if cap != 0 { (cap * 2) } else { 16 };
                                    (*d).blocks = (resize(
                                        (*d).blocks as *mut c_void,
                                        ((cap as usize) * size_of::<Block>()),
                                    )
                                        as *mut Block);
                                }
                                (*(*d).blocks.offset({
                                    let old = (*d).nb;
                                    (*d).nb += 1;
                                    old
                                } as isize)) = Block {
                                    name: key.as_ptr().cast_mut(),
                                    base: position(head, 10),
                                    first: start,
                                    end: k,
                                };
                            }
                            k += 1;
                        }
                    }
                } else if same_name(name, c"ENTITIES") {
                    (*first) = from;
                    (*end) = i + 1;
                }
            }
            i += 1;
        }
    }
    if (*d).nb > 1 {
        qsort(
            (*d).blocks as *mut c_void,
            (*d).nb as usize,
            size_of::<Block>(),
            by_block as *mut c_void,
        );
    }
    let layers: *mut Json = (*(*d).file).layers;
    {
        let mut i: i32 = 0;
        while i < count(layers) {
            {
                let l: *mut Json = at(layers, i);
                let dash: *mut i8 = dash_style(d, text(l, c"ltype".as_ptr().cast_mut()));
                if (*dash) != 0 {
                    setstr(l, c"dash".as_ptr().cast_mut(), dash);
                }
            }
            i += 1;
        }
    }
    return (section as i32) != 0 && !(*d).failed;
}

unsafe fn style_item(d: *mut Decoder, r: Rec, ctx: Instance) -> DxfItem {
    let name = token(r, 8);
    let line = token(r, 6);
    let layer: i32 = if ctx.depth != 0 && (name.is_empty() || name == c"0") {
        ctx.layer
    } else {
        layer_index(d, name.as_ptr().cast_mut())
    };
    let l: *mut Json = at((*(*d).file).layers, layer);
    let aci: i32 = integer(r, 62, 256);
    let lw: i32 = integer(r, 370, -1i32);
    let mut rgb: u32 = color(text(l, c"color".as_ptr().cast_mut()), 2039583u32);
    if field_value(r, 420).is_some() {
        rgb = true_rgb(r);
    } else if aci == 0 && ctx.depth != 0 {
        rgb = ctx.color;
    } else if aci != 0 && aci != 256 {
        rgb = cad_aci(aci);
    }
    let dash: *mut i8 = if same_name(line, c"BYBLOCK") {
        ctx.dash
    } else {
        dash_style(d, line.as_ptr().cast_mut())
    };
    return DxfItem {
        layer: layer,
        weight: if lw == (-2i32) { ctx.weight } else { lw },
        rgb: rgb,
        dash: if !dash.is_null() {
            dash
        } else {
            c"".as_ptr().cast_mut()
        },
        ..Default::default()
    };
}

unsafe fn dispose_item(e: *mut DxfItem) {
    free((*e).v as *mut c_void);
    (*e).v = null_mut::<DxfVertex>();
    free((*e).label as *mut c_void);
    (*e).label = null_mut::<i8>();
}

#[no_mangle]
pub unsafe extern "C" fn free_dxf(f: *mut DxfFile) {
    if f.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*f).count {
            dispose_item((*f).items.offset(i as isize));
            i += 1;
        }
    }
    free((*f).items as *mut c_void);
    drop((*f).layers);
    free(f as *mut c_void);
}

unsafe fn emit_item(d: *mut Decoder, mut e: DxfItem) {
    let f: *mut DxfFile = (*d).file;
    let bytes: usize = if !e.label.is_null() {
        strlen(e.label)
    } else {
        0usize
    };
    if e.kind == IMPORT_PATH && e.n < 2 {
        dispose_item(&raw mut e);
        return;
    }
    let mut box_: Bounds = Bounds::default();
    dxf_bounds(&raw mut box_, &raw mut e);
    if (((*d).failed as i32) != 0
        || !box_.valid
        || !(fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            (box_.hi.x + box_.hi.y + box_.lo.x + box_.lo.y + e.radius + e.angle + e.height) as f64,
        ) <= 0)
        || length(box_.hi) > 1000000000000.0f64
        || length(box_.lo) > 1000000000000.0f64
        || (*f).count >= MAX_ITEMS
        || (e.n as usize) > (MAX_VERTICES as usize) - (*f).points
        || bytes > (MAX_LABEL_BYTES as usize) - (*f).text_bytes)
    {
        (*d).failed = true;
        dispose_item(&raw mut e);
        return;
    }
    if (*f).count == (*f).capacity {
        (*f).capacity = if (*f).capacity != 0 {
            ((*f).capacity * 2)
        } else {
            256
        };
        if (*f).capacity > MAX_ITEMS {
            (*f).capacity = MAX_ITEMS;
        }
        (*f).items = (resize(
            (*f).items as *mut c_void,
            (((*f).capacity as usize) * size_of::<DxfItem>()),
        ) as *mut DxfItem);
    }
    (*(*f).items.offset({
        let old = (*f).count;
        (*f).count += 1;
        old
    } as isize)) = e;
    (*f).points += e.n as usize;
    (*f).text_bytes += bytes;
    include(&raw mut (*f).extent, box_.lo);
    include(&raw mut (*f).extent, box_.hi);
    let l: *mut Json = at((*f).layers, e.layer);
    let n: *mut Json = get(l, c"count".as_ptr().cast_mut());
    if n.is_null() {
        setnum(l, c"count".as_ptr().cast_mut(), 1.0f64);
    } else {
        update_number(n, (*n).number + 1.0f64);
    }
}

unsafe fn spend(d: *mut Decoder, n: i32) -> bool {
    if n > (*d).budget {
        (*d).failed = true;
    } else {
        (*d).budget -= n;
    }
    return !(*d).failed;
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

unsafe fn append_vertex(d: *mut Decoder, e: *mut DxfItem, vertex: DxfVertex, unique: bool) {
    if (*d).failed {
        return;
    }
    if (unique as i32) != 0
        && (*e).n != 0
        && (same_pos((*(*e).v.offset(((*e).n - 1) as isize)).pos, vertex.pos) as i32) != 0
    {
        (*(*e).v.offset(((*e).n - 1) as isize)).bulge = vertex.bulge;
        return;
    }
    if (*e).n >= MAX_VERTICES || !spend(d, 1) {
        (*d).failed = true;
        return;
    }
    if (*e).n == 0 || ((*e).n & ((*e).n - 1)) == 0 {
        (*e).v = (resize(
            (*e).v as *mut c_void,
            (((if (*e).n != 0 { ((*e).n * 2) } else { 1 }) as usize) * size_of::<DxfVertex>()),
        ) as *mut DxfVertex);
    }
    (*(*e).v.offset({
        let old = (*e).n;
        (*e).n += 1;
        old
    } as isize)) = vertex;
}

unsafe fn add_pos(d: *mut Decoder, e: *mut DxfItem, pos: V) {
    append_vertex(
        d,
        e,
        DxfVertex {
            pos: pos,
            ..Default::default()
        },
        true,
    );
}

unsafe fn flatten_path(d: *mut Decoder, e: *mut DxfItem) {
    let mut flat: DxfItem = DxfItem::default();
    {
        let mut i: i32 = 0;
        while i < (*e).n && !(*d).failed {
            {
                let a: DxfVertex = *(*e).v.offset(i as isize);
                let b: DxfVertex = *(*e).v.offset(((i + 1) % (*e).n) as isize);
                append_vertex(
                    d,
                    &raw mut flat,
                    DxfVertex {
                        pos: a.pos,
                        z: a.z,
                        bulge: 0.0f64,
                    },
                    false,
                );
                let mut c: V = V::default();
                let mut rad: f64 = 0.0;
                let mut start: f64 = 0.0;
                let mut sweep: f64 = 0.0;
                if ((i + 1 < (*e).n || ((*e).closed as i32) != 0)
                    && (dxf_bulge(
                        a.pos,
                        b.pos,
                        a.bulge,
                        &raw mut c,
                        &raw mut rad,
                        &raw mut start,
                        &raw mut sweep,
                    ) as i32)
                        != 0)
                {
                    let n: i32 =
                        fmax(2.0f64, ceil((fabs(sweep) * 24.0f64) / 3.141592653589793f64)) as i32;
                    {
                        let mut k: i32 = 1;
                        while k < n {
                            {
                                let pt0: V = add(
                                    c,
                                    rotate(
                                        v(rad, 0.0f64),
                                        start + (sweep * (k as f64)) / (n as f64),
                                    ),
                                );
                                append_vertex(
                                    d,
                                    &raw mut flat,
                                    DxfVertex {
                                        pos: pt0,
                                        z: a.z + ((b.z - a.z) * (k as f64)) / (n as f64),
                                        bulge: 0.0f64,
                                    },
                                    false,
                                );
                            }
                            k += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
    free((*e).v as *mut c_void);
    (*e).v = flat.v;
    (*e).n = flat.n;
}

unsafe fn transform_path(d: *mut Decoder, e: *mut DxfItem, m: Map2) {
    if similarity(m) == 0.0 {
        {
            let mut i: i32 = 0;
            'cycle1: while i < (*e).n {
                if (*(*e).v.offset(i as isize)).bulge != 0.0 {
                    flatten_path(d, e);
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    let reversed: bool = cross(m.u, m.v) < 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*e).n {
            {
                (*(*e).v.offset(i as isize)).pos = map_pos(m, (*(*e).v.offset(i as isize)).pos);
                if reversed {
                    (*(*e).v.offset(i as isize)).bulge = -(*(*e).v.offset(i as isize)).bulge;
                }
            }
            i += 1;
        }
    }
}

unsafe fn conic(d: *mut Decoder, mut e: DxfItem, r: Rec, m: Map2) {
    let ellipse: bool = entity(r, c"ELLIPSE");
    let arc: bool = entity(r, c"ARC");
    let c: V = position(r, 10);
    let major: V = if (ellipse as i32) != 0 {
        position(r, 11)
    } else {
        v(value_at(r, 40), 0.0f64)
    };
    let ratio: f64 = if (ellipse as i32) != 0 {
        value_or(r, 40, 1.0f64)
    } else {
        1.0f64
    };
    let scale: f64 = similarity(m);
    if length(major) < 1e-12f64 || ratio <= 0.0f64 || (!ellipse && major.x <= 0.0f64) {
        (*(*d).file).skipped += 1;
        return;
    }
    let minor: V = mul(
        perp(major),
        (if ((ellipse as i32) != 0 && value_or(r, 230, 1.0f64) < 0.0f64) {
            (-ratio)
        } else {
            ratio
        }),
    );
    let mut start: f64 = if (ellipse as i32) != 0 {
        value_at(r, 41)
    } else {
        (if (arc as i32) != 0 {
            ((value_at(r, 50) * 3.141592653589793f64) / 180.0f64)
        } else {
            0.0f64
        })
    };
    let end: f64 = if (ellipse as i32) != 0 {
        value_or(r, 42, 2.0f64 * 3.141592653589793f64)
    } else {
        (if (arc as i32) != 0 {
            ((value_at(r, 51) * 3.141592653589793f64) / 180.0f64)
        } else {
            (2.0f64 * 3.141592653589793f64)
        })
    };
    let mut sweep: f64 = positive_sweep(end - start);
    e.anchor = map_pos(m, c);
    e.radius = length(map_dir(m, major));
    if !ellipse && scale > 0.0f64 {
        e.kind = if (arc as i32) != 0 {
            IMPORT_ARC
        } else {
            IMPORT_CIRCLE
        };
        if arc {
            e.sweep = sweep;
            e.angle = direction_of(map_dir(
                m,
                rotate(major, if cross(m.u, m.v) < 0.0f64 { end } else { start }),
            ));
        }
    } else {
        e.closed = !arc && sweep >= 2.0f64 * 3.141592653589793f64 - 1e-06f64;
        if e.closed {
            start = 0.0f64;
            sweep = 2.0f64 * 3.141592653589793f64;
            if scale > 0.0f64 {
                e.ellipse = true;
                e.angle = direction_of(map_dir(m, major));
                e.height = length(map_dir(m, minor));
            }
        }
        let n: i32 = fmax(
            (if (ellipse as i32) != 0 { 8 } else { 4 }) as f64,
            ceil((sweep * 36.0f64) / 3.141592653589793f64 - 1e-12f64),
        ) as i32;
        e.n = n + (!e.closed as i32);
        e.v = (resize(
            null_mut::<c_void>(),
            ((e.n as usize) * size_of::<DxfVertex>()),
        ) as *mut DxfVertex);
        {
            let mut k: i32 = 0;
            while k < e.n {
                {
                    let a: f64 = start + (sweep * (k as f64)) / (n as f64);
                    let point: V = add(c, add(mul(major, cos(a)), mul(minor, sin(a))));
                    (*e.v.offset(k as isize)) = DxfVertex {
                        pos: map_pos(m, point),
                        ..Default::default()
                    };
                }
                k += 1;
            }
        }
    }
    emit_item(d, e);
}

fn upright(r: Rec) -> bool {
    value_or(r, 230, 1.0f64) > 0.0f64
        && fabs(value_at(r, 210)) < 1e-09f64
        && fabs(value_at(r, 220)) < 1e-09f64
}

unsafe fn lightweight_path(d: *mut Decoder, mut e: DxfItem, r: Rec, ctx: Instance, leader: bool) {
    e.closed = !leader && (integer(r, 70, 0) & 1) != 0;
    let mut a: DxfVertex = DxfVertex::default();
    let mut pending: bool = false;
    let z: f64 = if ctx.depth == 0 && !leader && (upright(r) as i32) != 0 {
        value_at(r, 38)
    } else {
        0.0f64
    };
    for (code, value) in r.groups() {
        if (*d).failed {
            break;
        }
        if code == 10 {
            if pending {
                append_vertex(d, &raw mut e, a, !leader);
            }
            a = DxfVertex {
                pos: v(real_value(Some(value), 0.0f64), 0.0f64),
                z: z,
                bulge: 0.0f64,
            };
            pending = true;
        } else if code == 20 {
            a.pos.y = real_value(Some(value), 0.0f64);
        } else if !leader && code == 42 {
            a.bulge = real_value(Some(value), 0.0f64);
        }
    }
    if pending {
        append_vertex(d, &raw mut e, a, !leader);
    }
    transform_path(
        d,
        &raw mut e,
        if (leader as i32) != 0 {
            ctx.map
        } else {
            composition(ctx.map, extrusion(r))
        },
    );
    emit_item(d, e);
}

fn mesh_face(r: Rec) -> bool {
    let vf: i32 = integer(r, 70, 0);
    return (vf & 128) != 0 && (vf & 64) == 0;
}

unsafe fn poly_mesh(
    d: *mut Decoder,
    mut style: DxfItem,
    r: Rec,
    ctx: Instance,
    flags: i32,
    start: i32,
    end: i32,
) {
    let mut verts: DxfItem = DxfItem::default();
    style.mesh = ctx.depth == 0;
    {
        let mut i: i32 = start;
        while i < end && !(*d).failed {
            {
                let vtx: Rec = (*d).records.get(i);
                if !((flags & 64) != 0 && (mesh_face(vtx) as i32) != 0) {
                    append_vertex(
                        d,
                        &raw mut verts,
                        DxfVertex {
                            pos: map_pos(ctx.map, position(vtx, 10)),
                            z: if ctx.depth != 0 {
                                0.0f64
                            } else {
                                value_at(vtx, 30)
                            },
                            ..Default::default()
                        },
                        false,
                    );
                }
            }
            i += 1;
        }
    }
    if (flags & 64) != 0 {
        {
            let mut i: i32 = start;
            'cycle2: while i < end && !(*d).failed {
                {
                    let face: Rec = (*d).records.get(i);
                    if !mesh_face(face) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let mut e: DxfItem = style;
                    e.closed = true;
                    {
                        let mut j: i32 = 71;
                        while j <= 74 {
                            {
                                let index: i32 = abs(integer(face, j, 0)) - 1;
                                if index >= 0 && index < verts.n {
                                    append_vertex(
                                        d,
                                        &raw mut e,
                                        *verts.v.offset(index as isize),
                                        false,
                                    );
                                }
                            }
                            j += 1;
                        }
                    }
                    emit_item(d, e);
                }
                i += 1;
            }
        }
    } else if verts.n != 0 {
        let cols: i32 = clamp(integer(r, 72, 1) as f64, 1.0f64, verts.n as f64) as i32;
        let rows: i32 = clamp(
            integer(r, 71, 1) as f64,
            1.0f64,
            (((verts.n + cols) - 1) / cols) as f64,
        ) as i32;
        {
            let mut k: i32 = 0;
            while k < rows + cols && !(*d).failed {
                {
                    let row: bool = k < rows;
                    let mut e: DxfItem = style;
                    e.closed = (flags & (if (row as i32) != 0 { 32 } else { 1 })) != 0;
                    {
                        let mut i: i32 = 0;
                        'cycle5: while (i < (if (row as i32) != 0 { cols } else { rows })) {
                            {
                                let j: i32 = if (row as i32) != 0 {
                                    (k * cols + i)
                                } else {
                                    (i * cols + (k - rows))
                                };
                                if j >= verts.n {
                                    break 'cycle5;
                                }
                                append_vertex(d, &raw mut e, *verts.v.offset(j as isize), false);
                            }
                            i += 1;
                        }
                    }
                    emit_item(d, e);
                }
                k += 1;
            }
        }
    }
    dispose_item(&raw mut verts);
}

unsafe fn polyline(d: *mut Decoder, mut e: DxfItem, r: Rec, ctx: Instance, start: i32, end: i32) {
    let flags: i32 = integer(r, 70, 0);
    if (flags & (16 | 64)) != 0 {
        poly_mesh(d, e, r, ctx, flags, start, end);
        return;
    }
    let poly3d: bool = (flags & 8) != 0;
    let elev: f64 = if ctx.depth == 0 && (upright(r) as i32) != 0 {
        value_at(r, 30)
    } else {
        0.0f64
    };
    e.closed = (flags & 1) != 0;
    {
        let mut i: i32 = start;
        'cycle1: while i < end && !(*d).failed {
            {
                let vr: Rec = (*d).records.get(i);
                if (integer(vr, 70, 0) & 16) != 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let z: f64 = if ctx.depth == 0 && (poly3d as i32) != 0 {
                    value_at(vr, 30)
                } else {
                    elev
                };
                append_vertex(
                    d,
                    &raw mut e,
                    DxfVertex {
                        pos: position(vr, 10),
                        z: z,
                        bulge: if (poly3d as i32) != 0 {
                            0.0f64
                        } else {
                            value_at(vr, 42)
                        },
                    },
                    true,
                );
            }
            i += 1;
        }
    }
    transform_path(
        d,
        &raw mut e,
        if (poly3d as i32) != 0 {
            ctx.map
        } else {
            composition(ctx.map, extrusion(r))
        },
    );
    emit_item(d, e);
}

unsafe fn solid_face(d: *mut Decoder, mut e: DxfItem, r: Rec, ctx: Instance) {
    let m: Map2 = ctx.map;
    e.fill = !entity(r, c"3DFACE");
    e.mesh = ctx.depth == 0 && !e.fill;
    e.closed = true;
    let fourth: bool = field_value(r, 13).is_some()
        && (!same_pos(position(r, 12), position(r, 13))
            || ((e.mesh as i32) != 0
                && field_value(r, 33).is_some()
                && value_at(r, 32) != value_at(r, 33)));
    let mut keys: [i32; 4] = [
        10,
        11,
        if (e.fill as i32) != 0 && (fourth as i32) != 0 {
            13
        } else {
            12
        },
        if (e.fill as i32) != 0 { 12 } else { 13 },
    ];
    {
        let mut i: i32 = 0;
        while (i < 3 + (fourth as i32)) {
            append_vertex(
                d,
                &raw mut e,
                DxfVertex {
                    pos: position(r, keys[i as usize]),
                    z: if (e.mesh as i32) != 0 {
                        value_at(r, keys[i as usize] + 20)
                    } else {
                        0.0f64
                    },
                    ..Default::default()
                },
                false,
            );
            i += 1;
        }
    }
    transform_path(
        d,
        &raw mut e,
        if (e.fill as i32) != 0 {
            composition(m, extrusion(r))
        } else {
            m
        },
    );
    emit_item(d, e);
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

/// Borrow a writable NUL-terminated UTF-16 string as a slice that includes the terminator.
///
/// # Safety
/// `s` must be non-null, point to a writable NUL-terminated UTF-16 string, and not be
/// accessed through any other path while the returned slice is in use.
unsafe fn wide_text<'a>(s: *mut u16) -> &'a mut [u16] {
    // SAFETY: the caller guarantees a terminated buffer, so wcslen(s) + 1 units are valid.
    core::slice::from_raw_parts_mut(s, wcslen(s) + 1)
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

unsafe fn label_value(d: *mut Decoder, r: Rec, multi: bool, height: f64) -> *mut i8 {
    let last = token(r, 1).to_bytes();
    let parts = || {
        r.groups()
            .filter(|&(code, _)| multi && code == 3)
            .map(|(_, value)| value.to_bytes())
    };
    let bytes: usize = last.len() + parts().map(<[u8]>::len).sum::<usize>();
    if bytes == 0 {
        return null_mut::<i8>();
    }
    if bytes > (MAX_LABEL as usize) || !spend(d, bytes as i32) {
        (*d).failed = true;
        return null_mut::<i8>();
    }
    let mut raw: Vec<u8> = Vec::with_capacity(bytes + 1);
    parts().for_each(|part| raw.extend_from_slice(part));
    raw.extend_from_slice(last);
    raw.push(0);
    let w: *mut u16 =
        (resize(null_mut::<c_void>(), (bytes + 1usize) * size_of::<u16>()) as *mut u16);
    wide(w, (bytes as i32) + 1, raw.as_mut_ptr().cast());
    core::mem::drop(raw);
    // SAFETY: `wide` wrote a terminated string into `w`, and only `text` touches it
    // until the conversion below.
    let text = wide_text(w);
    decode_codes(text, true);
    if multi {
        strip_mtext(text);
        if height > 0.0f64 {
            wrap_label(
                text,
                clamp(
                    value_at(r, 41) / (height * 0.62f64),
                    0.0f64,
                    MAX_LABEL as f64,
                ) as i32,
            );
        }
    }
    let size: i32 = WideCharToMultiByte(
        65001u32,
        0u32,
        w,
        -1i32,
        null_mut::<i8>(),
        0,
        null_mut::<i8>(),
        null_mut::<i32>(),
    );
    let mut value: *mut i8 = null_mut::<i8>();
    if size > 1 && (*w.offset(wcsspn(w, wide_ptr!(" \r\n\t")) as isize) as i32) != 0 {
        value = (resize(null_mut::<c_void>(), size as usize) as *mut i8);
        WideCharToMultiByte(
            65001u32,
            0u32,
            w,
            -1i32,
            value,
            size,
            null_mut::<i8>(),
            null_mut::<i32>(),
        );
    }
    free(w as *mut c_void);
    return value;
}

unsafe fn text_entity(d: *mut Decoder, mut e: DxfItem, r: Rec, mut m: Map2) {
    let multi: bool = entity(r, c"MTEXT");
    if (entity(r, c"ATTRIB") as i32) != 0 && (integer(r, 70, 0) & 1) != 0 {
        return;
    }
    let h: f64 = value_or(r, 40, 1.0f64);
    let mut a: f64 = (value_at(r, 50) * 3.141592653589793f64) / 180.0f64;
    e.label = label_value(d, r, multi, h);
    if e.label.is_null() {
        return;
    }
    e.kind = IMPORT_LABEL;
    let mut pivot: V = position(r, 10);
    if multi {
        let attachment: i32 = (clamp(integer(r, 71, 1) as f64, 1.0f64, 9.0f64) as i32) - 1;
        e.align = attachment % 3;
        e.baseline = 2 - attachment / 3;
        if field_value(r, 11).is_some() {
            a = atan2(value_at(r, 21), value_at(r, 11));
        }
    } else {
        let horizontal: i32 = integer(r, 72, 0);
        let vertical: i32 = integer(r, 73, 0);
        if (horizontal != 0 || vertical != 0)
            && horizontal != 3
            && horizontal != 5
            && field_value(r, 11).is_some()
        {
            pivot = position(r, 11);
        }
        e.align = if horizontal == 1 || horizontal == 4 {
            1
        } else {
            (if horizontal == 2 { 2 } else { 0 })
        };
        e.baseline = if horizontal == 4 || vertical == 2 {
            1
        } else {
            (if vertical == 3 { 2 } else { 0 })
        };
        m = composition(m, extrusion(r));
    }
    let dir: V = v(cos(a), sin(a));
    e.anchor = map_pos(m, pivot);
    e.angle = direction_of(map_dir(m, dir));
    let scale: f64 = length(map_dir(m, perp(dir)));
    e.height = if h > 0.0f64 {
        (h * (if scale > 0.0f64 { scale } else { 1.0f64 }))
    } else {
        1.0f64
    };
    emit_item(d, e);
}

/* Evaluate rational splines in homogeneous coordinates with de Boor's algorithm.
Control vertices here use z as the weight, not a survey elevation. */

unsafe fn sample_spline(
    d: *mut Decoder,
    out: *mut DxfItem,
    ctrl: DxfItem,
    degree: i32,
    knots: *mut f64,
    nk: i32,
    limit: i32,
    unique: bool,
) {
    if (degree < 1
        || degree > 32
        || ctrl.n <= degree
        || nk != ctrl.n + degree + 1
        || (*knots.offset(ctrl.n as isize)) <= (*knots.offset(degree as isize)))
    {
        {
            let mut i: i32 = 0;
            while i < ctrl.n {
                append_vertex(
                    d,
                    out,
                    DxfVertex {
                        pos: (*ctrl.v.offset(i as isize)).pos,
                        ..Default::default()
                    },
                    unique,
                );
                i += 1;
            }
        }
        return;
    }
    let n: i32 = clamp((ctrl.n * 8) as f64, 16.0f64, limit as f64) as i32;
    if !spend(d, ((n + 1) * degree * (degree + 1)) / 2) {
        return;
    }
    let start: f64 = *knots.offset(degree as isize);
    let dt: f64 = (*knots.offset(ctrl.n as isize)) - start;
    let mut k: i32 = degree;
    {
        let mut s: i32 = 0;
        while s <= n && !(*d).failed {
            {
                let t: f64 = if s == n {
                    (*knots.offset(ctrl.n as isize))
                } else {
                    (start + (dt * (s as f64)) / (n as f64))
                };
                while (k < ctrl.n - 1
                    && (*knots.offset((k + 1) as isize)) <= t
                    && (*knots.offset((k + 1) as isize)) < (*knots.offset(ctrl.n as isize)))
                {
                    k += 1;
                }
                let mut coords: [V; 33] = [V::default(); 33];
                let mut w: [f64; 33] = [0.0; 33];
                {
                    let mut j: i32 = 0;
                    while j <= degree {
                        {
                            let vertex: DxfVertex = *ctrl.v.offset(((k - degree) + j) as isize);
                            w[j as usize] = vertex.z;
                            coords[j as usize] = mul(vertex.pos, w[j as usize]);
                        }
                        j += 1;
                    }
                }
                {
                    let mut step: i32 = 1;
                    while step <= degree {
                        {
                            {
                                let mut j: i32 = degree;
                                while j >= step {
                                    {
                                        let i: i32 = (k - degree) + j;
                                        let delta: f64 = (*knots
                                            .offset((((i + degree) - step) + 1) as isize))
                                            - (*knots.offset(i as isize));
                                        let u: f64 = if delta != 0.0 {
                                            ((t - (*knots.offset(i as isize))) / delta)
                                        } else {
                                            0.0f64
                                        };
                                        coords[j as usize] = add(
                                            mul(coords[(j - 1) as usize], 1.0f64 - u),
                                            mul(coords[j as usize], u),
                                        );
                                        w[j as usize] =
                                            (1.0f64 - u) * w[(j - 1) as usize] + u * w[j as usize];
                                    }
                                    j -= 1;
                                }
                            }
                        }
                        step += 1;
                    }
                }
                let point: V = mul(
                    coords[degree as usize],
                    if w[degree as usize] != 0.0 {
                        (1.0f64 / w[degree as usize])
                    } else {
                        1.0f64
                    },
                );
                append_vertex(
                    d,
                    out,
                    DxfVertex {
                        pos: point,
                        ..Default::default()
                    },
                    unique,
                );
            }
            s += 1;
        }
    }
}

unsafe fn sample_fit_points(d: *mut Decoder, out: *mut DxfItem, fit: DxfItem) {
    if fit.n < 3 {
        {
            let mut i: i32 = 0;
            while i < fit.n {
                add_pos(d, out, (*fit.v.offset(i as isize)).pos);
                i += 1;
            }
        }
        return;
    }
    add_pos(d, out, (*fit.v.offset(0isize)).pos);
    {
        let mut i: i32 = 0;
        while i + 1 < fit.n && !(*d).failed {
            {
                let a: V = (*fit.v.offset((if i != 0 { (i - 1) } else { 0 }) as isize)).pos;
                let b: V = (*fit.v.offset(i as isize)).pos;
                let c: V = (*fit.v.offset((i + 1) as isize)).pos;
                let end: V = (*fit
                    .v
                    .offset((if i + 2 < fit.n { (i + 2) } else { (i + 1) }) as isize))
                .pos;
                {
                    let mut s: i32 = 1;
                    while s <= 8 {
                        {
                            let t: f64 = (s as f64) / 8.0f64;
                            let t2: f64 = t * t;
                            let t3: f64 = t2 * t;
                            let pos: V = add(
                                add(
                                    mul(a, ((-t) + 2.0f64 * t2) - t3),
                                    mul(b, (2.0f64 - 5.0f64 * t2) + 3.0f64 * t3),
                                ),
                                add(
                                    mul(c, (t + 4.0f64 * t2) - 3.0f64 * t3),
                                    mul(end, (-t2) + t3),
                                ),
                            );
                            append_vertex(
                                d,
                                out,
                                DxfVertex {
                                    pos: mul(pos, 0.5f64),
                                    ..Default::default()
                                },
                                false,
                            );
                        }
                        s += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn spline_entity(d: *mut Decoder, mut e: DxfItem, r: Rec, m: Map2) {
    let mut ctrl: DxfItem = DxfItem::default();
    let mut fit: DxfItem = DxfItem::default();
    let degree: i32 = integer(r, 71, 3);
    let mut nk: i32 = 0;
    let mut nw: i32 = 0;
    // Knots fill from the front and weights from the back; a record has at most
    // r.len() of them combined, so the two never meet.
    let mut values: Vec<f64> = vec![0.0f64; r.pairs.len() + 1];
    let last = r.pairs.len().saturating_sub(1);
    for (code, value) in r.groups() {
        if (*d).failed {
            break;
        }
        if code == 10 || code == 11 {
            append_vertex(
                d,
                if code == 10 {
                    (&raw mut ctrl)
                } else {
                    (&raw mut fit)
                },
                DxfVertex {
                    pos: v(real_value(Some(value), 0.0f64), 0.0f64),
                    z: 1.0f64,
                    bulge: 0.0f64,
                },
                false,
            );
        } else if code == 20 && ctrl.n != 0 {
            (*ctrl.v.offset((ctrl.n - 1) as isize)).pos.y = real_value(Some(value), 0.0f64);
        } else if code == 21 && fit.n != 0 {
            (*fit.v.offset((fit.n - 1) as isize)).pos.y = real_value(Some(value), 0.0f64);
        } else if code == 40 {
            values[nk as usize] = real_value(Some(value), 0.0f64);
            nk += 1;
        } else if code == 41 {
            values[last - nw as usize] = real_value(Some(value), 1.0f64);
            nw += 1;
        }
    }
    if nw == ctrl.n {
        {
            let mut i: i32 = 0;
            while i < ctrl.n {
                (*ctrl.v.offset(i as isize)).z = values[last - i as usize];
                i += 1;
            }
        }
    }
    e.closed = (integer(r, 70, 0) & 1) != 0;
    if fit.n >= 2 && (degree < 1 || degree > 32 || ctrl.n <= degree || nk != ctrl.n + degree + 1) {
        sample_fit_points(d, &raw mut e, fit);
    } else {
        sample_spline(
            d,
            &raw mut e,
            ctrl,
            degree,
            values.as_mut_ptr(),
            nk,
            512,
            false,
        );
    }
    dispose_item(&raw mut fit);
    dispose_item(&raw mut ctrl);
    transform_path(d, &raw mut e, m);
    emit_item(d, e);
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

unsafe fn boundary_spline(d: *mut Decoder, s: &mut Cursor, e: *mut DxfItem) {
    let degree: i32 = clamp(consume(s, 94, 3.0f64), 1.0f64, 33.0f64) as i32;
    let rational: bool = consume(s, 73, 0.0f64) != 0.0f64;
    consume(s, 74, 0.0f64);
    let nk: i32 = qty(s, 95);
    let nc: i32 = qty(s, 96);
    let mut used: i32 = 0;
    let mut knots: *mut f64 = null_mut::<f64>();
    let mut ctrl: DxfItem = DxfItem::default();
    while (used < nk && (next_key(s, 40) as i32) != 0) {
        if used == 0 || (used & (used - 1)) == 0 {
            knots = (resize(
                knots as *mut c_void,
                (((if used != 0 { (2 * used) } else { 1 }) as usize) * size_of::<f64>()),
            ) as *mut f64);
        }
        (*knots.offset({
            let old = used;
            used += 1;
            old
        } as isize)) = consume(s, 40, 0.0f64);
    }
    {
        let mut i: i32 = 0;
        while (i < nc && (next_key(s, 10) as i32) != 0 && !(*d).failed) {
            {
                let c: V = pair_pos(s, 10);
                append_vertex(
                    d,
                    &raw mut ctrl,
                    DxfVertex {
                        pos: c,
                        z: if (rational as i32) != 0 {
                            consume(s, 42, 1.0f64)
                        } else {
                            1.0f64
                        },
                        bulge: 0.0f64,
                    },
                    false,
                );
            }
            i += 1;
        }
    }
    let mut fit: DxfItem = DxfItem::default();
    if next_key(s, 97)
        && (real_value(s.rest.groups().next().map(|(_, value)| value), -1.0f64) == 0.0f64
            || s.rest.pairs.get(1).is_some_and(|p| p.code == 11))
    {
        let nf: i32 = qty(s, 97);
        {
            let mut i: i32 = 0;
            while (i < nf && (next_key(s, 11) as i32) != 0 && !(*d).failed) {
                append_vertex(
                    d,
                    &raw mut fit,
                    DxfVertex {
                        pos: pair_pos(s, 11),
                        ..Default::default()
                    },
                    false,
                );
                i += 1;
            }
        }
    }
    if next_key(s, 12) {
        pair_pos(s, 12);
    }
    if next_key(s, 13) {
        pair_pos(s, 13);
    }
    if fit.n >= 2 && (degree > 32 || ctrl.n <= degree || used != ctrl.n + degree + 1) {
        sample_fit_points(d, e, fit);
    } else {
        sample_spline(d, e, ctrl, degree, knots, used, 256, true);
    }
    dispose_item(&raw mut fit);
    free(knots as *mut c_void);
    dispose_item(&raw mut ctrl);
}

unsafe fn boundary_arc(d: *mut Decoder, s: &mut Cursor, e: *mut DxfItem, ellipse: bool) {
    let c: V = pair_pos(s, 10);
    let major: V = if (ellipse as i32) != 0 {
        pair_pos(s, 11)
    } else {
        v(consume(s, 40, 0.0f64), 0.0f64)
    };
    let ratio: f64 = if (ellipse as i32) != 0 {
        consume(s, 40, 1.0f64)
    } else {
        1.0f64
    };
    let minor: V = mul(perp(major), ratio);
    let mut a: f64 = (consume(s, 50, 0.0f64) * 3.141592653589793f64) / 180.0f64;
    let mut end: f64 = (consume(s, 51, 0.0f64) * 3.141592653589793f64) / 180.0f64;
    if (ellipse as i32) != 0 && ratio > 0.0f64 {
        a = atan2(sin(a), ratio * cos(a));
        end = atan2(sin(end), ratio * cos(end));
    }
    let dir: f64 = (if consume(s, 73, 1.0f64) != 0.0 {
        1
    } else {
        (-1i32)
    }) as f64;
    let sweep: f64 = positive_sweep(end - a);
    let count0: i32 = fmax(
        (if (ellipse as i32) != 0 { 6 } else { 4 }) as f64,
        ceil((sweep * 30.0f64) / 3.141592653589793f64 - 1e-12f64),
    ) as i32;
    {
        let mut i: i32 = 0;
        while i <= count0 {
            {
                let t: f64 = dir * (a + (sweep * (i as f64)) / (count0 as f64));
                add_pos(d, e, add(c, add(mul(major, cos(t)), mul(minor, sin(t)))));
            }
            i += 1;
        }
    }
}

unsafe fn boundary(d: *mut Decoder, s: &mut Cursor, e: *mut DxfItem) {
    let flags: i32 = clamp(consume(s, 92, 0.0f64), 0.0f64, 65535.0f64) as i32;
    (*e).closed = true;
    if (flags & 2) != 0 {
        let bulges: bool = consume(s, 72, 0.0f64) != 0.0f64;
        consume(s, 73, 0.0f64);
        let n: i32 = qty(s, 93);
        {
            let mut i: i32 = 0;
            while (i < n && (next_key(s, 10) as i32) != 0 && !(*d).failed) {
                {
                    let pos: V = pair_pos(s, 10);
                    let b: f64 = if (bulges as i32) != 0 {
                        consume(s, 42, 0.0f64)
                    } else {
                        0.0f64
                    };
                    append_vertex(
                        d,
                        e,
                        DxfVertex {
                            pos: pos,
                            z: 0.0f64,
                            bulge: b,
                        },
                        false,
                    );
                }
                i += 1;
            }
        }
        if bulges {
            flatten_path(d, e);
        }
    } else {
        let n: i32 = qty(s, 93);
        {
            let mut i: i32 = 0;
            'cycle2: while (i < n && (next_key(s, 72) as i32) != 0 && !(*d).failed) {
                {
                    let type_: f64 = consume(s, 72, 0.0f64);
                    if type_ == 1.0f64 {
                        add_pos(d, e, pair_pos(s, 10));
                        add_pos(d, e, pair_pos(s, 11));
                    } else if type_ == 2.0f64 || type_ == 3.0f64 {
                        boundary_arc(d, s, e, type_ == 3.0f64);
                    } else if type_ == 4.0f64 {
                        boundary_spline(d, s, e);
                    } else {
                        break 'cycle2;
                    }
                }
                i += 1;
            }
        }
    }
    if (*e).n > 1
        && (same_pos(
            (*(*e).v.offset(0isize)).pos,
            (*(*e).v.offset(((*e).n - 1) as isize)).pos,
        ) as i32)
            != 0
    {
        (*e).n -= 1;
    }
    if next_key(s, 97) {
        let n: i32 = qty(s, 97);
        {
            let mut i: i32 = 0;
            while (i < n && (next_key(s, 330) as i32) != 0) {
                consume(s, 330, 0.0f64);
                i += 1;
            }
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct DxfLoop {
    pub path: DxfItem,
    pub box_: Bounds,
    pub area: f64,
    pub parent: i32,
    pub depth: i32,
}
unsafe fn in_loop(p: V, loop_: *mut DxfLoop) -> bool {
    let e: *mut DxfItem = &raw mut (*loop_).path;
    let mut inside: bool = false;
    {
        let mut i: i32 = 0;
        let mut j: i32 = (*e).n - 1;
        while i < (*e).n {
            {
                let a: V = (*(*e).v.offset(i as isize)).pos;
                let b: V = (*(*e).v.offset(j as isize)).pos;
                if (((a.y > p.y) as i32) != ((b.y > p.y) as i32)
                    && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x)
                {
                    inside = !inside;
                }
            }
            j = {
                let old = i;
                i += 1;
                old
            };
        }
    }
    return inside;
}

unsafe fn reverse_path(e: *mut DxfItem) {
    {
        let mut i: i32 = 0;
        let mut j: i32 = (*e).n - 1;
        while i < j {
            {
                let temp: DxfVertex = *(*e).v.offset(i as isize);
                (*(*e).v.offset(i as isize)) = *(*e).v.offset(j as isize);
                (*(*e).v.offset(j as isize)) = temp;
            }
            {
                i += 1;
                j -= 1
            };
        }
    }
}

/* Join holes to the nearest outer vertex with a doubled, zero-area edge.
The resulting contour retains islands under even-odd and winding fills. */

unsafe fn bridge_hole(d: *mut Decoder, outer: *mut DxfItem, hole: *mut DxfItem) {
    let n: i32 = (*outer).n + (*hole).n + 2;
    if n > MAX_VERTICES || !spend(d, n) {
        (*d).failed = true;
        return;
    }
    let mut best: i32 = 0;
    let mut bestD: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        while i < (*outer).n {
            {
                let distance: f64 = dist(
                    (*(*outer).v.offset(i as isize)).pos,
                    (*(*hole).v.offset(0isize)).pos,
                );
                if distance < bestD {
                    bestD = distance;
                    best = i;
                }
            }
            i += 1;
        }
    }
    let vtx: *mut DxfVertex = (resize(
        (*outer).v as *mut c_void,
        ((n as usize) * size_of::<DxfVertex>()),
    ) as *mut DxfVertex);
    memmove(
        vtx.offset(best as isize)
            .offset((*hole).n as isize)
            .offset(2isize) as *mut c_void,
        vtx.offset(best as isize) as *mut c_void,
        ((((*outer).n - best) as usize) * size_of::<DxfVertex>()),
    );
    memcpy(
        vtx.offset(best as isize).offset(1isize) as *mut c_void,
        (*hole).v as *mut c_void,
        (((*hole).n as usize) * size_of::<DxfVertex>()),
    );
    (*vtx.offset((best + (*hole).n + 1) as isize)) = *(*hole).v.offset(0isize);
    (*outer).v = vtx;
    (*outer).n = n;
}

unsafe fn emit_hatches(d: *mut Decoder, loops: *mut DxfLoop, n: i32) {
    if n > 8192 || !spend(d, n * n) {
        (*d).failed = true;
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: *mut DxfLoop = loops.offset(i as isize);
                let probe: V = (*(*a).path.v.offset(0isize)).pos;
                (*a).parent = -1i32;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < n {
                        {
                            let b: *mut DxfLoop = loops.offset(j as isize);
                            if fabs((*b).area) <= fabs((*a).area)
                                || probe.x < (*b).box_.lo.x
                                || probe.x > (*b).box_.hi.x
                                || probe.y < (*b).box_.lo.y
                                || probe.y > (*b).box_.hi.y
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !spend(d, (*b).path.n) {
                                return;
                            }
                            if !in_loop(probe, b) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*a).depth += 1;
                            if ((*a).parent < 0
                                || fabs((*b).area)
                                    < fabs((*loops.offset((*a).parent as isize)).area))
                            {
                                (*a).parent = j;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < n && !(*d).failed {
            {
                if ((*loops.offset(i as isize)).depth % 2) != 0 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let outer: *mut DxfItem = &raw mut (*loops.offset(i as isize)).path;
                let mut has_holes: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < n && !(*d).failed {
                        {
                            if (*loops.offset(j as isize)).parent != i
                                || ((*loops.offset(j as isize)).depth % 2) == 0
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            if (!has_holes && (*loops.offset(i as isize)).area < 0.0f64) {
                                reverse_path(outer);
                            }
                            has_holes = true;
                            if (*loops.offset(j as isize)).area >= 0.0f64 {
                                reverse_path(&raw mut (*loops.offset(j as isize)).path);
                            }
                            bridge_hole(d, outer, &raw mut (*loops.offset(j as isize)).path);
                        }
                        j += 1;
                    }
                }
                emit_item(d, *outer);
                (*outer).v = null_mut::<DxfVertex>();
            }
            i += 1;
        }
    }
}

unsafe fn hatch_entity(d: *mut Decoder, style: DxfItem, r: Rec, m: Map2) {
    let mut s: Cursor = Cursor { rest: r };
    if !seek_key(&mut s, 91) {
        return;
    }
    let paths: i32 = qty(&mut s, 91);
    let mut n: i32 = 0;
    let mut loops: *mut DxfLoop = null_mut::<DxfLoop>();
    let mut total: usize = 0usize;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < paths && !(*d).failed && seek_key(&mut s, 92)) {
            {
                let mut path: DxfItem = style;
                boundary(d, &mut s, &raw mut path);
                if (path.n < 3 || ((*d).failed as i32) != 0) {
                    dispose_item(&raw mut path);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                total += path.n as usize;
                if total > (MAX_VERTICES as usize) || n >= 8192 {
                    dispose_item(&raw mut path);
                    (*d).failed = true;
                    break 'cycle1;
                }
                transform_path(d, &raw mut path, m);
                if n == 0 || (n & (n - 1)) == 0 {
                    loops = (resize(
                        loops as *mut c_void,
                        (((if n != 0 { (2 * n) } else { 1 }) as usize) * size_of::<DxfLoop>()),
                    ) as *mut DxfLoop);
                }
                let loop_: *mut DxfLoop = loops.offset({
                    let old = n;
                    n += 1;
                    old
                } as isize);
                (*loop_) = DxfLoop {
                    path: path,
                    ..Default::default()
                };
                {
                    let mut j: i32 = 0;
                    while j < path.n {
                        {
                            include(&raw mut (*loop_).box_, (*path.v.offset(j as isize)).pos);
                            (*loop_).area += cross(
                                (*path.v.offset(j as isize)).pos,
                                (*path.v.offset(((j + 1) % path.n) as isize)).pos,
                            );
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let lines: Rec = Rec {
        name: c"",
        ..s.rest
    };
    let solid: bool =
        integer(r, 70, 0) == 1 || same_name(token(r, 2), c"SOLID") || integer(lines, 450, 0) == 1;
    let angle: f64 =
        (value_or(lines, 53, value_or(lines, 52, 45.0f64)) * 3.141592653589793f64) / 180.0f64;
    let dir: V = v(cos(angle), sin(angle));
    let mut spacing: f64 = fabs(cross(dir, v(value_at(lines, 45), value_at(lines, 46))));
    if !(spacing > 0.0f64) {
        spacing = fmax(value_or(lines, 41, 1.0f64), 1e-06f64);
    }
    let scale: f64 = sqrt(fabs(cross(m.u, m.v)));
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let e: *mut DxfItem = &raw mut (*loops.offset(i as isize)).path;
                (*e).fill = solid;
                if !solid {
                    (*e).hatch = true;
                    (*e).angle = direction_of(map_dir(m, dir));
                    (*e).spacing = spacing * (if scale != 0.0 { scale } else { 1.0f64 });
                }
            }
            i += 1;
        }
    }
    if !(*d).failed {
        emit_hatches(d, loops, n);
    }
    {
        let mut i: i32 = 0;
        while i < n {
            dispose_item(&raw mut (*loops.offset(i as isize)).path);
            i += 1;
        }
    }
    free(loops as *mut c_void);
}

unsafe fn insert_block(d: *mut Decoder, e: DxfItem, r: Rec, ctx: Instance) {
    let mut key: Block = Block {
        name: token(r, 2).as_ptr().cast_mut(),
        ..Default::default()
    };
    let block: *mut Block = ((if (*d).nb != 0 {
        bsearch(
            &raw mut key as *mut c_void,
            (*d).blocks as *mut c_void,
            (*d).nb as usize,
            size_of::<Block>(),
            by_block as *mut c_void,
        )
    } else {
        null_mut::<c_void>()
    }) as *mut Block);
    if block.is_null() || ctx.depth >= MAX_NESTING {
        (*(*d).file).skipped += 1;
        return;
    }
    {
        let mut i: i32 = 0;
        while i < ctx.depth {
            if (*d).chain[i as usize] == block {
                (*(*d).file).skipped += 1;
                return;
            }
            i += 1;
        }
    }
    (*d).chain[ctx.depth as usize] = block;
    let mut child: Instance = Instance {
        map: ctx.map,
        layer: e.layer,
        weight: e.weight,
        depth: ctx.depth + 1,
        color: e.rgb,
        dash: e.dash,
    };
    if entity(r, c"DIMENSION") {
        expand(d, (*block).first, (*block).end, child);
        return;
    }
    let angle: f64 = (value_at(r, 50) * 3.141592653589793f64) / 180.0f64;
    let mut sx: f64 = value_or(r, 41, 1.0f64);
    let mut sy: f64 = value_or(r, 42, 1.0f64);
    if sx == 0.0 {
        sx = 1.0f64;
    }
    if sy == 0.0 {
        sy = 1.0f64;
    }
    let dir: V = v(cos(angle), sin(angle));
    let base: Map2 = composition(
        composition(ctx.map, extrusion(r)),
        Map2 {
            u: dir,
            v: perp(dir),
            origin: position(r, 10),
        },
    );
    let cols: i32 = clamp(integer(r, 70, 1) as f64, 1.0f64, 100.0f64) as i32;
    let rows: i32 = clamp(integer(r, 71, 1) as f64, 1.0f64, 100.0f64) as i32;
    let dx: f64 = value_at(r, 44);
    let dy: f64 = value_at(r, 45);
    if !spend(d, rows * cols) {
        return;
    }
    {
        let mut j: i32 = 0;
        while j < rows && !(*d).failed {
            {
                {
                    let mut k: i32 = 0;
                    while k < cols && !(*d).failed {
                        {
                            let offset: V = v(
                                (k as f64) * dx - sx * (*block).base.x,
                                (j as f64) * dy - sy * (*block).base.y,
                            );
                            child.map = composition(
                                base,
                                Map2 {
                                    u: v(sx, 0.0f64),
                                    v: v(0.0f64, sy),
                                    origin: offset,
                                },
                            );
                            expand(d, (*block).first, (*block).end, child);
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
}

unsafe fn expand(d: *mut Decoder, first: i32, end: i32, ctx: Instance) {
    {
        let mut i: i32 = first;
        'cycle1: while i < end && !(*d).failed {
            {
                let r: Rec = (*d).records.get(i);
                if {
                    (*d).visits += 1;
                    (*d).visits
                } > MAX_VISITS
                    || !spend(d, r.len() + 1)
                {
                    (*d).failed = true;
                    return;
                }
                let poly: bool = entity(r, c"POLYLINE");
                let start: i32 = i + 1;
                if poly {
                    while i + 1 < end && entity((*d).records.get(i + 1), c"VERTEX") {
                        i += 1;
                        if !spend(d, (*d).records.get(i).len() + 1) {
                            return;
                        }
                    }
                }
                if (entity(r, c"SEQEND") as i32) != 0
                    || (entity(r, c"ATTDEF") as i32) != 0
                    || integer(r, 60, 0) == 1
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ctx.depth == 0 && integer(r, 67, 0) == 1 {
                    (*(*d).file).skipped += 1;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut e: DxfItem = style_item(d, r, ctx);
                if (*d).failed {
                    return;
                }
                let m: Map2 = ctx.map;
                if entity(r, c"LINE") {
                    e.v = (resize(null_mut::<c_void>(), 2usize * size_of::<DxfVertex>())
                        as *mut DxfVertex);
                    e.n = 2;
                    {
                        let mut k: i32 = 0;
                        while k < 2 {
                            (*e.v.offset(k as isize)) = DxfVertex {
                                pos: map_pos(m, position(r, 10 + k)),
                                z: if ctx.depth != 0 {
                                    0.0f64
                                } else {
                                    value_at(r, 30 + k)
                                },
                                bulge: 0.0f64,
                            };
                            k += 1;
                        }
                    }
                    emit_item(d, e);
                } else if entity(r, c"POINT") {
                    e.kind = IMPORT_POINT;
                    e.anchor = map_pos(m, position(r, 10));
                    e.z = if ctx.depth != 0 {
                        0.0f64
                    } else {
                        value_at(r, 30)
                    };
                    emit_item(d, e);
                } else if poly {
                    polyline(d, e, r, ctx, start, i + 1);
                } else if (entity(r, c"LWPOLYLINE") as i32) != 0
                    || (entity(r, c"LEADER") as i32) != 0
                {
                    lightweight_path(d, e, r, ctx, entity(r, c"LEADER"));
                } else if (entity(r, c"CIRCLE") as i32) != 0 || (entity(r, c"ARC") as i32) != 0 {
                    conic(d, e, r, composition(m, extrusion(r)));
                } else if entity(r, c"ELLIPSE") {
                    conic(d, e, r, m);
                } else if (entity(r, c"TEXT") as i32) != 0
                    || (entity(r, c"MTEXT") as i32) != 0
                    || (entity(r, c"ATTRIB") as i32) != 0
                {
                    text_entity(d, e, r, m);
                } else if (entity(r, c"3DFACE") as i32) != 0
                    || (entity(r, c"SOLID") as i32) != 0
                    || (entity(r, c"TRACE") as i32) != 0
                {
                    solid_face(d, e, r, ctx);
                } else if entity(r, c"SPLINE") {
                    spline_entity(d, e, r, m);
                } else if entity(r, c"HATCH") {
                    hatch_entity(d, e, r, composition(m, extrusion(r)));
                } else if (entity(r, c"INSERT") as i32) != 0
                    || (entity(r, c"DIMENSION") as i32) != 0
                {
                    insert_block(d, e, r, ctx);
                } else {
                    (*(*d).file).skipped += 1;
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn parse_dxf(data: *mut i8, size: usize) -> *mut DxfFile {
    if data.is_null() || size == 0 || size > MAX_SOURCE {
        return null_mut::<DxfFile>();
    }
    // SAFETY: the caller passes `size` readable bytes at `data`, which stay
    // untouched while this call reads them.
    let input = core::slice::from_raw_parts(data as *const u8, size);
    let Some(records) = drawing_utf8(input).and_then(read_records) else {
        return null_mut::<DxfFile>();
    };
    let mut file: *mut DxfFile = (calloc(1usize, size_of::<DxfFile>()) as *mut DxfFile);
    if file.is_null() {
        return null_mut::<DxfFile>();
    }
    (*file).layers = node(ARRAY);
    (*file).measurement = -1i32;
    // Every helper takes the decoder by raw pointer, so own it through one.
    let d: *mut Decoder = Box::into_raw(Box::new(Decoder {
        file,
        records: &records,
        blocks: null_mut(),
        nb: 0,
        visits: 0,
        budget: 64000000,
        chain: [null_mut(); 16],
        linetypes: node(OBJECT),
        layer_hash: [0; 8192],
        failed: false,
    }));
    let mut first: i32 = 0;
    let mut end: i32 = 0;
    if scan_file(d, &raw mut first, &raw mut end) {
        let base: i32 = layer_index(d, c"0".as_ptr().cast_mut());
        expand(
            d,
            first,
            end,
            Instance {
                map: IDENTITY,
                layer: base,
                weight: -1i32,
                ..Default::default()
            },
        );
    } else {
        (*d).failed = true;
    }
    if ((*d).failed as i32) != 0 || (*file).count == 0 {
        free_dxf(file);
        file = null_mut::<DxfFile>();
    }
    free((*d).blocks as *mut c_void);
    drop((*d).linetypes);
    // SAFETY: `d` came from Box::into_raw above and nothing uses it after this.
    core::mem::drop(Box::from_raw(d));
    return file;
}

#[no_mangle]
pub unsafe extern "C" fn read_dxf(path: *mut u16) -> *mut DxfFile {
    let stream: *mut c_void = _wfopen(path, wide_ptr!("rb"));
    if stream.is_null() {
        return null_mut::<DxfFile>();
    }
    let len: i64 = _filelengthi64(_fileno(stream));
    let bytes: *mut i8 = ((if (len > 0i64 && len <= ((32u32 * 1024u32 * 1024u32) as i64)) {
        malloc(len as usize)
    } else {
        null_mut::<c_void>()
    }) as *mut i8);
    let mut result: *mut DxfFile = null_mut::<DxfFile>();
    if !bytes.is_null()
        && fread(bytes as *mut c_void, 1usize, len as usize, stream) == (len as usize)
    {
        result = parse_dxf(bytes, len as usize);
    }
    free(bytes as *mut c_void);
    fclose(stream);
    return result;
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
        item_bounds(&mut b, &item, &path);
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
    fn reads_fields_like_the_c_decoder() {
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
}
