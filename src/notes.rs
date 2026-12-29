use crate::*;
use core::ffi::CStr;
use std::ffi::CString;
use std::rc::Rc;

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
    let mut out = Expansion::new(plan.settings().field(c"textMacros"), PlanRef::empty());
    for (i, o) in list.children().enumerate() {
        if !scheduled_note(o, schedule) {
            continue;
        }
        out.text.clear();
        out.tokens = 0;
        out.note = o;
        out.live = out.live.as_ref().map(|live| live.renewed());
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
    /// The text being shown. Live macros describe the object it points to.
    note: PlanRef<'a>,
    /// An object chosen by the live macro around this text.
    bound: PlanRef<'a>,
    /// Limits and lookups shared by all live macros in one text.
    live: Option<Rc<smart_macros::Session>>,
}

impl<'a> Expansion<'a> {
    fn new(macros: PlanRef<'a>, note: PlanRef<'a>) -> Self {
        Self {
            text: Vec::new(),
            tokens: 0,
            macros,
            note,
            bound: PlanRef::empty(),
            live: None,
        }
    }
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
pub(crate) fn macro_token(s: &[u8]) -> Option<usize> {
    let mut end = 1;
    while end <= 255 && s.get(end).is_some_and(|&c| macro_char(c, end == 1)) {
        end += 1;
    }
    (end != 1 && s.get(end) == Some(&b'%')).then_some(end - 1)
}

/// Text of a custom macro on particular floors, stored in its own row and
/// keyed by floor ID. Renaming or copying the macro carries it along.
pub(crate) const FLOOR_TEXT: &CStr = c"floorText";

/// The literal text that replaces a macro's default value on one floor.
pub(crate) fn floor_text<'a>(custom: PlanRef<'a>, level: &CStr) -> Option<&'a CStr> {
    if level.is_empty() {
        return None;
    }
    let text = custom.field(FLOOR_TEXT).text(level);
    (!text.is_empty()).then_some(text)
}

/// Whether text contains a complete `%name%` reference, known or not.
pub(crate) fn has_macro_token(text: &[u8]) -> bool {
    text.iter()
        .enumerate()
        .any(|(i, &c)| c == b'%' && macro_token(&text[i..]).is_some())
}

// Imported measurement expressions read named project values in inches.
// Missing or invalid inputs leave their token visible for review.
fn measurement(macros: PlanRef, level: &CStr, name: &[u8]) -> Option<String> {
    let name = std::str::from_utf8(name.strip_prefix(b"hc.")?).ok()?;
    let value = |field: &str| {
        let row = macros
            .children()
            .find(|m| m.text(c"name").to_bytes() == field.as_bytes())?;
        let raw = floor_text(row, level)
            .unwrap_or(row.text(c"value"))
            .to_bytes();
        let n = std::str::from_utf8(raw)
            .ok()?
            .trim()
            .trim_end_matches('"')
            .parse::<f64>()
            .ok()?;
        (n.is_finite() && n.abs() <= 100000000.).then_some(n)
    };
    if name == "room_volume" {
        let height = value("ceiling_elevation")? - value("floor_elevation")?;
        let area = value("internal_area")?;
        return (area >= 0. && height >= 0.).then(|| format!("{:.2}", area * height / 12.));
    }
    let (mode, field) = name.split_once('.')?;
    let n = value(field)?;
    if n < 0. {
        return None;
    }
    let inches = n.round() as u64;
    match mode {
        "opening" => Some(format!("{}{}", inches / 12, inches % 12)),
        "inch" => Some(inches.to_string()),
        "fraction" => {
            let total = (n * 16.).round() as u64;
            let mut top = total % 16;
            let mut bottom = 16;
            if top == 0 {
                return Some((total / 16).to_string());
            }
            while top % 2 == 0 {
                top /= 2;
                bottom /= 2
            }
            Some(if total < 16 {
                format!("{top}/{bottom}")
            } else {
                format!("{} {top}/{bottom}", total / 16)
            })
        }
        _ => None,
    }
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
            if let Some(text) = floor_text(custom, level) {
                // Floor text is literal. It cannot refer to other macros.
                append_text(&mut out.text, text.to_bytes());
            } else if custom.flag(smart_macros::LIVE) {
                let live = out.live.get_or_insert_with(smart_macros::Session::new);
                let value = smart_macros::live_text(
                    plan,
                    macros,
                    level,
                    (out.note, out.bound),
                    custom,
                    live.clone(),
                );
                append_text(&mut out.text, value.as_bytes());
            } else if depth < 4 {
                expand_part(out, plan, level, value, depth + 1);
            } else {
                append_text(&mut out.text, value);
            }
        } else if let Some(value) = measurement(macros, level, name) {
            append_text(&mut out.text, value.as_bytes());
        } else if let Some(text) = construction::token_text(plan, name) {
            append_text(&mut out.text, text.as_bytes());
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
    expanded_for(plan, level, source, macros, PlanRef::empty())
}

/// Expand text that belongs to a note, so live macros can describe the
/// object the note points to.
pub(crate) fn expanded_for(
    plan: PlanRef<'_>,
    level: &CStr,
    source: &CStr,
    macros: PlanRef<'_>,
    note: PlanRef<'_>,
) -> CString {
    let mut out = Expansion::new(macros, note);
    expand_part(&mut out, plan, level, source.to_bytes(), 0);
    CString::new(out.text).unwrap_or_default()
}

