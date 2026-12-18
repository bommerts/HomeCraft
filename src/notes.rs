use crate::*;
use core::ffi::CStr;
use std::ffi::CString;
#[no_mangle]
pub unsafe extern "C" fn note_styles(p: *mut Json) -> *mut Json {
    let list: *mut Json = get(settings(p), c"textStyles".as_ptr().cast_mut());
    return (if (count(list) != 0) {
        list
    } else {
        property(
            (scene_library()).data,
            c"annotation.styles".as_ptr().cast_mut(),
        )
    });
}

#[no_mangle]
pub unsafe extern "C" fn note_types(p: *mut Json) -> *mut Json {
    let list: *mut Json = get(settings(p), c"noteTypes".as_ptr().cast_mut());
    return (if (count(list) != 0) {
        list
    } else {
        property(
            (scene_library()).data,
            c"annotation.notes".as_ptr().cast_mut(),
        )
    });
}

#[no_mangle]
pub unsafe extern "C" fn note_style(p: *mut Json, o: *mut Json) -> *mut Json {
    let list: *mut Json = note_styles(p);
    let mut name: *mut i8 = text(o, c"style".as_ptr().cast_mut());
    if ((*name) == 0) {
        name = text(
            get(settings(p), c"textDefaults".as_ptr().cast_mut()),
            c"style".as_ptr().cast_mut(),
        );
    }
    let st: *mut Json = find_id(
        list,
        (if (((*name) as i32) != 0) {
            name
        } else {
            c"default".as_ptr().cast_mut()
        }),
    );
    return (if !(st).is_null() { st } else { at(list, 0) });
}

#[no_mangle]
pub unsafe extern "C" fn note_layer(o: *mut Json) -> *mut i8 {
    if ((*text(o, c"layer".as_ptr().cast_mut())) != 0) {
        return text(o, c"layer".as_ptr().cast_mut());
    }
    let k: *mut i8 = text(
        property(
            (scene_library()).data,
            c"annotation.layers".as_ptr().cast_mut(),
        ),
        text(o, c"kind".as_ptr().cast_mut()),
    );
    return (if (((*k) as i32) != 0) {
        k
    } else {
        c"text".as_ptr().cast_mut()
    });
}

/// Take the lowest unused note number at or after `current`, then step past it.
fn next_free_number(used: &[bool], current: &mut i32, n: i32) -> i32 {
    while *current <= n && used.get(*current as usize).copied().unwrap_or(false) {
        *current += 1;
    }
    let picked = *current;
    *current += 1;
    picked
}

fn assign_numbers(list: PlanRef<'_>, mut result: PlanEdit<'_>) {
    let n = list.count();
    if n <= 0 {
        return;
    }
    let mut used = vec![false; n as usize + 2];
    let notes = || list.children().filter(|o| o.is(c"kind", c"note"));
    for o in notes() {
        let num = o.num(c"num");
        if num > 0.0 && num <= n as f64 && num.floor() == num {
            used[num as usize] = true;
        }
    }
    let mut current = 1;
    for o in notes() {
        let mut num = o.num(c"num");
        if num <= 0.0 || num.floor() != num {
            num = next_free_number(&used, &mut current, n) as f64;
        }
        result.set_number(o.id(), num);
    }
}

#[no_mangle]
pub unsafe extern "C" fn note_numbers(p: *mut Json) -> *mut Json {
    let result = node(OBJECT);
    assign_numbers(
        PlanRef::from_raw(p).field(c"annotations"),
        PlanEdit::from_raw(result),
    );
    result
}

fn scheduled_note(o: PlanRef<'_>, schedule: PlanRef<'_>) -> bool {
    let level = schedule.text(c"levelId");
    let kind = schedule.text(c"type");
    o.is(c"kind", c"note")
        && (schedule.flag(c"allFloors") || level.is_empty() || o.is(c"levelId", level))
        && (kind.is_empty() || kind == c"all" || o.is(c"type", kind))
}

#[no_mangle]
pub unsafe extern "C" fn note_rows(
    p: *mut Json,
    schedule: *mut Json,
    numbers: *mut Json,
) -> *mut Json {
    let own = if numbers.is_null() {
        note_numbers(p)
    } else {
        null_mut()
    };
    let numbers = PlanRef::from_raw(if numbers.is_null() { own } else { numbers });
    let list = PlanRef::from_raw(p).field(c"annotations");
    let schedule = PlanRef::from_raw(schedule);
    let rows = node(ARRAY);
    let mut result = PlanEdit::from_raw(rows);
    let mut budget = 32usize * 1024 * 1024;
    let mut out = Expansion {
        text: Vec::new(),
        tokens: 0,
        macros: get(settings(p), c"textMacros".as_ptr().cast_mut()),
    };
    for (i, o) in list.children().enumerate() {
        if !scheduled_note(o, schedule) {
            continue;
        }
        out.text.clear();
        out.tokens = 0;
        expand_part(
            &mut out,
            p,
            o.text(c"levelId").as_ptr().cast_mut(),
            o.text(c"text").to_bytes(),
            0,
        );
        let Some(left) = budget.checked_sub(out.text.len() + 128) else {
            break;
        };
        budget = left;
        out.text.push(0);
        let mut row = result.append_object();
        row.set_number(c"num", numbers.num(o.id()));
        row.set_number(c"index", i as f64);
        row.set_text(c"id", o.id());
        row.set_text(c"type", o.text(c"type"));
        row.set_text(
            c"text",
            CStr::from_bytes_until_nul(&out.text).expect("appended terminator"),
        );
    }
    result.sort_rows(|a, b| {
        a.num(c"num")
            .partial_cmp(&b.num(c"num"))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.num(c"index").total_cmp(&b.num(c"index")))
    });
    drop(own);
    rows
}

/// Borrow a NUL-terminated string as bytes, without the terminator.
unsafe fn bytes_of<'a>(s: *const i8) -> &'a [u8] {
    // SAFETY: callers pass a live NUL-terminated string that outlives the borrow.
    CStr::from_ptr(s.cast()).to_bytes()
}

/// Copy bytes into a NUL-terminated block that the caller releases with `free`.
unsafe fn c_copy(s: &[u8]) -> *mut i8 {
    let out = resize(null_mut::<c_void>(), s.len() + 1) as *mut u8;
    // SAFETY: resize never returns null and the block holds s.len() + 1 bytes.
    core::ptr::copy_nonoverlapping(s.as_ptr(), out, s.len());
    out.add(s.len()).write(0);
    out.cast()
}

fn macro_char(c: u8, first: bool) -> bool {
    c == b'_' || c.is_ascii_alphabetic() || (!first && (c.is_ascii_digit() || c == b'.'))
}

fn valid_macro_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.iter().enumerate().all(|(i, &c)| macro_char(c, i == 0))
}

#[no_mangle]
pub unsafe extern "C" fn valid_macro(name: *mut i8) -> bool {
    !name.is_null() && valid_macro_name(bytes_of(name))
}

