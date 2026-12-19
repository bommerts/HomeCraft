use crate::*;
use core::ffi::CStr;
use std::ffi::CString;

// Workers may use their own render snapshot. Queries from any other
// thread must not touch the editor, even when no custom styles exist.
fn annotation_catalog() -> *mut Json {
    if rendering_copy() || editor_available() {
        scene_library().data
    } else {
        null_mut()
    }
}

fn note_choices<'a>(
    lib: PlanRef<'a>,
    plan: PlanRef<'a>,
    key: &CStr,
    builtin: &CStr,
) -> PlanRef<'a> {
    let local = plan.settings().field(key);
    if local.count() != 0 {
        local
    } else {
        lib.property(builtin)
    }
}
pub(crate) fn text_styles<'a>(lib: PlanRef<'a>, plan: PlanRef<'a>) -> PlanRef<'a> {
    note_choices(lib, plan, c"textStyles", c"annotation.styles")
}
pub(crate) fn note_choices_for<'a>(lib: PlanRef<'a>, plan: PlanRef<'a>) -> PlanRef<'a> {
    note_choices(lib, plan, c"noteTypes", c"annotation.notes")
}
pub(crate) fn text_style<'a>(
    lib: PlanRef<'a>,
    plan: PlanRef<'a>,
    note: PlanRef<'_>,
) -> PlanRef<'a> {
    let styles = text_styles(lib, plan);
    let name = [
        note.text(c"style"),
        plan.settings().field(c"textDefaults").text(c"style"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or(c"default");
    let style = styles.find_id(name);
    if style.is_null() {
        styles.at(0)
    } else {
        style
    }
}
pub(crate) fn annotation_layer<'a>(lib: PlanRef<'a>, note: PlanRef<'a>) -> &'a CStr {
    let layer = note.text(c"layer");
    if !layer.is_empty() {
        return layer;
    }
    let name = lib.property(c"annotation.layers").text(note.text(c"kind"));
    if !name.is_empty() {
        name
    } else {
        c"text"
    }
}

/// # Safety
/// The drawing and active library outlive the returned list.
#[no_mangle]
pub unsafe extern "C" fn note_styles(p: *mut Json) -> *mut Json {
    unsafe {
        text_styles(
            PlanRef::from_raw(annotation_catalog()),
            PlanRef::from_raw(p),
        )
    }
    .as_ptr()
    .cast_mut()
}

/// # Safety
/// The drawing and active library outlive the returned list.
#[no_mangle]
pub unsafe extern "C" fn note_types(p: *mut Json) -> *mut Json {
    unsafe {
        note_choices_for(
            PlanRef::from_raw(annotation_catalog()),
            PlanRef::from_raw(p),
        )
    }
    .as_ptr()
    .cast_mut()
}

/// # Safety
/// The note is readable and the plan and library own the returned style.
#[no_mangle]
pub unsafe extern "C" fn note_style(p: *mut Json, o: *mut Json) -> *mut Json {
    unsafe {
        text_style(
            PlanRef::from_raw(annotation_catalog()),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    }
    .as_ptr()
    .cast_mut()
}

/// # Safety
/// The note and active catalog must outlive the returned text.
#[no_mangle]
pub unsafe extern "C" fn note_layer(o: *mut Json) -> *mut i8 {
    unsafe {
        annotation_layer(
            PlanRef::from_raw(annotation_catalog()),
            PlanRef::from_raw(o),
        )
    }
    .as_ptr()
    .cast_mut()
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

pub(crate) fn annotation_numbers(plan: PlanRef<'_>) -> json::Owned {
    let mut result = json::Owned::empty_object();
    assign_numbers(plan.field(c"annotations"), result.edit());
    result
}

/// # Safety
/// The plan is readable. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn note_numbers(p: *mut Json) -> *mut Json {
    annotation_numbers(unsafe { PlanRef::from_raw(p) }).into_raw()
}

fn scheduled_note(o: PlanRef<'_>, schedule: PlanRef<'_>) -> bool {
    let level = schedule.text(c"levelId");
    let kind = schedule.text(c"type");
    o.is(c"kind", c"note")
        && (schedule.flag(c"allFloors") || level.is_empty() || o.is(c"levelId", level))
        && (kind.is_empty() || kind == c"all" || o.is(c"type", kind))
}

/// # Safety
/// All input nodes must be null or readable. The caller owns the rows.
#[no_mangle]
pub unsafe extern "C" fn note_rows(
    p: *mut Json,
    schedule: *mut Json,
    numbers: *mut Json,
) -> *mut Json {
    unsafe {
        annotation_rows(
            PlanRef::from_raw(p),
            PlanRef::from_raw(schedule),
            PlanRef::from_raw(numbers),
        )
    }
    .into_raw()
}

pub(crate) fn annotation_rows(
    plan: PlanRef<'_>,
    schedule: PlanRef<'_>,
    numbers: PlanRef<'_>,
) -> json::Owned {
    let own = numbers.is_null().then(|| annotation_numbers(plan));
    let numbers = own.as_ref().map_or(numbers, |values| values.view());
    let list = plan.field(c"annotations");
    let mut rows = json::Owned::empty_array();
    let mut result = rows.edit();
    let mut budget = 32usize * 1024 * 1024;
    let mut out = Expansion {
        text: Vec::new(),
        tokens: 0,
        macros: plan.settings().field(c"textMacros"),
    };
    for (i, o) in list.children().enumerate() {
        if !scheduled_note(o, schedule) {
            continue;
        }
        out.text.clear();
        out.tokens = 0;
        expand_part(
            &mut out,
            plan,
            o.text(c"levelId"),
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
    rows
}

fn macro_char(c: u8, first: bool) -> bool {
    c == b'_' || c.is_ascii_alphabetic() || (!first && (c.is_ascii_digit() || c == b'.'))
}

pub(crate) fn valid_macro_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.iter().enumerate().all(|(i, &c)| macro_char(c, i == 0))
}

/// # Safety
/// A non-null name must be a readable, terminated string.
#[no_mangle]
pub unsafe extern "C" fn valid_macro(name: *mut i8) -> bool {
    !name.is_null() && valid_macro_name(unsafe { CStr::from_ptr(name) }.to_bytes())
}

/// Windows formats dates and times in the user's locale. Its output
/// buffer is local and fully initialized even if formatting fails.
fn clock_label(name: &[u8]) -> Option<String> {
    let mut units = [0u16; 1024];
    let size = units.len() as i32;
    // SAFETY: null locale and time select the user's current values.
    // Format strings are static and the capacity is in UTF-16 units.
    let written = unsafe {
        match name {
            b"time" => GetTimeFormatEx(
                null_mut(),
                2,
                null_mut(),
                null_mut(),
                units.as_mut_ptr(),
                size,
            ),
            b"date.short" => GetDateFormatEx(
                null_mut(),
                0,
                null_mut(),
                wide_ptr!("M/d/yy"),
                units.as_mut_ptr(),
                size,
                null_mut(),
            ),
            b"date" | b"date.long" => GetDateFormatEx(
                null_mut(),
                if name == b"date.long" { 2 } else { 1 },
                null_mut(),
                null_mut(),
                units.as_mut_ptr(),
                size,
                null_mut(),
            ),
            _ => return None,
        }
    };
    Some(if written > 0 {
        String::from_utf16_lossy(wide_content(&units))
    } else {
        String::new()
    })
}

fn builtin_macro(out: &mut Vec<u8>, plan: PlanRef<'_>, level: &CStr, name: &[u8]) -> bool {
    let symbol = match name {
        b"degree" => Some(c"\xc2\xb0"),
        b"plus_minus" => Some(c"\xc2\xb1"),
        b"diameter" => Some(c"\xe2\x8c\x80"),
        b"centerline" => Some(c"\xe2\x84\x84"),
        b"squared" => Some(c"\xc2\xb2"),
        _ => None,
    };
    if let Some(symbol) = symbol {
        append_text(out, symbol.to_bytes());
    } else if name == b"floor_name" {
        append_text(
            out,
            plan.field(c"levels")
                .find_id(level)
                .text(c"name")
                .to_bytes(),
        );
    } else if name == b"file" {
        if editor_available() && !rendering_copy() {
            let path = DrawingPath::current(&app());
            let leaf = path.units().rsplit(|&c| c == 92).next().unwrap_or_default();
            let file = String::from_utf16_lossy(leaf);
            if file.len() < 4096 {
                append_text(out, file.as_bytes());
            }
        }
    } else if let Some(text) = clock_label(name) {
        append_text(out, text.as_bytes());
    } else {
        return false;
    }
    true
}

/// Most bytes one expanded note may hold.
const EXPAND_LIMIT: usize = 4 * NOTE_MAX_TEXT as usize;
/// Most macro references one expansion resolves; the rest is copied as typed.
const EXPAND_TOKENS: i32 = 4096;

struct Expansion<'a> {
    text: Vec<u8>,
    tokens: i32,
    macros: PlanRef<'a>,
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

fn expand_part(out: &mut Expansion<'_>, plan: PlanRef<'_>, level: &CStr, mut s: &[u8], depth: i32) {
    let macros = out.macros;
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
        let name = &token[1..=n];
        if let Some(custom) = macros
            .children()
            .find(|m| m.text(c"name").to_bytes() == name)
        {
            let value = custom.text(c"value").to_bytes();
            if depth < 4 {
                expand_part(out, plan, level, value, depth + 1);
            } else {
                append_text(&mut out.text, value);
            }
        } else if !builtin_macro(&mut out.text, plan, level, name) {
            append_text(&mut out.text, &token[..n + 2]);
        }
        s = &token[n + 2..];
    }
}

pub(crate) fn expanded_with(
    plan: PlanRef<'_>,
    level: &CStr,
    source: &CStr,
    macros: PlanRef<'_>,
) -> CString {
    let mut out = Expansion {
        text: Vec::new(),
        tokens: 0,
        macros,
    };
    expand_part(&mut out, plan, level, source.to_bytes(), 0);
    CString::new(out.text).unwrap_or_default()
}

pub(crate) fn expanded_text(plan: PlanRef<'_>, level: &CStr, source: &CStr) -> CString {
    expanded_with(plan, level, source, plan.settings().field(c"textMacros"))
}

/// # Safety
/// The nodes are readable. Strings are null or terminated. The caller
/// owns a fresh CRT copy of the expansion.
#[no_mangle]
pub unsafe extern "C" fn expand_with_macros(
    p: *mut Json,
    level: *mut i8,
    s: *mut i8,
    macros: *mut Json,
) -> *mut i8 {
    let level = if level.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(level) }
    };
    let source = if s.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(s) }
    };
    let text = unsafe {
        expanded_with(
            PlanRef::from_raw(p),
            level,
            source,
            PlanRef::from_raw(macros),
        )
    };
    json::crt_copy(text.to_bytes_with_nul()).cast()
}