/// Text of one named macro used by a live macro. None if there is no such
/// name. The work counts toward the limits of the text being shown.
pub(crate) fn expanded_inside(
    plan: PlanRef<'_>,
    level: &CStr,
    name: &CStr,
    macros: PlanRef<'_>,
    (note, bound): (PlanRef<'_>, PlanRef<'_>),
    live: Rc<smart_macros::Session>,
) -> Option<(String, usize)> {
    let token = [b"%", name.to_bytes(), b"%"].concat();
    let mut out = Expansion::new(macros, note);
    out.bound = bound;
    out.live = Some(live);
    expand_part(&mut out, plan, level, &token, 0);
    if out.text == token && !macros.children().any(|m| m.is(c"name", name)) {
        return None;
    }
    let text = String::from_utf8_lossy(&out.text).into_owned();
    Some((text, out.tokens.max(0) as usize))
}

/// The words of a note, for a live macro that shows them, and how many macros
/// they use. The work counts toward the limits of the text being shown.
pub(crate) fn expanded_note(
    plan: PlanRef<'_>,
    note: PlanRef<'_>,
    macros: PlanRef<'_>,
    live: Rc<smart_macros::Session>,
) -> (String, usize) {
    let mut out = Expansion::new(macros, note);
    out.live = Some(live);
    let text = note.text(c"text").to_bytes();
    expand_part(&mut out, plan, note.text(c"levelId"), text, 0);
    let text = String::from_utf8_lossy(&out.text).into_owned();
    (text, out.tokens.max(0) as usize)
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
    target_row(plan, note.field(c"target")).map_or(PlanRef::empty(), |(_, row)| row)
}

/// The collection and row a stored `{type, id}` link points to.
pub(crate) fn target_row<'a>(
    plan: PlanRef<'a>,
    target: PlanRef<'_>,
) -> Option<(&'static CStr, PlanRef<'a>)> {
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
            return Some((group, item));
        }
    }
    // A macro can describe a note. Labels never point to one.
    if !target.id().is_empty() && (kind.is_empty() || kind == c"annotation") {
        let item = plan.field(c"annotations").find_id(target.id());
        return (!item.is_null()).then_some((c"annotations", item));
    }
    None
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
    let macros = plan.settings().field(c"textMacros");
    expanded_for(plan, note.text(c"levelId"), source, macros, note)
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

// Paths are relative to a plan (or the two arrays in a macro rename).
// No pointers into the read pass survive a replacement.
#[derive(Clone, Copy)]
struct TextPath {
    group: i32,
    row: i32,
    extension: Option<i32>,
    key: &'static CStr,
}

struct TextChange {
    path: TextPath,
    value: CString,
}

impl TextChange {
    fn apply(self, mut list: PlanEdit<'_>) {
        let mut row = list.at(self.path.row);
        if let Some(index) = self.path.extension {
            row.field(c"exts")
                .at(index)
                .field(c"seg")
                .set_text(self.path.key, &self.value);
        } else {
            row.set_text(self.path.key, &self.value);
        }
    }
}

pub(crate) const VISIBLE_TEXT_FIELDS: usize = 200;

/// The owner is the selectable entity, including when the matched value
/// is inside a dimension segment. All borrows end before opening a dialog.
pub(crate) struct TextHit<'a> {
    pub(crate) item: PlanRef<'a>,
    pub(crate) group: &'a CStr,
    pub(crate) field: &'static CStr,
    pub(crate) value: &'a CStr,
    pub(crate) occurrences: i32,
}

#[derive(Default)]
pub(crate) struct TextResults<'a> {
    pub(crate) fields: i32,
    pub(crate) matches: i32,
    pub(crate) visible: Vec<TextHit<'a>>,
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
        }
    }

    fn read(params: PlanRef<'_>, replace: bool) -> Option<Self> {
        let query = wide_note(params.text(c"find"));
        if query.is_empty() {
            return None;
        }
        let replacement = params.text(c"repl");
        let mut f = Self::new(query, wide_note(replacement));
        f.match_case = params.flag(c"matchCase");
        f.whole = params.flag(c"whole");
        f.replace = replace;
        f.failed = replace && f.replacement.is_empty() && !replacement.is_empty();
        Some(f)
    }

    fn field(&mut self, original: &CStr, path: TextPath) -> i32 {
        if original.is_empty() || self.failed {
            return 0;
        }
        let src = wide_note(original);
        if src.is_empty() && self.replace {
            self.failed = true;
            return 0;
        }
        let scan = scan_field(
            &src,
            self.query.len(),
            self.replace.then_some(&self.replacement),
            self.whole,
            NOTE_MAX_TEXT as usize,
            &mut |rest| {
                if self.match_case {
                    find_units(rest, &self.query)
                } else {
                    find_ignore_case(rest, &self.query)
                }
            },
            &word,
        );
        self.found = self.found.saturating_add(scan.hits);
        self.failed |= scan.failed;
        if let Some(out) = scan.text {
            let change = String::from_utf16(&out)
                .ok()
                .and_then(|s| CString::new(s).ok());
            if let Some(value) =
                change.filter(|v| v.as_bytes_with_nul().len() + CHANGE_BYTES <= self.budget)
            {
                self.budget -= value.as_bytes_with_nul().len() + CHANGE_BYTES;
                self.items.push(TextChange { path, value });
            } else {
                self.failed = true;
            }
        }
        scan.hits
    }

    fn finish(self, mut drawing: PlanEdit<'_>) -> i32 {
        if self.failed {
            return -1;
        }
        for change in self.items {
            let group = change.path.group;
            change.apply(drawing.at(group));
        }
        self.found
    }
}