unsafe fn builtin_macro(
    p: *mut Json,
    level: *mut i8,
    name: &[u8],
    buf: &mut [i8; 4096],
) -> *mut i8 {
    let symbol = match name {
        b"degree" => Some(c"\xc2\xb0"),
        b"plus_minus" => Some(c"\xc2\xb1"),
        b"diameter" => Some(c"\xe2\x8c\x80"),
        b"centerline" => Some(c"\xe2\x84\x84"),
        b"squared" => Some(c"\xc2\xb2"),
        _ => None,
    };
    if let Some(symbol) = symbol {
        return symbol.as_ptr().cast_mut();
    }
    if name == b"floor_name" {
        return text(
            find_id(
                get(p, c"levels".as_ptr().cast_mut()),
                (if !(level).is_null() {
                    level
                } else {
                    c"".as_ptr().cast_mut()
                }),
            ),
            c"name".as_ptr().cast_mut(),
        );
    }
    let buf: *mut i8 = buf.as_mut_ptr();
    let mut w: [u16; 1024] = [0; 1024];
    let w_len = w.len() as i32;
    if name == b"file" {
        let mut file: *mut u16 = wcsrchr(((app().path.as_ptr()) as *mut u16), 92u16);
        file = (if !(file).is_null() {
            (file).offset((1isize))
        } else {
            ((app().path.as_ptr()) as *mut u16)
        });
        if (WideCharToMultiByte(
            (65001u32),
            (0u32),
            file,
            (-1i32),
            buf,
            4096,
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0)
        {
            (*buf) = (0 as i8);
        }
        return buf;
    }
    match name {
        b"time" => {
            GetTimeFormatEx(
                null_mut::<u16>(),
                (2u32),
                null_mut::<_SYSTEMTIME>(),
                null_mut::<u16>(),
                w.as_mut_ptr(),
                w_len,
            );
        }
        b"date.short" => {
            GetDateFormatEx(
                null_mut::<u16>(),
                (0u32),
                null_mut::<_SYSTEMTIME>(),
                wide_ptr!("M/d/yy"),
                w.as_mut_ptr(),
                w_len,
                null_mut::<u16>(),
            );
        }
        b"date" | b"date.long" => {
            let flags: u32 = if name == b"date.long" { 2 } else { 1 };
            GetDateFormatEx(
                null_mut::<u16>(),
                flags,
                null_mut::<_SYSTEMTIME>(),
                null_mut::<u16>(),
                w.as_mut_ptr(),
                w_len,
                null_mut::<u16>(),
            );
        }
        _ => return null_mut::<i8>(),
    }
    if (WideCharToMultiByte(
        (65001u32),
        (0u32),
        w.as_mut_ptr(),
        (-1i32),
        buf,
        4096,
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        (*buf) = (0 as i8);
    }
    return buf;
}

/// Most bytes one expanded note may hold.
const EXPAND_LIMIT: usize = 4 * NOTE_MAX_TEXT as usize;
/// Most macro references one expansion resolves; the rest is copied as typed.
const EXPAND_TOKENS: i32 = 4096;

struct Expansion {
    text: Vec<u8>,
    tokens: i32,
    macros: *mut Json,
}

/// Longest prefix of `s` that fits in `room` bytes without cutting a UTF-8 sequence.
fn clip_utf8(s: &[u8], room: usize) -> &[u8] {
    if s.len() <= room {
        return s;
    }
    let mut n = room;
    while n != 0 && s[n] & 0xC0 == 0x80 {
        n -= 1;
    }
    &s[..n]
}

/// Append `s`, stopping at the expansion limit.
fn append_text(out: &mut Vec<u8>, s: &[u8]) {
    let room = EXPAND_LIMIT.saturating_sub(out.len());
    out.extend_from_slice(clip_utf8(s, room));
}

/// Length of the macro name after the `%` at `s[0]`, if a second `%` closes it.
fn macro_token(s: &[u8]) -> Option<usize> {
    let mut end = 1;
    while end <= 255 && s.get(end).is_some_and(|&c| macro_char(c, end == 1)) {
        end += 1;
    }
    (end != 1 && s.get(end) == Some(&b'%')).then_some(end - 1)
}

unsafe fn expand_part(out: &mut Expansion, p: *mut Json, level: *mut i8, mut s: &[u8], depth: i32) {
    let macros: *mut Json = out.macros;
    while !s.is_empty() && out.text.len() < EXPAND_LIMIT {
        let from = s.iter().position(|&c| c == b'%');
        let Some(from) = from.filter(|_| out.tokens < EXPAND_TOKENS) else {
            append_text(&mut out.text, s);
            return;
        };
        append_text(&mut out.text, &s[..from]);
        let token = &s[from..];
        let Some(n) = macro_token(token) else {
            append_text(&mut out.text, b"%");
            s = &token[1..];
            continue;
        };
        out.tokens += 1;
        let mut name = [0u8; 256];
        name[..n].copy_from_slice(&token[1..=n]);
        let name_ptr: *mut i8 = name.as_mut_ptr().cast();
        let mut custom: *mut Json = null_mut::<Json>();
        for i in 0..count(macros) {
            if is(at(macros, i), c"name".as_ptr().cast_mut(), name_ptr) {
                custom = at(macros, i);
                break;
            }
        }
        if !custom.is_null() && depth < 4 {
            let value = bytes_of(text(custom, c"value".as_ptr().cast_mut()));
            expand_part(out, p, level, value, depth + 1);
        } else {
            let mut buf: [i8; 4096] = [0; 4096];
            let value: *mut i8 = if !custom.is_null() {
                text(custom, c"value".as_ptr().cast_mut())
            } else {
                builtin_macro(p, level, &name[..n], &mut buf)
            };
            if !value.is_null() {
                append_text(&mut out.text, bytes_of(value));
            } else {
                append_text(&mut out.text, &token[..n + 2]);
            }
        }
        s = &token[n + 2..];
    }
}

#[no_mangle]
pub unsafe extern "C" fn expand_with_macros(
    p: *mut Json,
    level: *mut i8,
    s: *mut i8,
    macros: *mut Json,
) -> *mut i8 {
    let mut out = Expansion {
        text: Vec::new(),
        tokens: 0,
        macros,
    };
    let source: &[u8] = if s.is_null() { &[] } else { bytes_of(s) };
    expand_part(&mut out, p, level, source, 0);
    c_copy(&out.text)
}

#[no_mangle]
pub unsafe extern "C" fn expand_text(p: *mut Json, level: *mut i8, s: *mut i8) -> *mut i8 {
    return expand_with_macros(
        p,
        level,
        s,
        get(settings(p), c"textMacros".as_ptr().cast_mut()),
    );
}

/// Plan collections a label can point at, in lookup order.
const LABEL_SETS: [&CStr; 29] = [
    c"walls",
    c"objects",
    c"openings",
    c"roomTags",
    c"cadShapes",
    c"cadBlocks",
    c"mepRuns",
    c"stairs",
    c"beams",
    c"decks",
    c"roofPlanes",
    c"slabs",
    c"piers",
    c"fences",
    c"countertops",
    c"backsplashes",
    c"cameras",
    c"ceilingPlanes",
    c"moldingPolylines",
    c"dimensions",
    c"terrainWalls",
    c"siteFeatures",
    c"gableLines",
    c"propertyLines",
    c"framingMembers",
    c"framingLines",
    c"skylights",
    c"dormers",
    c"cornerTrims",
];

#[no_mangle]
pub unsafe extern "C" fn label_target(p: *mut Json, o: *mut Json) -> *mut Json {
    let ref_: *mut Json = get(o, c"target".as_ptr().cast_mut());
    let kind: *mut i8 = c"type".as_ptr().cast_mut();
    for set in LABEL_SETS {
        let name: *mut i8 = set.as_ptr().cast_mut();
        if *text(ref_, kind) != 0
            && !is(ref_, kind, entity_type(name))
            && !is(ref_, kind, name)
            && !(set == c"mepRuns" && is(ref_, kind, c"mepRun".as_ptr().cast_mut()))
        {
            continue;
        }
        let item: *mut Json = find_id(get(p, name), id(ref_));
        if !item.is_null() {
            return item;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn label_tip(p: *mut Json, o: *mut Json) -> V {
    let item: *mut Json = label_target(p, o);
    let w: *mut Json = host(p, item);
    if !(w).is_null() {
        return along(w, num(item, c"offset".as_ptr().cast_mut()));
    }
    if (!(get(item, c"a".as_ptr().cast_mut())).is_null()
        && !(get(item, c"b".as_ptr().cast_mut())).is_null())
    {
        return mul(
            add(
                pt(item, c"a".as_ptr().cast_mut()),
                pt(item, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        );
    }
    if (!(get(item, c"x".as_ptr().cast_mut())).is_null()
        && !(get(item, c"y".as_ptr().cast_mut())).is_null())
    {
        return xy(item);
    }
    if !(get(item, c"at".as_ptr().cast_mut())).is_null() {
        if (p == plan()) {
            {
                let mut i: i32 = 0;
                while (i < (app().faces.get()).n) {
                    if ((*((app().faces.get()).room).offset(i as isize)).tag == item) {
                        return (*((app().faces.get()).room).offset(i as isize)).label;
                    }
                    i += 1;
                }
            }
        }
        return pt(item, c"at".as_ptr().cast_mut());
    }
    return pt(o, c"tip".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn note_text(p: *mut Json, o: *mut Json) -> *mut i8 {
    let mut src: *mut i8 = text(o, c"text".as_ptr().cast_mut());
    let label: String;
    if (((*src) == 0)
        && ((is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut()) as i32) != 0))
    {
        let item: *mut Json = label_target(p, o);
        let ref_: *mut Json = get(o, c"target".as_ptr().cast_mut());
        if (!(item).is_null()
            && ((is(
                ref_,
                c"type".as_ptr().cast_mut(),
                c"opening".as_ptr().cast_mut(),
            ) as i32)
                != 0))
        {
            let width: i32 = (clamp(
                round(num(item, c"width".as_ptr().cast_mut())),
                0.0f64,
                100000.0f64,
            ) as i32);
            let height: i32 = (clamp(
                round(num(item, c"height".as_ptr().cast_mut())),
                0.0f64,
                100000.0f64,
            ) as i32);
            // Feet and inches of width then height, such as 3068, with a terminator.
            label = format!(
                "{}{}{}{}\0",
                width / 12,
                width % 12,
                height / 12,
                height % 12
            );
            src = label.as_ptr().cast::<i8>().cast_mut();
        } else if (!(item).is_null()
            && ((is(
                ref_,
                c"type".as_ptr().cast_mut(),
                c"object".as_ptr().cast_mut(),
            ) as i32)
                != 0))
        {
            src = text(item, c"label".as_ptr().cast_mut());
            if ((*src) == 0) {
                src = text(
                    definition(scene_library(), item),
                    c"name".as_ptr().cast_mut(),
                );
            }
            if ((*src) == 0) {
                src = c"Object".as_ptr().cast_mut();
            }
        } else if (!(item).is_null()
            && ((is(
                ref_,
                c"type".as_ptr().cast_mut(),
                c"room".as_ptr().cast_mut(),
            ) as i32)
                != 0))
        {
            src = room_name(scene_library(), p, item);
        } else if (!(item).is_null()
            && ((is(
                ref_,
                c"type".as_ptr().cast_mut(),
                c"wall".as_ptr().cast_mut(),
            ) as i32)
                != 0))
        {
            src = (if (((*text(item, c"name".as_ptr().cast_mut())) as i32) != 0) {
                text(item, c"name".as_ptr().cast_mut())
            } else {
                c"Wall".as_ptr().cast_mut()
            });
        } else {
            src = (if (((*text(item, c"name".as_ptr().cast_mut())) as i32) != 0) {
                text(item, c"name".as_ptr().cast_mut())
            } else {
                text(ref_, c"type".as_ptr().cast_mut())
            });
        }
    }
    return expand_text(p, text(o, c"levelId".as_ptr().cast_mut()), src);
}

/// Convert UTF-8 to UTF-16 without a terminator. Text that cannot be converted,
/// or that is longer than four notes, comes back empty.
unsafe fn wide_note(s: *mut i8) -> Vec<u16> {
    let mut n: i32 = MultiByteToWideChar((65001u32), (0u32), s, (-1i32), null_mut::<u16>(), 0);
    if n <= 0 || n > 4 * NOTE_MAX_TEXT + 1 {
        n = 1;
    }
    let mut buf = vec![0u16; n as usize];
    wide(buf.as_mut_ptr(), n, s);
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    buf.truncate(len);
    buf
}

/// Split note text into display lines, each a (start, length) range of `text`.
/// Hard breaks are CR, LF or CRLF. With a nonzero `limit`, longer lines break at
/// the last space that fits (or mid-word when there is none), never inside a
/// surrogate pair, and the spaces around the break are dropped.
fn wrap_lines(
    text: &[u16],
    limit: usize,
    max_lines: usize,
    space: &dyn Fn(u16) -> bool,
) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut s = 0;
    loop {
        let end = text[s..]
            .iter()
            .position(|&c| c == 13 || c == 10)
            .map_or(text.len(), |i| s + i);
        loop {
            let seg = &text[s..end];
            let mut n = seg.len();
            let mut next = n;
            if limit > 0 && n > limit {
                let mut k = limit;
                while k > 0 && !space(seg[k]) {
                    k -= 1;
                }
                if k == 0 {
                    k = limit;
                }
                if (0xD800..=0xDBFF).contains(&seg[k - 1]) && (0xDC00..=0xDFFF).contains(&seg[k]) {
                    k = if k > 1 { k - 1 } else { k + 1 };
                }
                n = k;
                next = k;
                while n != 0 && space(seg[n - 1]) {
                    n -= 1;
                }
                while next < seg.len() && space(seg[next]) {
                    next += 1;
                }
            }
            lines.push((s, n));
            if lines.len() >= max_lines {
                return lines;
            }
            s += next;
            if s >= end {
                break;
            }
        }
        if end == text.len() {
            return lines;
        }
        s = end + 1;
        if text[end] == 13 && text.get(s) == Some(&10) {
            s += 1;
        }
    }
}

unsafe fn note_wrap(b: &mut NoteBox, text0: &[u16], limit: i32) {
    let len: usize = text0.len();
    let capacity: usize = (len + 2).min(NOTE_MAX_LINES as usize);
    let lines = wrap_lines(
        text0,
        usize::try_from(limit).unwrap_or(0),
        NOTE_MAX_LINES as usize,
        &|c| unsafe { iswctype(c, 8u16) != 0 },
    );
    b.lines = (resize(null_mut::<c_void>(), (capacity * size_of::<*mut u16>())) as *mut *mut u16);
    b.content = (resize(
        null_mut::<c_void>(),
        (((len + capacity) + (2usize)) * size_of::<u16>()),
    ) as *mut u16);
    let mut out: *mut u16 = b.content;
    // Every line but the last uses up a character, so there are at most len + 1.
    for &(start, n) in lines.iter().take(capacity) {
        let line = &text0[start..start + n];
        // SAFETY: at most `capacity` lines are stored, and their text plus one
        // terminator each fits in the len + capacity + 2 units of `content`.
        *b.lines.add(b.n as usize) = out;
        b.n += 1;
        core::ptr::copy_nonoverlapping(line.as_ptr(), out, n);
        out.add(n).write(0);
        out = out.add(n + 1);
        if limit == 0 {
            b.width = fmax(
                b.width,
                (((if n != 0 { n } else { 1 }) as f64) * b.size * 0.6f64)
                    * (if b.bold { 1.05f64 } else { 1.0f64 }),
            );
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn note_box(p: *mut Json, o: *mut Json) -> NoteBox {
    let style: *mut Json = note_style(p, o);
    let mut b: NoteBox = NoteBox {
        size: clamp(
            number(
                o,
                c"size".as_ptr().cast_mut(),
                number(style, c"size".as_ptr().cast_mut(), 6.0f64),
            ),
            0.01f64,
            10000.0f64,
        ),
        angle: num(o, c"angle".as_ptr().cast_mut()),
        at: pt(o, c"at".as_ptr().cast_mut()),
        bold: option(
            o,
            c"bold".as_ptr().cast_mut(),
            flag(style, c"bold".as_ptr().cast_mut()),
        ),
        italic: option(
            o,
            c"italic".as_ptr().cast_mut(),
            flag(style, c"italic".as_ptr().cast_mut()),
        ),
        underline: option(
            o,
            c"underline".as_ptr().cast_mut(),
            flag(style, c"underline".as_ptr().cast_mut()),
        ),
        ink: (if !(get(o, c"color".as_ptr().cast_mut())).is_null() {
            text(o, c"color".as_ptr().cast_mut())
        } else {
            text(style, c"color".as_ptr().cast_mut())
        }),
        fill: (if !(get(o, c"fill".as_ptr().cast_mut())).is_null() {
            text(o, c"fill".as_ptr().cast_mut())
        } else {
            text(style, c"fill".as_ptr().cast_mut())
        }),
        ..Default::default()
    };
    if flag(o, c"rich".as_ptr().cast_mut()) {
        (b).width = fmax(0.0f64, num(o, c"width".as_ptr().cast_mut()));
    }
    let limit: i32 = (if ((b).width > 0.0f64) {
        (clamp(
            floor(((b).width / (0.6f64 * (b).size))),
            1.0f64,
            ((4 * NOTE_MAX_TEXT) as f64),
        ) as i32)
    } else {
        0
    });
    let src: *mut i8 = note_text(p, o);
    let w = wide_note(src);
    free((src as *mut c_void));
    note_wrap(&mut b, &w, limit);
    (b).height = ((((b).n as f64) * (b).size) * 1.2f64);
    (b).left = (if ((is(
        o,
        c"align".as_ptr().cast_mut(),
        c"center".as_ptr().cast_mut(),
    ) as i32)
        != 0)
    {
        ((-(b).width) * 0.5f64)
    } else {
        (if ((is(
            o,
            c"align".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        {
            (-(b).width)
        } else {
            0.0f64
        })
    });
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn free_note_box(b: *mut NoteBox) {
    free(((*b).content as *mut c_void));
    free(((*b).lines as *mut c_void));
    (*b) = NoteBox::default();
}

#[no_mangle]
pub unsafe extern "C" fn note_location(b: *mut NoteBox, x: f64, y: f64) -> V {
    return add((*b).at, rotate(v(x, y), (*b).angle));
}

#[no_mangle]
pub unsafe extern "C" fn note_leader(b: *mut NoteBox, toward: V) -> V {
    let l: V = note_location(b, ((*b).left - ((*b).size * 0.3f64)), ((*b).size * 0.6f64));
    let r: V = note_location(
        b,
        (((*b).left + (*b).width) + ((*b).size * 0.3f64)),
        ((*b).size * 0.6f64),
    );
    return (if (dist(l, toward) <= dist(r, toward)) {
        l
    } else {
        r
    });
}

/// Budget charged for each queued change, on top of its text.
const CHANGE_BYTES: usize = 3 * size_of::<usize>();
/// Total bytes of replacement text one search may queue.
const SEARCH_BUDGET: usize = 32 * 1024 * 1024;

struct TextChange {
    o: *mut Json,
    key: *mut i8,
    text0: CString,
}

struct NoteSearch {
    query: Vec<u16>,
    replacement: Vec<u16>,
    match_case: bool,
    whole: bool,
    replace: bool,
    items: Vec<TextChange>,
    budget: usize,
    found: i32,
    failed: bool,
    results: *mut PlanTextResults,
    owner: *mut Json,
    group: *mut i8,
}

impl NoteSearch {
    fn new(query: Vec<u16>, replacement: Vec<u16>) -> Self {
        Self {
            query,
            replacement,
            match_case: false,
            whole: false,
            replace: false,
            items: Vec::new(),
            budget: SEARCH_BUDGET,
            found: 0,
            failed: false,
            results: null_mut(),
            owner: null_mut(),
            group: null_mut(),
        }
    }
}

unsafe fn word(mut c: u16) -> bool {
    let mut type_: u16 = (0u16);
    return (((c as i32) == (95u16 as i32))
        || ((GetStringTypeW((1u32), (&raw mut c), 1, (&raw mut type_)) != 0)
            && (((type_ as i32) & (256 | 4)) != 0)));
}

/// First place `query` occurs in `src`, comparing UTF-16 units exactly.
fn find_units(src: &[u16], query: &[u16]) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    src.windows(query.len()).position(|w| w == query)
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|w| w == needle)
}

/// What one pass over a text field found.
struct FieldScan {
    hits: i32,
    failed: bool,
    /// The rewritten text, when at least one match was replaced and it fits.
    text: Option<Vec<u16>>,
}

/// Count the matches of a `query_len`-unit query in `src` and, given a
/// replacement, build the rewritten text of at most `max` units. `find` returns
/// the offset of the next match in the slice it is given, and `word` says
/// whether a unit is part of a word (it sees 0 past the end of the text).
fn scan_field(
    src: &[u16],
    query_len: usize,
    replacement: Option<&[u16]>,
    whole: bool,
    max: usize,
    find: &mut dyn FnMut(&[u16]) -> Option<usize>,
    word: &dyn Fn(u16) -> bool,
) -> FieldScan {
    let n = src.len();
    let mut scan = FieldScan {
        hits: 0,
        failed: false,
        text: None,
    };
    let mut out: Option<Vec<u16>> = None;
    let mut pos = 0;
    let mut taken = 0;
    while pos + query_len <= n {
        let Some(k) = find(&src[pos..]) else {
            break;
        };
        pos += k;
        let after = src.get(pos + query_len).copied().unwrap_or(0);
        if whole && ((pos != 0 && word(src[pos - 1])) || word(after)) {
            pos += 1;
            continue;
        }
        scan.hits += 1;
        if let Some(replacement) = replacement {
            let len = out.as_ref().map_or(0, Vec::len);
            if len + pos - taken + replacement.len() > max {
                scan.failed = true;
                break;
            }
            let out = out.get_or_insert_with(Vec::new);
            out.extend_from_slice(&src[taken..pos]);
            out.extend_from_slice(replacement);
        }
        pos += query_len;
        taken = pos;
    }
    if let Some(mut out) = out.filter(|_| !scan.failed) {
        if out.len() + n - taken > max {
            scan.failed = true;
        } else {
            out.extend_from_slice(&src[taken..]);
            scan.text = Some(out);
        }
    }
    scan
}

unsafe fn replace_field(f: &mut NoteSearch, o: *mut Json, key: *mut i8) -> bool {
    let original: *mut i8 = text(o, key);
    if *original == 0 || f.failed {
        return false;
    }
    let src = wide_note(original);
    if src.is_empty() && f.replace {
        f.failed = true;
        return false;
    }
    let scan = {
        let query = f.query.as_slice();
        let match_case = f.match_case;
        let mut find = |rest: &[u16]| {
            if match_case {
                return find_units(rest, query);
            }
            // SAFETY: both pointers cover the lengths passed and are only read.
            let k = unsafe {
                FindStringOrdinal(
                    (4194304u32),
                    rest.as_ptr().cast_mut(),
                    rest.len() as i32,
                    query.as_ptr().cast_mut(),
                    query.len() as i32,
                    1,
                )
            };
            usize::try_from(k).ok()
        };
        scan_field(
            &src,
            query.len(),
            f.replace.then_some(f.replacement.as_slice()),
            f.whole,
            NOTE_MAX_TEXT as usize,
            &mut find,
            &|c| unsafe { word(c) },
        )
    };
    f.found += scan.hits;
    f.failed |= scan.failed;
    if let Some(out) = scan.text {
        // Unpaired surrogates cannot be stored as UTF-8, so they fail the change.
        let value = String::from_utf16(&out)
            .ok()
            .and_then(|s| CString::new(s).ok());
        match value {
            Some(value) if f.budget >= value.as_bytes_with_nul().len() + CHANGE_BYTES => {
                f.budget -= value.as_bytes_with_nul().len() + CHANGE_BYTES;
                f.items.push(TextChange {
                    o,
                    key,
                    text0: value,
                });
            }
            _ => f.failed = true,
        }
    }
    let hit = scan.hits > 0;
    if hit && !f.results.is_null() {
        // SAFETY: find_plan_text receives a valid results block from its caller.
        let results = &mut *f.results;
        let index = results.fields;
        results.fields += 1;
        let entry = usize::try_from(index)
            .ok()
            .and_then(|i| results.entries.get_mut(i));
        if let Some(entry) = entry {
            *entry = PlanTextMatch {
                item: f.owner,
                group: f.group,
                field: key,
                value: original,
                occurrences: scan.hits,
            };
        }
    }
    hit
}

/// Apply the queued changes, unless anything failed. Returns the match count, or -1.
unsafe fn finish_replacements(f: NoteSearch) -> i32 {
    if f.failed {
        return -1;
    }
    for change in &f.items {
        setstr(change.o, change.key, change.text0.as_ptr().cast_mut());
    }
    f.found
}

/// The `%name%` form a macro takes inside text.
fn macro_reference(name: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len() + 2);
    out.push(b'%');
    out.extend_from_slice(name);
    out.push(b'%');
    out
}

/// Fields of an annotation that may hold macro references.
const MACRO_FIELDS: [&CStr; 4] = [c"text", c"lower", c"tag", c"title"];

#[no_mangle]
pub unsafe extern "C" fn rename_macro(
    annotations: *mut Json,
    macros: *mut Json,
    old_name: *mut i8,
    new_name: *mut i8,
) -> bool {
    if (!valid_macro(old_name) || !valid_macro(new_name)) {
        return false;
    }
    let (old, new) = (bytes_of(old_name), bytes_of(new_name));
    if old == new {
        return true;
    }
    // Valid macro names are ASCII, so each byte is one UTF-16 unit.
    let from = macro_reference(old);
    let to = macro_reference(new);
    let mut f = NoteSearch::new(
        from.iter().map(|&c| u16::from(c)).collect(),
        to.iter().map(|&c| u16::from(c)).collect(),
    );
    f.match_case = true;
    f.replace = true;
    for i in 0..count(annotations) {
        let o: *mut Json = at(annotations, i);
        for key in MACRO_FIELDS {
            let key: *mut i8 = key.as_ptr().cast_mut();
            if contains_bytes(bytes_of(text(o, key)), &from) {
                replace_field(&mut f, o, key);
            }
        }
    }
    let value: *mut i8 = c"value".as_ptr().cast_mut();
    for i in 0..count(macros) {
        if contains_bytes(bytes_of(text(at(macros, i), value)), &from) {
            replace_field(&mut f, at(macros, i), value);
        }
    }
    return (finish_replacements(f) >= 0);
}

/// Plan collections whose names and labels are never searched.
const UNSEARCHED_GROUPS: [&[u8]; 15] = [
    b"levels",
    b"layerSets",
    b"userLayers",
    b"textures",
    b"wallTypes",
    b"roomTypes",
    b"renderBackdrops",
    b"layoutImages",
    b"cadImports",
    b"cadData",
    b"framingOverview",
    b"layerLocks",
    b"rendering",
    b"renderViews",
    b"layers3d",
];

fn searched_object_group(group: &[u8]) -> bool {
    !UNSEARCHED_GROUPS.contains(&group)
}

/// Text fields searched on every object when names are included.
const NAME_FIELDS: [&CStr; 9] = [
    c"text",
    c"label",
    c"name",
    c"title",
    c"note",
    c"notes",
    c"caption",
    c"description",
    c"comment",
];

unsafe fn scan_plan_text(
    p: *mut Json,
    params: *mut Json,
    level: *mut i8,
    replace: bool,
    select_hits: bool,
    results: *mut PlanTextResults,
) -> i32 {
    let find: *mut i8 = text(params, c"find".as_ptr().cast_mut());
    if *find == 0 {
        return 0;
    }
    let repl: *mut i8 = text(params, c"repl".as_ptr().cast_mut());
    let mut f = NoteSearch::new(wide_note(find), wide_note(repl));
    f.match_case = flag(params, c"matchCase".as_ptr().cast_mut());
    f.whole = flag(params, c"whole".as_ptr().cast_mut());
    f.replace = replace;
    f.results = results;
    if f.query.is_empty() {
        return 0;
    }
    if replace && f.replacement.is_empty() && *repl != 0 {
        return -1;
    }
    if select_hits {
        select_one(null_mut::<Json>());
    }
    let names: bool = flag(params, c"names".as_ptr().cast_mut());
    let kind: *mut i8 = c"kind".as_ptr().cast_mut();
    let level_key: *mut i8 = c"levelId".as_ptr().cast_mut();
    'groups: for index in 0..count(p) {
        let list: *mut Json = at(p, index);
        if (*list).kind != ARRAY || (*list).key.is_null() {
            continue;
        }
        let group: *mut i8 = (*list).key;
        let group_name = bytes_of(group);
        let dims: bool = group_name == b"dimensions";
        let notes: bool = group_name == b"annotations";
        if !dims && !notes && (!names || !searched_object_group(group_name)) {
            continue;
        }
        let drawn: bool = select_hits && entity_collection(group) && group_name != b"cadBlockDefs";
        f.group = group;
        for i in 0..count(list) {
            let o: *mut Json = at(list, i);
            if o.is_null() || (*o).kind != OBJECT || (!notes && !dims && *id(o) == 0) {
                continue;
            }
            let global: bool =
                *text(o, level_key) == 0 || is(o, kind, c"north".as_ptr().cast_mut());
            if !level.is_null() && !global && !is(o, level_key, level) {
                continue;
            }
            f.owner = o;
            let mut hit: bool = false;
            if names {
                for field in NAME_FIELDS {
                    hit |= replace_field(&mut f, o, field.as_ptr().cast_mut());
                }
            } else if notes {
                hit = replace_field(&mut f, o, c"text".as_ptr().cast_mut());
                if is(o, kind, c"note-schedule".as_ptr().cast_mut()) {
                    hit |= replace_field(&mut f, o, c"title".as_ptr().cast_mut());
                }
            }
            if dims {
                hit |= replace_field(&mut f, o, c"textOverride".as_ptr().cast_mut());
                let exts: *mut Json = get(o, c"exts".as_ptr().cast_mut());
                for j in 0..count(exts) {
                    let seg: *mut Json = get(at(exts, j), c"seg".as_ptr().cast_mut());
                    hit |= replace_field(&mut f, seg, c"lead".as_ptr().cast_mut());
                    hit |= replace_field(&mut f, seg, c"trail".as_ptr().cast_mut());
                }
            } else if notes {
                if is(o, kind, c"callout".as_ptr().cast_mut())
                    || is(o, kind, c"marker".as_ptr().cast_mut())
                {
                    hit |= replace_field(&mut f, o, c"lower".as_ptr().cast_mut());
                } else if is(o, kind, c"cloud".as_ptr().cast_mut()) {
                    hit |= replace_field(&mut f, o, c"tag".as_ptr().cast_mut());
                }
            }
            if hit
                && drawn
                && (global || here(o))
                && app().others_count.get()
                    < ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32)
                && !item_locked(o)
            {
                if (app().sel.get()).is_null() {
                    select_one(o);
                } else {
                    app().add_secondary(o);
                }
            }
            if f.failed {
                break 'groups;
            }
        }
    }
    return finish_replacements(f);
}

#[no_mangle]
pub unsafe extern "C" fn find_plan_text(
    p: *mut Json,
    params: *mut Json,
    level: *mut i8,
    results: *mut PlanTextResults,
) -> i32 {
    (*results).fields = 0;
    return scan_plan_text(p, params, level, false, false, results);
}

#[no_mangle]
pub unsafe extern "C" fn replace_text(
    p: *mut Json,
    params: *mut Json,
    level: *mut i8,
    replace: bool,
    select_hits: bool,
) -> i32 {
    return scan_plan_text(
        p,
        params,
        level,
        replace,
        select_hits,
        null_mut::<PlanTextResults>(),
    );
}

unsafe fn use_(s: *mut i8, fallback: *mut i8) -> *mut i8 {
    return (if (((*s) as i32) != 0) { s } else { fallback });
}

unsafe fn make_annotation(
    cmd: i32,
    a: V,
    b: V,
    pts: *mut Json,
    target: *mut Json,
    draft: bool,
) -> *mut Json {
    let p: *mut Json = plan();
    let cfg: *mut Json = get(settings(p), c"textDefaults".as_ptr().cast_mut());
    let st: *mut Json = note_style(p, null_mut::<Json>());
    let size: f64 = number(
        st,
        c"size".as_ptr().cast_mut(),
        number(cfg, c"size".as_ptr().cast_mut(), 6.0f64),
    );
    let kind: *mut i8 = (if (cmd == NOTE_LABEL) {
        c"label".as_ptr().cast_mut()
    } else {
        (if (cmd == NOTE_NORTH) {
            c"north".as_ptr().cast_mut()
        } else {
            (if (cmd == NOTE_CLOUD) {
                c"cloud".as_ptr().cast_mut()
            } else {
                (if (cmd == ARROW) {
                    c"arrow".as_ptr().cast_mut()
                } else {
                    (if ((cmd == NOTE_MARK) || (cmd == NOTE_POINT)) {
                        c"marker".as_ptr().cast_mut()
                    } else {
                        (if (cmd == NOTE_LIST) {
                            c"note-schedule".as_ptr().cast_mut()
                        } else {
                            (if (cmd == NOTE_FLAG) {
                                c"note".as_ptr().cast_mut()
                            } else {
                                (if (cmd == NOTE_CALLOUT) {
                                    c"callout".as_ptr().cast_mut()
                                } else {
                                    c"text".as_ptr().cast_mut()
                                })
                            })
                        })
                    })
                })
            })
        })
    });
    let mut o: *mut Json = null_mut::<Json>();
    if ((cmd == NOTE_LABEL) && ((target).is_null() || ((*id(target)) == 0))) {
        return null_mut::<Json>();
    }
    if (!draft && (cmd == NOTE_NORTH)) {
        let list: *mut Json = get(p, c"annotations".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while (i < count(list)) {
                if is(
                    at(list, i),
                    c"kind".as_ptr().cast_mut(),
                    c"north".as_ptr().cast_mut(),
                ) {
                    o = at(list, i);
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    if (((cmd == NOTE_CLOUD) && (count(pts) < 3)) || ((cmd == ARROW) && (count(pts) < 2))) {
        return null_mut::<Json>();
    }
    if draft {
        o = node(OBJECT);
        setstr(o, c"id".as_ptr().cast_mut(), c"preview".as_ptr().cast_mut());
        setstr(o, c"levelId".as_ptr().cast_mut(), level_id());
    } else if (o).is_null() {
        o = create(p, c"annotations".as_ptr().cast_mut(), level_id());
    }
    setstr(o, c"kind".as_ptr().cast_mut(), kind);
    if ((cmd == NOTE_CLOUD) || (cmd == ARROW)) {
        put(o, c"pts".as_ptr().cast_mut(), copy(pts));
        if (cmd == NOTE_CLOUD) {
            setnum(
                o,
                c"arc".as_ptr().cast_mut(),
                number(cfg, c"cloudArc".as_ptr().cast_mut(), 15.0f64),
            );
        } else {
            setstr(
                o,
                c"head".as_ptr().cast_mut(),
                use_(
                    text(cfg, c"arrow".as_ptr().cast_mut()),
                    c"arrow".as_ptr().cast_mut(),
                ),
            );
            setnum(
                o,
                c"size".as_ptr().cast_mut(),
                fmax(6.0f64, (size * 1.4f64)),
            );
        }
        return o;
    }
    setpt(o, c"at".as_ptr().cast_mut(), a);
    setnum(o, c"size".as_ptr().cast_mut(), size);
    if (cmd == NOTE_NORTH) {
        setnum(
            o,
            c"size".as_ptr().cast_mut(),
            number(cfg, c"northSize".as_ptr().cast_mut(), 48.0f64),
        );
        setstr(
            o,
            c"style".as_ptr().cast_mut(),
            use_(
                text(cfg, c"northStyle".as_ptr().cast_mut()),
                c"classic".as_ptr().cast_mut(),
            ),
        );
        if ((dist(a, b) * fmax(0.05f64, tool_zoom())) > 6.0f64) {
            let step: f64 =
                ((if (((app().drag_shift.get() as i32) != 0) || ((keydown(16) as i32) != 0)) {
                    1
                } else {
                    5
                }) as f64);
            let angle: f64 =
                ((atan2(((b).x - (a).x), ((a).y - (b).y)) * 180.0f64) / 3.141592653589793f64);
            setnum(
                (if ((draft as i32) != 0) {
                    o
                } else {
                    settings(p)
                }),
                (if ((draft as i32) != 0) {
                    c"_north".as_ptr().cast_mut()
                } else {
                    c"northAngle".as_ptr().cast_mut()
                }),
                fmod(
                    (360.0f64 + (floor(((angle / step) + 0.5f64)) * step)),
                    360.0f64,
                ),
            );
        }
    } else if ((cmd == NOTE_MARK) || (cmd == NOTE_POINT)) {
        setstr(
            o,
            c"style".as_ptr().cast_mut(),
            (if (cmd == NOTE_POINT) {
                c"point".as_ptr().cast_mut()
            } else {
                use_(
                    text(cfg, c"markerStyle".as_ptr().cast_mut()),
                    c"point".as_ptr().cast_mut(),
                )
            }),
        );
        setnum(
            o,
            c"size".as_ptr().cast_mut(),
            ((if (cmd == NOTE_POINT) { 8 } else { 12 }) as f64),
        );
    } else if (cmd == NOTE_LIST) {
        setstr(
            o,
            c"title".as_ptr().cast_mut(),
            c"Notes".as_ptr().cast_mut(),
        );
    } else if (((cmd == NOTE_CALLOUT) || (cmd == NOTE_FLAG)) || (cmd == NOTE_LABEL)) {
        setpt(o, c"at".as_ptr().cast_mut(), b);
        setpt(o, c"tip".as_ptr().cast_mut(), a);
        if (cmd == NOTE_CALLOUT) {
            setstr(
                o,
                c"shape".as_ptr().cast_mut(),
                use_(
                    text(cfg, c"calloutShape".as_ptr().cast_mut()),
                    c"circle".as_ptr().cast_mut(),
                ),
            );
            setstr(
                o,
                c"arrow".as_ptr().cast_mut(),
                use_(
                    text(cfg, c"arrow".as_ptr().cast_mut()),
                    c"arrow".as_ptr().cast_mut(),
                ),
            );
        } else if (cmd == NOTE_FLAG) {
            setstr(o, c"type".as_ptr().cast_mut(), id(at(note_types(p), 0)));
        } else {
            let ref_: *mut Json = put(o, c"target".as_ptr().cast_mut(), node(OBJECT));
            setstr(
                ref_,
                c"type".as_ptr().cast_mut(),
                entity_type(
                    (if ((automatic_room(target) as i32) != 0) {
                        c"roomTags".as_ptr().cast_mut()
                    } else {
                        entity_group(p, target)
                    }),
                ),
            );
            setstr(ref_, c"id".as_ptr().cast_mut(), id(target));
            setstr(
                o,
                c"arrow".as_ptr().cast_mut(),
                use_(
                    text(cfg, c"arrow".as_ptr().cast_mut()),
                    c"arrow".as_ptr().cast_mut(),
                ),
            );
        }
    } else {
        setstr(o, c"style".as_ptr().cast_mut(), id(st));
        setstr(
            o,
            c"align".as_ptr().cast_mut(),
            use_(
                text(cfg, c"align".as_ptr().cast_mut()),
                c"left".as_ptr().cast_mut(),
            ),
        );
        setstr(o, c"text".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
        if (cmd == NOTE_RICH) {
            setbool(o, c"rich".as_ptr().cast_mut(), true);
            setnum(
                o,
                c"width".as_ptr().cast_mut(),
                (if (fabs(((a).x - (b).x)) > 2.0f64) {
                    fabs(((a).x - (b).x))
                } else {
                    number(cfg, c"richWidth".as_ptr().cast_mut(), 96.0f64)
                }),
            );
            setpt(
                o,
                c"at".as_ptr().cast_mut(),
                v(fmin((a).x, (b).x), fmin((a).y, (b).y)),
            );
        } else if ((cmd == NOTE_LEADER) && (count(pts) > 1)) {
            setbool(o, c"rich".as_ptr().cast_mut(), true);
            let tip: V = xy(at(pts, 0));
            let end: V = xy(at(pts, (count(pts) - 1)));
            setpt(
                o,
                c"at".as_ptr().cast_mut(),
                sub(end, v(0.0f64, (size * 0.6f64))),
            );
            setstr(
                o,
                c"align".as_ptr().cast_mut(),
                (if (fabs(((end).x - (tip).x)) < (0.3f64 * fabs(((end).y - (tip).y)))) {
                    c"center".as_ptr().cast_mut()
                } else {
                    (if ((end).x >= (tip).x) {
                        c"left".as_ptr().cast_mut()
                    } else {
                        c"right".as_ptr().cast_mut()
                    })
                }),
            );
            let path0: *mut Json = node(ARRAY);
            {
                let mut i: i32 = (count(pts) - 2);
                while (i >= 0) {
                    if (dist(xy(at(pts, i)), end) > 0.5f64) {
                        push(path0, copy(at(pts, i)));
                    }
                    i -= 1;
                }
            }
            if (count(path0) != 0) {
                let leader: *mut Json = push(
                    ensure(o, c"leaders".as_ptr().cast_mut(), ARRAY),
                    node(OBJECT),
                );
                put(leader, c"pts".as_ptr().cast_mut(), path0);
                setstr(
                    leader,
                    c"head".as_ptr().cast_mut(),
                    use_(
                        text(cfg, c"arrow".as_ptr().cast_mut()),
                        c"arrow".as_ptr().cast_mut(),
                    ),
                );
            } else {
                drop(path0);
            }
        }
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn new_annotation(
    cmd: i32,
    a: V,
    b: V,
    pts: *mut Json,
    target: *mut Json,
) -> *mut Json {
    return make_annotation(cmd, a, b, pts, target, false);
}

#[no_mangle]
pub unsafe extern "C" fn note_example(
    cmd: i32,
    a: V,
    b: V,
    pts: *mut Json,
    target: *mut Json,
) -> *mut Json {
    return make_annotation(cmd, a, b, pts, target, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn wrapped(text: &str, limit: usize, max_lines: usize) -> Vec<String> {
        let text = units(text);
        wrap_lines(&text, limit, max_lines, &|c| c == 32)
            .into_iter()
            .map(|(start, n)| String::from_utf16(&text[start..start + n]).unwrap())
            .collect()
    }

    fn scanned(
        src: &str,
        query: &str,
        replacement: Option<&str>,
        whole: bool,
        max: usize,
    ) -> FieldScan {
        let (src, query) = (units(src), units(query));
        let replacement = replacement.map(units);
        scan_field(
            &src,
            query.len(),
            replacement.as_deref(),
            whole,
            max,
            &mut |rest| find_units(rest, &query),
            &|c| c == 95 || u8::try_from(c).is_ok_and(|c| c.is_ascii_alphanumeric()),
        )
    }

    fn rewritten(scan: &FieldScan) -> Option<String> {
        scan.text.as_ref().map(|t| String::from_utf16(t).unwrap())
    }

    #[test]
    fn macro_names_follow_identifier_rules() {
        assert!(valid_macro_name(b"date.long"));
        assert!(valid_macro_name(b"_a1"));
        assert!(valid_macro_name(&[b'a'; 255]));
        for bad in [&b""[..], b"1st", b".x", b"a b", b"a%", &[b'a'; 256]] {
            assert!(!valid_macro_name(bad));
        }
    }

    #[test]
    fn macro_token_needs_a_name_and_a_closing_percent() {
        assert_eq!(macro_token(b"%date%rest"), Some(4));
        assert_eq!(macro_token(b"%date.long%"), Some(9));
        for bad in [&b"%%"[..], b"%date", b"%1a%", b"% a%", b"%"] {
            assert_eq!(macro_token(bad), None);
        }
        let mut long = vec![b'a'; 257];
        long[0] = b'%';
        long[256] = b'%';
        assert_eq!(macro_token(&long), Some(255));
        long.insert(1, b'a');
        assert_eq!(macro_token(&long), None);
    }

    #[test]
    fn expansion_stops_at_the_limit_on_a_character_boundary() {
        let text = "a\u{b0}b".as_bytes();
        assert_eq!(clip_utf8(text, 4), text);
        assert_eq!(clip_utf8(text, 3), "a\u{b0}".as_bytes());
        assert_eq!(clip_utf8(text, 2), b"a");
        assert_eq!(clip_utf8(text, 0), b"");
        let mut out = vec![b'x'; EXPAND_LIMIT - 1];
        append_text(&mut out, "\u{b0}".as_bytes());
        assert_eq!(out.len(), EXPAND_LIMIT - 1);
        append_text(&mut out, b"ab");
        assert_eq!(out.len(), EXPAND_LIMIT);
        assert_eq!(out.last(), Some(&b'a'));
        append_text(&mut out, b"c");
        assert_eq!(out.len(), EXPAND_LIMIT);
    }

    #[test]
    fn hard_breaks_split_lines() {
        assert_eq!(
            wrapped("one\r\ntwo\n\nthree\r", 0, 99),
            ["one", "two", "", "three", ""]
        );
        assert_eq!(wrapped("", 0, 99), [""]);
        assert_eq!(wrapped("a\nb\nc\nd", 0, 2), ["a", "b"]);
    }

    #[test]
    fn long_lines_wrap_at_spaces_or_mid_word() {
        assert_eq!(
            wrapped("alpha beta gamma", 8, 99),
            ["alpha", "beta", "gamma"]
        );
        assert_eq!(wrapped("alpha   beta", 6, 99), ["alpha", "beta"]);
        assert_eq!(wrapped("abcdefghij", 4, 99), ["abcd", "efgh", "ij"]);
        assert_eq!(wrapped("abcdefghij", 4, 2), ["abcd", "efgh"]);
    }

    #[test]
    fn wrapping_keeps_surrogate_pairs_whole() {
        assert_eq!(wrapped("ab\u{1F600}cd", 3, 99), ["ab", "\u{1F600}c", "d"]);
        assert_eq!(wrapped("\u{1F600}x", 1, 99), ["\u{1F600}", "x"]);
    }

    #[test]
    fn matches_are_counted_and_replaced() {
        let found = scanned("cat concat cat", "cat", None, false, 100);
        assert_eq!(
            (found.hits, found.failed, rewritten(&found)),
            (3, false, None)
        );
        let all = scanned("cat concat cat", "cat", Some("lion"), false, 100);
        assert_eq!(all.hits, 3);
        assert_eq!(rewritten(&all).as_deref(), Some("lion conlion lion"));
        let whole = scanned("cat concat cat_ cat", "cat", Some(""), true, 100);
        assert_eq!(whole.hits, 2);
        assert_eq!(rewritten(&whole).as_deref(), Some(" concat cat_ "));
        let none = scanned("dog", "cat", Some("lion"), false, 100);
        assert_eq!((none.hits, none.failed, rewritten(&none)), (0, false, None));
    }

    #[test]
    fn replacements_over_the_limit_fail() {
        let fits = scanned("aXa", "X", Some("YYY"), false, 5);
        assert_eq!(rewritten(&fits).as_deref(), Some("aYYYa"));
        let tail = scanned("aXa", "X", Some("YYYY"), false, 5);
        assert_eq!((tail.hits, tail.failed, rewritten(&tail)), (1, true, None));
        let early = scanned("aXaXa", "X", Some("YYYY"), false, 4);
        assert_eq!(
            (early.hits, early.failed, rewritten(&early)),
            (1, true, None)
        );
    }

    #[test]
    fn plain_searches_compare_exactly() {
        assert_eq!(find_units(&units("abcabc"), &units("ca")), Some(2));
        assert_eq!(find_units(&units("abc"), &units("C")), None);
        assert_eq!(find_units(&units("ab"), &units("abc")), None);
        assert_eq!(find_units(&units("abc"), &[]), None);
        assert_eq!(macro_reference(b"date"), b"%date%");
        assert!(contains_bytes(b"at %date% here", b"%date%"));
        assert!(!contains_bytes(b"at %dates% here", b"%date%"));
        assert!(searched_object_group(b"walls"));
        assert!(!searched_object_group(b"layerLocks"));
    }

    #[test]
    fn free_numbers_skip_the_used_ones() {
        let used = [false, true, true, false, false];
        let mut current = 1;
        assert_eq!(next_free_number(&used, &mut current, 3), 3);
        assert_eq!(next_free_number(&used, &mut current, 3), 4);
        assert_eq!(next_free_number(&used, &mut current, 3), 5);
    }

    #[test]
    fn schedule_filters_floors_preserves_ties_and_expands_separate_notes() {
        let src = br#"{
            "filter":{"levelId":"up","type":"detail"},
            "annotations":[
                {"kind":"note","id":"d","num":4,"text":"First","levelId":"up","type":"detail"},
                {"kind":"note","id":"a","text":"Auto","levelId":"up","type":"detail"},
                {"kind":"note","id":"b","num":4,"text":"B","levelId":"up","type":"detail"},
                {"kind":"note","id":"c","num":3,"text":"Lower","levelId":"down","type":"detail"},
                {"kind":"note","id":"e","text":"Other","levelId":"up","type":"other"}
            ]
        }"#;
        // SAFETY: both trees are private to this test and freed after their last use.
        unsafe {
            let plan = parse(src.as_ptr().cast_mut().cast(), src.len());
            let rows = note_rows(plan, get(plan, c"filter".as_ptr().cast_mut()), null_mut());
            let list = PlanRef::from_raw(rows);
            assert_eq!(list.count(), 3);
            assert_eq!(list.at(0).num(c"num"), 1.0);
            assert_eq!(list.at(0).text(c"text"), c"Auto");
            assert_eq!(list.at(1).text(c"text"), c"First");
            assert_eq!(list.at(2).text(c"text"), c"B");
            crate::drop(rows);
            crate::drop(plan);
        }
    }
}