/// # Safety
/// Same contract as expand_with_macros. The plan supplies its own macros.
#[no_mangle]
pub unsafe extern "C" fn expand_text(p: *mut Json, level: *mut i8, s: *mut i8) -> *mut i8 {
    let macros = unsafe { PlanRef::from_raw(p) }
        .settings()
        .field(c"textMacros");
    unsafe { expand_with_macros(p, level, s, macros.as_ptr().cast_mut()) }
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

pub(crate) fn linked_item<'a>(plan: PlanRef<'a>, note: PlanRef<'_>) -> PlanRef<'a> {
    let target = note.field(c"target");
    let kind = target.text(c"type");
    for group in LABEL_SETS {
        if !kind.is_empty()
            && kind != type_for_group(group)
            && kind != group
            && !(group == c"mepRuns" && kind == c"mepRun")
        {
            continue;
        }
        let item = plan.field(group).find_id(target.id());
        if !item.is_null() {
            return item;
        }
    }
    PlanRef::empty()
}

/// # Safety
/// The inputs are readable. The returned target belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn label_target(p: *mut Json, o: *mut Json) -> *mut Json {
    unsafe { linked_item(PlanRef::from_raw(p), PlanRef::from_raw(o)) }
        .as_ptr()
        .cast_mut()
}