fn word(mut c: u16) -> bool {
    let mut flags = 0;
    // SAFETY: the input and output each hold a single UTF-16 unit.
    c == 95 || unsafe { GetStringTypeW(1, &mut c, 1, &mut flags) != 0 && flags & (256 | 4) != 0 }
}

fn find_ignore_case(haystack: &[u16], query: &[u16]) -> Option<usize> {
    if query.is_empty() || query.len() > haystack.len() {
        return None;
    }
    let n = i32::try_from(haystack.len()).ok()?;
    let m = i32::try_from(query.len()).ok()?;
    // SAFETY: ordinal search borrows the two buffers for the given counts.
    let i = unsafe {
        FindStringOrdinal(
            0x400000,
            haystack.as_ptr().cast_mut(),
            n,
            query.as_ptr().cast_mut(),
            m,
            1,
        )
    };
    usize::try_from(i)
        .ok()
        .filter(|&i| i <= haystack.len() - query.len())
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
    while query_len > 0 && query_len <= n - pos {
        let Some(k) = find(&src[pos..]) else {
            break;
        };
        if k > n - pos - query_len {
            break;
        }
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

/// The `%name%` form a macro takes inside text.
pub(crate) fn macro_reference(name: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len() + 2);
    out.push(b'%');
    out.extend_from_slice(name);
    out.push(b'%');
    out
}

/// Fields of an annotation that may hold macro references.
pub(crate) const MACRO_FIELDS: [&CStr; 4] = [c"text", c"lower", c"tag", c"title"];

/// Check every new value and the shared budget before changing either
/// list. A failed rename leaves the drawing and custom macros untouched.
pub(crate) fn rename_references(
    mut annotations: PlanEdit<'_>,
    mut macros: PlanEdit<'_>,
    old: &CStr,
    new: &CStr,
) -> bool {
    let (old, new) = (old.to_bytes(), new.to_bytes());
    if !valid_macro_name(old) || !valid_macro_name(new) {
        return false;
    }
    if old == new {
        return true;
    }
    let from = macro_reference(old);
    let to = macro_reference(new);
    let mut search = NoteSearch::new(
        from.iter().copied().map(u16::from).collect(),
        to.into_iter().map(u16::from).collect(),
    );
    search.match_case = true;
    search.replace = true;
    for (group, (list, keys)) in [
        (annotations.view(), MACRO_FIELDS.as_slice()),
        (macros.view(), [c"value"].as_slice()),
    ]
    .into_iter()
    .enumerate()
    {
        for (row, item) in list.children().enumerate() {
            for &key in keys {
                let original = item.text(key);
                if contains_bytes(original.to_bytes(), &from) {
                    search.field(
                        original,
                        TextPath {
                            group: group as i32,
                            row: row as i32,
                            extension: None,
                            key,
                        },
                    );
                    if search.failed {
                        return false;
                    }
                }
            }
        }
    }
    for change in search.items {
        let annotation = change.path.group == 0;
        change.apply(if annotation {
            annotations.reborrow()
        } else {
            macros.reborrow()
        });
    }
    true
}

/// # Safety
/// Supply two disjoint editable lists and null or terminated names.
/// Copy both names first, as they can be owned by one of the lists.
#[no_mangle]
pub unsafe extern "C" fn rename_macro(
    annotations: *mut Json,
    macros: *mut Json,
    old_name: *mut i8,
    new_name: *mut i8,
) -> bool {
    if old_name.is_null() || new_name.is_null() || (!annotations.is_null() && annotations == macros)
    {
        return false;
    }
    let (old, new) = unsafe {
        (
            CStr::from_ptr(old_name).to_owned(),
            CStr::from_ptr(new_name).to_owned(),
        )
    };
    unsafe {
        rename_references(
            PlanEdit::from_raw(annotations),
            PlanEdit::from_raw(macros),
            &old,
            &new,
        )
    }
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

impl NoteSearch {
    fn scan<'a>(
        &mut self,
        drawing: PlanRef<'a>,
        names: bool,
        level: Option<&CStr>,
        mut visit: impl FnMut(TextHit<'a>),
        mut select: impl FnMut(&'a CStr, PlanRef<'a>, bool),
    ) {
        if self.failed {
            return;
        }
        for (group_index, list) in drawing.children().enumerate() {
            let Some(group) = list.key().filter(|_| list.kind() == ARRAY) else {
                continue;
            };
            let dims = group == c"dimensions";
            let notes = group == c"annotations";
            if !dims && !notes && (!names || !searched_object_group(group.to_bytes())) {
                continue;
            }
            for (row, item) in list.children().enumerate() {
                if item.kind() != OBJECT || (!notes && !dims && item.id().is_empty()) {
                    continue;
                }
                let global = item.text(c"levelId").is_empty() || item.is(c"kind", c"north");
                if !global && level.is_some_and(|id| !item.is(c"levelId", id)) {
                    continue;
                }
                let mut hit = false;
                let mut check = |node: PlanRef<'a>, key: &'static CStr, extension: Option<i32>| {
                    let value = node.text(key);
                    let path = TextPath {
                        group: group_index as i32,
                        row: row as i32,
                        extension,
                        key,
                    };
                    let occurrences = self.field(value, path);
                    if occurrences > 0 {
                        visit(TextHit {
                            item,
                            group,
                            field: key,
                            value,
                            occurrences,
                        });
                        hit = true;
                    }
                };
                if names {
                    for key in NAME_FIELDS {
                        check(item, key, None);
                    }
                } else if notes {
                    check(item, c"text", None);
                    if item.is(c"kind", c"note-schedule") {
                        check(item, c"title", None);
                    }
                }
                if dims {
                    check(item, c"textOverride", None);
                    for (index, ext) in item.field(c"exts").children().enumerate() {
                        let segment = ext.field(c"seg");
                        check(segment, c"lead", Some(index as i32));
                        check(segment, c"trail", Some(index as i32));
                    }
                } else if notes {
                    match item.text(c"kind").to_bytes() {
                        b"callout" | b"marker" => check(item, c"lower", None),
                        b"cloud" => check(item, c"tag", None),
                        _ => {}
                    }
                }
                if hit {
                    select(group, item, global);
                }
                if self.failed {
                    return;
                }
            }
        }
    }
}

pub(crate) fn text_matches<'a>(
    drawing: PlanRef<'a>,
    params: PlanRef<'_>,
    level: Option<&CStr>,
) -> TextResults<'a> {
    let mut results = TextResults::default();
    if let Some(mut search) = NoteSearch::read(params, false) {
        search.scan(
            drawing,
            params.flag(c"names"),
            level,
            |hit| {
                results.fields = results.fields.saturating_add(1);
                if results.visible.len() < VISIBLE_TEXT_FIELDS {
                    results.visible.push(hit);
                }
            },
            |_, _, _| {},
        );
        results.matches = search.found;
    }
    results
}

pub(crate) fn selectable_text(group: &CStr) -> bool {
    group != c"cadBlockDefs" && is_entity_collection(group)
}

/// An owned query may outlive the controls that supplied it. The selected
/// floor and replacement text are copied before opening an exclusive edit.
pub(crate) struct TextQuery {
    search: NoteSearch,
    names: bool,
    level: Option<CString>,
}
impl TextQuery {
    pub(crate) fn read(params: PlanRef<'_>, level: Option<&CStr>, replace: bool) -> Option<Self> {
        let search = NoteSearch::read(params, replace)?;
        Some(Self {
            search,
            names: params.flag(c"names"),
            level: level.map(CStr::to_owned),
        })
    }

    fn collect<'a>(
        &mut self,
        drawing: PlanRef<'a>,
        select: impl FnMut(&'a CStr, PlanRef<'a>, bool),
    ) {
        self.search
            .scan(drawing, self.names, self.level.as_deref(), |_| {}, select);
    }

    /// # Safety
    /// The plan must remain readable, or exclusive for replacement.
    /// Selection is only for the active editor's live drawing. No editor
    /// callback or message dispatch takes place during the scan.
    pub(crate) unsafe fn run(mut self, p: *mut Json, select: bool) -> i32 {
        if self.search.failed {
            return -1;
        }
        let select = select && editor_available() && !rendering_copy() && p == plan();
        if select {
            unsafe { select_one(null_mut()) };
        }
        let drawing = unsafe { PlanRef::from_raw(p) };
        self.collect(drawing, |group, item, global| {
            if !select || !selectable_text(group) || app().others_count.get() >= 4095 {
                return;
            }
            let o = item.as_ptr().cast_mut();
            // SAFETY: these are current rows. Selection stores their
            // identities without modifying the drawing or invoking the UI.
            unsafe {
                if (!global && !here(o)) || item_locked(o) {
                    return;
                }
                if app().sel.get().is_null() {
                    select_one(o);
                } else {
                    app().add_secondary(o);
                }
            }
        });
        if !self.search.replace {
            return self.search.found;
        }
        // SAFETY: the scan has ended. Only index paths and owned text
        // survive, and replacing a string never renumbers an array.
        self.search.finish(unsafe { PlanEdit::from_raw(p) })
    }
}

/// # Safety
/// Inputs are readable trees and a null or terminated level. A non-null
/// output must be writable and disjoint. Returned fields borrow the plan
/// until it is edited or destroyed.
#[no_mangle]
pub unsafe extern "C" fn find_plan_text(
    p: *mut Json,
    params: *mut Json,
    level: *mut i8,
    results: *mut PlanTextResults,
) -> i32 {
    let level = (!level.is_null()).then(|| unsafe { CStr::from_ptr(level) });
    let hits = unsafe { text_matches(PlanRef::from_raw(p), PlanRef::from_raw(params), level) };
    if !results.is_null() {
        let mut out = PlanTextResults {
            fields: hits.fields,
            ..Default::default()
        };
        for (slot, hit) in out.entries.iter_mut().zip(hits.visible) {
            *slot = PlanTextMatch {
                item: hit.item.as_ptr().cast_mut(),
                group: hit.group.as_ptr().cast_mut(),
                field: hit.field.as_ptr().cast_mut(),
                value: hit.value.as_ptr().cast_mut(),
                occurrences: hit.occurrences,
            };
        }
        // SAFETY: callers may supply uninitialized output storage.
        unsafe {
            results.write(out);
        }
    }
    hits.matches
}