pub(crate) fn linked_tip(plan: PlanRef<'_>, note: PlanRef<'_>, faces: Option<FaceView<'_>>) -> V {
    let item = linked_item(plan, note);
    let wall = plan.field(c"walls").find_id(item.text(c"wallId"));
    if !wall.is_null() {
        return wall.along(item.num(c"offset"));
    }
    if !item.field(c"a").is_null() && !item.field(c"b").is_null() {
        return mul(add(item.point(c"a"), item.point(c"b")), 0.5);
    }
    if !item.field(c"x").is_null() && !item.field(c"y").is_null() {
        return item.xy();
    }
    if !item.field(c"at").is_null() {
        if let Some(room) =
            faces.and_then(|f| f.rooms().iter().find(|r| r.tag == item.as_ptr().cast_mut()))
        {
            return room.label;
        }
        return item.point(c"at");
    }
    note.point(c"tip")
}

/// # Safety
/// The plan and note are readable. The editor's active face cache may
/// be consulted only on its own thread, while the drawing stays live.
#[no_mangle]
pub unsafe extern "C" fn label_tip(p: *mut Json, o: *mut Json) -> V {
    let faces = if editor_available() && !rendering_copy() && app().doc.get().plan == p {
        Some(unsafe { FaceView::from_raw(app().faces.as_ptr()) })
    } else {
        None
    };
    unsafe { linked_tip(PlanRef::from_raw(p), PlanRef::from_raw(o), faces) }
}