/// # Safety
/// The plan is readable and exclusively editable for replacements.
/// The options and optional level name must be readable at entry.
/// Selecting hits requires the active editor and its current plan.
#[no_mangle]
pub unsafe extern "C" fn replace_text(
    p: *mut Json,
    params: *mut Json,
    level: *mut i8,
    replace: bool,
    select_hits: bool,
) -> i32 {
    let level = (!level.is_null()).then(|| unsafe { CStr::from_ptr(level) });
    let query = TextQuery::read(unsafe { PlanRef::from_raw(params) }, level, replace);
    query.map_or(0, |q| unsafe { q.run(p, select_hits) })
}

/// A detached annotation can be previewed or installed. No references to
/// a sketch, selected room, style, or drawing survive construction.
pub(crate) struct AnnotationDraft {
    body: json::Owned,
    north: Option<f64>,
}

struct NoteSource<'a> {
    library: PlanRef<'a>,
    drawing: PlanRef<'a>,
    level: &'a CStr,
    temporary_rooms: PlanRef<'a>,
    zoom: f64,
    fine: bool,
}

impl NoteSource<'_> {
    fn build(
        &self,
        cmd: i32,
        a: V,
        b: V,
        points: PlanRef<'_>,
        target: PlanRef<'_>,
    ) -> Option<AnnotationDraft> {
        if cmd == NOTE_LABEL && target.id().is_empty()
            || cmd == NOTE_CLOUD && points.count() < 3
            || cmd == ARROW && points.count() < 2
        {
            return None;
        }
        let cfg = self.drawing.settings().field(c"textDefaults");
        let option = |key: &CStr, fallback: &'static CStr| {
            let value = cfg.text(key);
            if value.is_empty() {
                fallback
            } else {
                value
            }
        };
        let arrow = option(c"arrow", c"arrow");
        let style = text_style(self.library, self.drawing, PlanRef::empty());
        let size = style.number(c"size", cfg.number(c"size", 6.));
        let kind = match cmd {
            NOTE_LABEL => c"label",
            NOTE_NORTH => c"north",
            NOTE_CLOUD => c"cloud",
            ARROW => c"arrow",
            NOTE_MARK | NOTE_POINT => c"marker",
            NOTE_LIST => c"note-schedule",
            NOTE_FLAG => c"note",
            NOTE_CALLOUT => c"callout",
            _ => c"text",
        };
        let mut body = json::Owned::empty_object();
        let mut note = body.edit();
        note.set_text(c"id", c"preview");
        note.set_text(c"levelId", self.level);
        note.set_text(c"kind", kind);
        let mut north = None;
        if cmd == NOTE_CLOUD || cmd == ARROW {
            note.replace(c"pts", points.duplicate()?);
            if cmd == NOTE_CLOUD {
                note.set_number(c"arc", cfg.number(c"cloudArc", 15.));
            } else {
                note.set_text(c"head", arrow);
                note.set_number(c"size", fmax(6., size * 1.4));
            }
            return Some(AnnotationDraft { body, north });
        }
        note.set_point(c"at", a);
        note.set_number(c"size", size);
        match cmd {
            NOTE_NORTH => {
                note.set_number(c"size", cfg.number(c"northSize", 48.));
                note.set_text(c"style", option(c"northStyle", c"classic"));
                if dist(a, b) * fmax(0.05, self.zoom) > 6. {
                    let step = if self.fine { 1. } else { 5. };
                    let angle = atan2(b.x - a.x, a.y - b.y) * 180. / std::f64::consts::PI;
                    north = Some(fmod(360. + floor(angle / step + 0.5) * step, 360.));
                }
            }
            NOTE_MARK | NOTE_POINT => {
                note.set_text(
                    c"style",
                    if cmd == NOTE_POINT {
                        c"point"
                    } else {
                        option(c"markerStyle", c"point")
                    },
                );
                note.set_number(c"size", if cmd == NOTE_POINT { 8. } else { 12. });
            }
            NOTE_LIST => note.set_text(c"title", c"Notes"),
            NOTE_CALLOUT | NOTE_FLAG | NOTE_LABEL => {
                note.set_point(c"at", b);
                note.set_point(c"tip", a);
                match cmd {
                    NOTE_CALLOUT => {
                        note.set_text(c"shape", option(c"calloutShape", c"circle"));
                        note.set_text(c"arrow", arrow);
                    }
                    NOTE_FLAG => note.set_text(
                        c"type",
                        note_choices_for(self.library, self.drawing).at(0).id(),
                    ),
                    _ => {
                        let group = if self
                            .temporary_rooms
                            .child_index(target.as_ptr().cast_mut())
                            .is_some()
                        {
                            c"roomTags"
                        } else {
                            entity_location(self.drawing, target).map_or(c"", |(group, _)| group)
                        };
                        let mut link = note.ensure_object(c"target");
                        link.set_text(c"type", type_for_group(group));
                        link.set_text(c"id", target.id());
                        note.set_text(c"arrow", arrow);
                    }
                }
            }
            _ => {
                note.set_text(c"style", style.id());
                note.set_text(c"align", option(c"align", c"left"));
                note.set_text(c"text", c"");
                if cmd == NOTE_RICH {
                    note.set_flag(c"rich", true);
                    let width = fabs(a.x - b.x);
                    note.set_number(
                        c"width",
                        if width > 2. {
                            width
                        } else {
                            cfg.number(c"richWidth", 96.)
                        },
                    );
                    note.set_point(c"at", v(fmin(a.x, b.x), fmin(a.y, b.y)));
                } else if cmd == NOTE_LEADER && points.count() > 1 {
                    let tip = points.at(0).xy();
                    let end = points.at(points.count() - 1).xy();
                    note.set_flag(c"rich", true);
                    note.set_point(c"at", sub(end, v(0., size * 0.6)));
                    let align = if fabs(end.x - tip.x) < 0.3 * fabs(end.y - tip.y) {
                        c"center"
                    } else if end.x >= tip.x {
                        c"left"
                    } else {
                        c"right"
                    };
                    note.set_text(c"align", align);
                    let mut path = json::Owned::empty_array();
                    for i in (0..points.count() - 1).rev() {
                        let point = points.at(i);
                        if dist(point.xy(), end) > 0.5 {
                            path.edit().append_owned(point.duplicate()?);
                        }
                    }
                    if path.view().count() != 0 {
                        let mut leaders = note.require_array(c"leaders");
                        let mut leader = leaders.append_object();
                        leader.replace(c"pts", path);
                        leader.set_text(c"head", arrow);
                    }
                }
            }
        }
        Some(AnnotationDraft { body, north })
    }
}