pub(crate) fn note_content(lib: PlanRef<'_>, plan: PlanRef<'_>, note: PlanRef<'_>) -> CString {
    let mut source = note.text(c"text");
    let dimensions;
    if source.is_empty() && note.is(c"kind", c"label") {
        let item = linked_item(plan, note);
        let kind = note.field(c"target").text(c"type");
        source = match kind.to_bytes() {
            b"opening" if !item.is_null() => {
                let inches = |key: &CStr| clamp(round(item.num(key)), 0., 100000.) as i32;
                let (w, h) = (inches(c"width"), inches(c"height"));
                dimensions = CString::new(format!("{}{}{}{}", w / 12, w % 12, h / 12, h % 12))
                    .unwrap_or_default();
                &dimensions
            }
            b"object" if !item.is_null() => [
                item.text(c"label"),
                catalog_definition(lib, item).text(c"name"),
            ]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or(c"Object"),
            b"room" if !item.is_null() => RoomProfiles::new(lib, lib, plan).room_name(item),
            _ => {
                let name = item.text(c"name");
                if !name.is_empty() {
                    name
                } else if !item.is_null() && kind == c"wall" {
                    c"Wall"
                } else {
                    kind
                }
            }
        };
    }
    expanded_text(plan, note.text(c"levelId"), source)
}

/// # Safety
/// The plan, note and active catalog are readable. The returned string
/// belongs to the caller and may be released with free.
#[no_mangle]
pub unsafe extern "C" fn note_text(p: *mut Json, o: *mut Json) -> *mut i8 {
    let text = unsafe {
        note_content(
            PlanRef::from_raw(annotation_catalog()),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    };
    json::crt_copy(text.to_bytes_with_nul()).cast()
}

/// Notes exceeding the editor limit are discarded as a whole.
fn wide_note(text: &CStr) -> Vec<u16> {
    let limit = 4 * NOTE_MAX_TEXT as usize;
    let units: Vec<u16> = windows_units(text).take(limit + 1).collect();
    if units.len() > limit {
        Vec::new()
    } else {
        units
    }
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

/// The text owns its UTF-16 units. Only the colors borrow the note or
/// the style in the catalog. Line breaks are offsets, never self-pointers.
pub(crate) struct NoteLayout<'a> {
    pub(crate) at: V,
    pub(crate) size: f64,
    pub(crate) angle: f64,
    pub(crate) left: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) underline: bool,
    pub(crate) ink: &'a CStr,
    pub(crate) fill: &'a CStr,
    pub(crate) align: u32,
    text: Vec<u16>,
    spans: Vec<(usize, usize)>,
}

fn leader_at(at: V, angle: f64, left: f64, width: f64, size: f64, toward: V) -> V {
    let edge = |x| add(at, rotate(v(x, size * 0.6), angle));
    let a = edge(left - size * 0.3);
    let b = edge(left + width + size * 0.3);
    if dist(a, toward) <= dist(b, toward) {
        a
    } else {
        b
    }
}

impl<'a> NoteLayout<'a> {
    pub(crate) fn new(lib: PlanRef<'a>, plan: PlanRef<'a>, note: PlanRef<'a>) -> Self {
        let style = text_style(lib, plan, note);
        let size = clamp(
            note.number(c"size", style.number(c"size", 6.)),
            0.01,
            10000.,
        );
        let enabled = |key: &CStr| note.option(key, style.flag(key));
        let color = |key: &CStr| {
            if note.field(key).is_null() {
                style.text(key)
            } else {
                note.text(key)
            }
        };
        let bold = enabled(c"bold");
        let mut width = if note.flag(c"rich") {
            fmax(0., note.num(c"width"))
        } else {
            0.
        };
        let limit = if width > 0. {
            clamp(
                floor(width / (0.6 * size)),
                1.,
                f64::from(4 * NOTE_MAX_TEXT),
            ) as usize
        } else {
            0
        };
        let text = wide_note(&note_content(lib, plan, note));
        let spans = wrap_lines(&text, limit, NOTE_MAX_LINES as usize, &wide_space);
        if limit == 0 {
            for &(_, n) in &spans {
                width = fmax(
                    width,
                    n.max(1) as f64 * size * 0.6 * if bold { 1.05 } else { 1. },
                );
            }
        }
        let (left, align) = match note.text(c"align").to_bytes() {
            b"center" => (-width * 0.5, 6),
            b"right" => (-width, 2),
            _ => (0., 0),
        };
        Self {
            at: note.point(c"at"),
            size,
            angle: note.num(c"angle"),
            width,
            left,
            height: spans.len() as f64 * size * 1.2,
            bold,
            italic: enabled(c"italic"),
            underline: enabled(c"underline"),
            ink: color(c"color"),
            fill: color(c"fill"),
            align,
            text,
            spans,
        }
    }

    pub(crate) fn lines(&self) -> impl ExactSizeIterator<Item = &[u16]> {
        self.spans
            .iter()
            .map(|&(start, n)| &self.text[start..start + n])
    }

    pub(crate) fn location(&self, x: f64, y: f64) -> V {
        add(self.at, rotate(v(x, y), self.angle))
    }
    pub(crate) fn corners(&self) -> [V; 4] {
        let right = self.left + self.width;
        [
            self.location(self.left, 0.),
            self.location(right, 0.),
            self.location(right, self.height),
            self.location(self.left, self.height),
        ]
    }
    pub(crate) fn leader(&self, toward: V) -> V {
        leader_at(
            self.at, self.angle, self.left, self.width, self.size, toward,
        )
    }

    fn into_native(self) -> NoteBox {
        let mut content = Vec::with_capacity(self.text.len() + self.spans.len());
        let mut offsets = Vec::with_capacity(self.spans.len());
        for line in self.lines() {
            offsets.push(content.len());
            content.extend_from_slice(line);
            content.push(0);
        }
        let content = json::crt_copy(&content);
        // Every offset is followed by at least its line terminator. The
        // receiving owner frees the backing allocation and the table together.
        let pointers: Vec<_> = offsets
            .into_iter()
            .map(|offset| content.wrapping_add(offset))
            .collect();
        NoteBox {
            content,
            lines: json::crt_copy(&pointers),
            n: pointers.len() as i32,
            at: self.at,
            size: self.size,
            width: self.width,
            height: self.height,
            left: self.left,
            angle: self.angle,
            bold: self.bold,
            italic: self.italic,
            underline: self.underline,
            ink: self.ink.as_ptr().cast_mut(),
            fill: self.fill.as_ptr().cast_mut(),
        }
    }
}