impl AnnotationDraft {
    pub(crate) fn preview(mut self) -> json::Owned {
        if let Some(angle) = self.north {
            self.body.edit().set_number(c"_north", angle);
        }
        self.body
    }

    /// Reuse the one north arrow without changing its identity or level.
    fn place(mut self, mut drawing: PlanEdit<'_>) -> Option<i32> {
        if drawing.view().kind() != OBJECT {
            return None;
        }
        let existing = drawing.view().field(c"annotations");
        if !matches!(existing.kind(), NIL | ARRAY) {
            return None;
        }
        let index = if self.body.view().is(c"kind", c"north") {
            existing
                .children()
                .position(|o| o.is(c"kind", c"north"))
                .map(|i| i as i32)
        } else {
            None
        };
        let mut list = drawing.require_array(c"annotations");
        let index = if let Some(index) = index {
            self.body.edit().unset(c"id");
            self.body.edit().unset(c"levelId");
            list.at(index).merge(self.body);
            index
        } else {
            self.body.edit().set_text(c"id", &entity_name(b'a'));
            let index = list.view().count();
            if !list.append_owned(self.body) {
                return None;
            }
            index
        };
        if let Some(angle) = self.north {
            drawing.field(c"settings").set_number(c"northAngle", angle);
        }
        Some(index)
    }

    /// # Safety
    /// Borrow the current drawing and transient room cache unchanged on
    /// the editor thread. All input borrows end before installing a draft.
    pub(crate) unsafe fn read(
        cmd: i32,
        a: V,
        b: V,
        points: PlanRef<'_>,
        target: PlanRef<'_>,
    ) -> Option<Self> {
        if !editor_available() || rendering_copy() {
            return None;
        }
        let (library, drawing, rooms) = unsafe {
            (
                PlanRef::from_raw(app().lib.get().data),
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(app().room_refs.get()),
            )
        };
        let level = drawing.field(c"levels").at(app().level.get()).id();
        let source = NoteSource {
            library,
            drawing,
            level,
            temporary_rooms: rooms.field(c"roomTags"),
            zoom: tool_zoom(),
            fine: cmd == NOTE_NORTH && (app().drag_shift.get() || keydown(16)),
        };
        source.build(cmd, a, b, points, target)
    }

    /// # Safety
    /// The editor must own this drawing exclusively. No references into
    /// its annotation list may survive installation. The returned node
    /// stays valid only as long as this annotation belongs to the drawing.
    pub(crate) unsafe fn install(self) -> *mut Json {
        if !editor_available() || rendering_copy() {
            return null_mut();
        }
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let Some(index) = self.place(drawing.reborrow()) else {
            return null_mut();
        };
        drawing.field(c"annotations").at(index).as_mut_ptr()
    }
}

/// # Safety
/// The editor owns the active drawing exclusively. The optional sketch
/// and target must be readable before the new item is appended.
#[no_mangle]
pub unsafe extern "C" fn new_annotation(
    cmd: i32,
    a: V,
    b: V,
    pts: *mut Json,
    target: *mut Json,
) -> *mut Json {
    let draft = unsafe {
        AnnotationDraft::read(cmd, a, b, PlanRef::from_raw(pts), PlanRef::from_raw(target))
    };
    draft.map_or(null_mut(), |draft| unsafe { draft.install() })
}