/// # Safety
/// The drawing, note and active catalog own the borrowed color names.
/// The caller owns the two arrays until free_note_box.
#[no_mangle]
pub unsafe extern "C" fn note_box(p: *mut Json, o: *mut Json) -> NoteBox {
    unsafe {
        NoteLayout::new(
            PlanRef::from_raw(annotation_catalog()),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    }
    .into_native()
}

/// # Safety
/// Supply a null or exclusively owned, unreleased box from note_box.
#[no_mangle]
pub unsafe extern "C" fn free_note_box(b: *mut NoteBox) {
    let Some(b) = (unsafe { b.as_mut() }) else {
        return;
    };
    let owned = std::mem::take(b);
    unsafe {
        free(owned.content.cast());
        free(owned.lines.cast());
    }
}

/// # Safety
/// The box must be readable. No line pointers are followed.
#[no_mangle]
pub unsafe extern "C" fn note_location(b: *mut NoteBox, x: f64, y: f64) -> V {
    let b = unsafe { &*b };
    add(b.at, rotate(v(x, y), b.angle))
}

/// # Safety
/// The box must be readable. No line pointers are followed.
#[no_mangle]
pub unsafe extern "C" fn note_leader(b: *mut NoteBox, toward: V) -> V {
    let b = unsafe { &*b };
    leader_at(b.at, b.angle, b.left, b.width, b.size, toward)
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
    let src = wide_note(CStr::from_ptr(original));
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
pub(crate) fn macro_reference(name: &[u8]) -> Vec<u8> {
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
    let (old, new) = (
        CStr::from_ptr(old_name).to_bytes(),
        CStr::from_ptr(new_name).to_bytes(),
    );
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
            if contains_bytes(CStr::from_ptr(text(o, key)).to_bytes(), &from) {
                replace_field(&mut f, o, key);
            }
        }
    }
    let value: *mut i8 = c"value".as_ptr().cast_mut();
    for i in 0..count(macros) {
        if contains_bytes(CStr::from_ptr(text(at(macros, i), value)).to_bytes(), &from) {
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
    let query = PlanRef::from_raw(params);
    let find = query.text(c"find");
    if find.is_empty() {
        return 0;
    }
    let repl = query.text(c"repl");
    let mut f = NoteSearch::new(wide_note(find), wide_note(repl));
    f.match_case = flag(params, c"matchCase".as_ptr().cast_mut());
    f.whole = flag(params, c"whole".as_ptr().cast_mut());
    f.replace = replace;
    f.results = results;
    if f.query.is_empty() {
        return 0;
    }
    if replace && f.replacement.is_empty() && !repl.is_empty() {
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
        let group_name = CStr::from_ptr(group).to_bytes();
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

    #[test]
    fn macro_expansion_limits_cycles_and_total_substitutions() {
        let plan = json::Owned::from_bytes(
            br#"{"settings":{"textMacros":[
            {"name":"loop","value":"a%loop%"},
            {"name":"x","value":"Q"}]}}"#,
        )
        .unwrap();
        assert_eq!(
            expanded_text(plan.view(), c"", c"%loop%").as_c_str(),
            c"aaaaa%loop%"
        );
        let count = EXPAND_TOKENS as usize;
        let many = CString::new("%x%".repeat(count + 3)).unwrap();
        let output = expanded_text(plan.view(), c"", &many);
        assert_eq!(
            output.as_bytes(),
            format!("{}%x%%x%%x%", "Q".repeat(count)).as_bytes()
        );
    }

    #[test]
    fn linked_caption_survives_the_target_and_value_edits() {
        let mut plan = json::Owned::from_bytes(
            br#"{"openings":[{"id":"o","width":36,"height":80}],
            "note":{"kind":"label","target":{"id":"o","type":"opening"}}}"#,
        )
        .unwrap();
        let p = plan.view();
        let note = p.field(c"note");
        let label = note_content(PlanRef::empty(), p, note);
        plan.edit()
            .field(c"openings")
            .at(0)
            .set_number(c"width", 48.);
        let p = plan.view();
        assert_eq!(
            note_content(PlanRef::empty(), p, p.field(c"note")).as_c_str(),
            c"4068"
        );
        std::mem::drop(plan);
        assert_eq!(label.as_c_str(), c"3068");
    }

    #[test]
    fn note_layout_keeps_pairs_empty_lines_and_alignment_when_moved() {
        let mut note = json::Owned::from_bytes(
            br#"{"rich":true,"width":3,"size":5,"align":"right","at":{"x":20,"y":10}}"#,
        )
        .unwrap();
        note.edit().set_text(c"text", c"A😀B\r\n");
        let layout = NoteLayout::new(PlanRef::empty(), PlanRef::empty(), note.view());
        let moved = Box::new(layout);
        assert_eq!(
            moved
                .lines()
                .map(|s| String::from_utf16(s).unwrap())
                .collect::<Vec<_>>(),
            ["A", "😀", "B", ""]
        );
        assert_eq!(moved.align, 2);
        let corners = moved.corners();
        assert_eq!((corners[0].x, corners[0].y), (17., 10.));
        assert_eq!((corners[2].x, corners[2].y), (20., 34.));
        assert_eq!(moved.leader(v(100., 20.)).x, 21.5);
    }

    #[test]
    fn native_note_owns_line_buffers_and_release_clears_the_handle() {
        let note = json::Owned::from_bytes(br#"{"text":"A\n\nB"}"#).unwrap();
        let mut b = NoteLayout::new(PlanRef::empty(), PlanRef::empty(), note.view()).into_native();
        assert_eq!(b.n, 3);
        // SAFETY: this adapter allocated three line pointers into its own
        // content buffer. The array borrow ends before release.
        unsafe {
            let lines = std::slice::from_raw_parts(b.lines, 3);
            assert_eq!(lines, [b.content, b.content.add(2), b.content.add(3)]);
            assert_eq!(std::slice::from_raw_parts(b.content, 5), [65, 0, 0, 66, 0]);
            free_note_box(&raw mut b);
            assert!(b.content.is_null() && b.lines.is_null() && b.n == 0);
            free_note_box(&raw mut b);
        }
    }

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