/// # Safety
/// Supply readable nodes on the editor thread. The caller owns the
/// detached preview and must release it with the JSON tree allocator.
#[no_mangle]
pub unsafe extern "C" fn note_example(
    cmd: i32,
    a: V,
    b: V,
    pts: *mut Json,
    target: *mut Json,
) -> *mut Json {
    unsafe { AnnotationDraft::read(cmd, a, b, PlanRef::from_raw(pts), PlanRef::from_raw(target)) }
        .map_or(null_mut(), |draft| draft.preview().into_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_source_can_be_released_before_installation() {
        let source = json::Owned::from_bytes(
            br#"{"walls":[{"id":"w"}],"settings":{"textDefaults":{"arrow":"dot"}},
             "points":[{"x":5,"y":0},{"x":3,"y":4},{"x":10,"y":5},{"x":10,"y":5}]}"#,
        )
        .unwrap();
        let drawing = source.view();
        let src = NoteSource {
            library: PlanRef::empty(),
            drawing,
            level: c"L1",
            temporary_rooms: PlanRef::empty(),
            zoom: 1.,
            fine: false,
        };
        let points = drawing.field(c"points");
        let leader = src
            .build(
                NOTE_LEADER,
                V::default(),
                V::default(),
                points,
                PlanRef::empty(),
            )
            .unwrap();
        let label = src
            .build(
                NOTE_LABEL,
                V::default(),
                V::default(),
                points,
                drawing.field(c"walls").at(0),
            )
            .unwrap();
        assert!(src
            .build(
                NOTE_LABEL,
                V::default(),
                V::default(),
                points,
                PlanRef::empty()
            )
            .is_none());
        std::mem::drop(source);
        let mut dest = json::Owned::empty_object();
        assert_eq!(leader.place(dest.edit()), Some(0));
        assert_eq!(label.place(dest.edit()), Some(1));
        let notes = dest.view().field(c"annotations");
        let leader = notes.at(0).field(c"leaders").at(0);
        assert_eq!(leader.text(c"head"), c"dot");
        assert_eq!(leader.field(c"pts").count(), 2);
        assert_eq!(leader.field(c"pts").at(0).num(c"x"), 3.);
        assert_eq!(leader.field(c"pts").at(1).num(c"x"), 5.);
        assert_eq!(notes.at(1).field(c"target").id(), c"w");
        assert_eq!(notes.at(1).field(c"target").text(c"type"), c"wall");
        assert_eq!(notes.at(1).text(c"levelId"), c"L1");
        assert_ne!(notes.at(1).id(), c"preview");
    }

    #[test]
    fn north_preview_does_not_edit_the_drawing_and_placement_reuses_its_node() {
        let mut plan = json::Owned::from_bytes(
            br##"{"settings":{"northAngle":60},"annotations":[
            {"kind":"north","id":"old","levelId":"ground","color":"#123456"}]}"##,
        )
        .unwrap();
        let p = plan.view();
        let original = p.field(c"annotations").at(0).as_ptr();
        let build = || {
            NoteSource {
                library: PlanRef::empty(),
                drawing: p,
                level: c"other",
                temporary_rooms: PlanRef::empty(),
                zoom: 1.,
                fine: false,
            }
            .build(
                NOTE_NORTH,
                v(0., 0.),
                v(15., 0.),
                PlanRef::empty(),
                PlanRef::empty(),
            )
            .unwrap()
        };
        let preview = build().preview();
        assert_eq!(preview.view().num(c"_north"), 90.);
        assert_eq!(p.settings().num(c"northAngle"), 60.);
        let change = build();
        assert_eq!(change.place(plan.edit()), Some(0));
        let list = plan.view().field(c"annotations");
        let item = list.at(0);
        assert_eq!(list.count(), 1);
        assert_eq!(item.as_ptr(), original);
        assert_eq!(item.id(), c"old");
        assert_eq!(item.text(c"levelId"), c"ground");
        assert_eq!(item.text(c"color"), c"#123456");
        assert!(item.field(c"_north").is_null());
        assert_eq!(plan.view().settings().num(c"northAngle"), 90.);
    }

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
    fn sample_chief_measurements() {
        let plan=json::Owned::from_bytes(br#"{"settings":{"textMacros":[{"name":"width","value":"35.75"},{"name":"label","value":"%hc.opening.width%"}]}}"#).unwrap();
        assert_eq!(
            expanded_text(
                plan.view(),
                c"",
                c"%label% %hc.fraction.width% %hc.inch.width% %hc.inch.depth%"
            ),
            c"30 35 3/4 36 %hc.inch.depth%"
        );
    }
    #[test]
    fn floor_text_replaces_defaults_in_direct_and_nested_uses() {
        let plan = json::Owned::from_bytes(
            br#"{"settings":{"textMacros":[
            {"name":"trim","value":"%wood% trim"},
            {"name":"wood","value":"Oak","floorText":{"up":"100% %trim%","blank":""}}]},
            "annotations":[{"id":"n","kind":"note","levelId":"up","text":"Use %trim%"}]}"#,
        )
        .unwrap();
        let p = plan.view();
        let text = |level: &CStr| expanded_text(p, level, c"%wood%/%trim%");
        assert_eq!(text(c"up").as_c_str(), c"100% %trim%/100% %trim% trim");
        for level in [c"", c"main", c"UP", c"blank"] {
            assert_eq!(text(level).as_c_str(), c"Oak/Oak trim");
        }
        assert_eq!(
            note_content(PlanRef::empty(), p, p.field(c"annotations").at(0)).as_c_str(),
            c"Use 100% %trim% trim"
        );
        let rows = annotation_rows(p, PlanRef::empty(), PlanRef::empty());
        assert_eq!(rows.view().at(0).text(c"text"), c"Use 100% %trim% trim");
    }

    #[test]
    fn macro_references_are_told_apart_from_percentages() {
        for text in ["%a%", "5%x.1%", "%%name%", "é %_b%"] {
            assert!(has_macro_token(text.as_bytes()), "{text}");
        }
        for text in ["", "%", "100%", "5% of 10%", "%9%", "%%"] {
            assert!(!has_macro_token(text.as_bytes()), "{text}");
        }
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
    fn scan_tracks_nested_segments_and_keeps_the_dimension_as_owner() {
        let mut p=json::Owned::from_bytes(br#"{"dimensions":[{"id":"D","textOverride":"L1","exts":[{"seg":{"lead":"L1 L1","trail":"L1"}},{"seg":{"trail":"L1"}}]}],"levels":[{"id":"a","name":"L1"}]}"#).unwrap();
        let query =
            json::Owned::from_bytes(br#"{"find":"L1","repl":"First","names":true}"#).unwrap();
        let hits = text_matches(p.view(), query.view(), None);
        assert_eq!((hits.matches, hits.fields), (5, 4));
        assert!(hits
            .visible
            .iter()
            .all(|hit| hit.item.id() == c"D" && hit.group == c"dimensions"));
        assert_eq!(hits.visible[1].field, c"lead");
        assert_eq!(hits.visible[1].occurrences, 2);
        let mut q = TextQuery::read(query.view(), None, true).unwrap();
        q.collect(p.view(), |_, _, _| {});
        assert_eq!(q.search.finish(p.edit()), 5);
        let ext = p.view().field(c"dimensions").at(0).field(c"exts");
        assert_eq!(ext.at(0).field(c"seg").text(c"lead"), c"First First");
        assert_eq!(ext.at(1).field(c"seg").text(c"trail"), c"First");
        assert_eq!(p.view().field(c"levels").at(0).text(c"name"), c"L1");
    }

    #[test]
    fn last_replacement_over_budget_cancels_all_queued_edits() {
        let mut p =
            json::Owned::from_bytes(br#"{"annotations":[{"text":"old"},{"text":"old"}]}"#).unwrap();
        let query = json::Owned::from_bytes(br#"{"find":"old","repl":"new"}"#).unwrap();
        let mut q = TextQuery::read(query.view(), None, true).unwrap();
        q.search.budget = CHANGE_BYTES + 4;
        let stamp = p.view().stamp(0);
        q.collect(p.view(), |_, _, _| {});
        assert_eq!(q.search.items.len(), 1);
        assert_eq!(q.search.finish(p.edit()), -1);
        assert_eq!(stamp, p.view().stamp(0));
    }

    #[test]
    fn visible_limit_does_not_truncate_matches_or_replacements() {
        let mut p = json::Owned::empty_object();
        for _ in 0..211 {
            p.edit()
                .require_array(c"annotations")
                .append_object()
                .set_text(c"text", c"Test test");
        }
        let query = json::Owned::from_bytes(br#"{"find":"test","repl":"Unit"}"#).unwrap();
        let hits = text_matches(p.view(), query.view(), None);
        assert_eq!(
            (hits.fields, hits.matches, hits.visible.len()),
            (211, 422, 200)
        );
        let mut q = TextQuery::read(query.view(), None, true).unwrap();
        q.collect(p.view(), |_, _, _| {});
        assert_eq!(q.search.finish(p.edit()), 422);
        assert!(p
            .view()
            .field(c"annotations")
            .children()
            .all(|n| n.text(c"text") == c"Unit Unit"));
    }

    #[test]
    fn rename_is_atomic_across_custom_macros_and_note_fields() {
        let mut notes =
            json::Owned::from_bytes(br#"[{"tag":"%old%","text":"%OLD% %old%"}]"#).unwrap();
        let mut macros = json::Owned::from_bytes(br#"[{"value":"%old%"}]"#).unwrap();
        let long =
            CString::new(format!("{}%old%", "x".repeat(NOTE_MAX_TEXT as usize - 5))).unwrap();
        macros.edit().at(0).set_text(c"value", &long);
        let before = notes.view().stamp(0);
        assert!(!rename_references(
            notes.edit(),
            macros.edit(),
            c"old",
            c"longer"
        ));
        assert_eq!(notes.view().stamp(0), before);
        assert_eq!(macros.view().at(0).text(c"value"), long.as_c_str());
        assert!(rename_references(
            notes.edit(),
            macros.edit(),
            c"old",
            c"new"
        ));
        assert_eq!(notes.view().at(0).text(c"text"), c"%OLD% %new%");
        assert!(macros
            .view()
            .at(0)
            .text(c"value")
            .to_bytes()
            .ends_with(b"%new%"));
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
