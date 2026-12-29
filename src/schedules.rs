//! Schedule tables: columns, filters, sorting, totals, layout and export.
//!
//! Table assembly works on borrowed plan views and owned trees. Raw pointers
//! remain at the exported functions, the CRT report text and the Win32 dialog.

use crate::schedule_rows::*;
use crate::*;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::ffi::{CStr, CString};

const MAX_COLUMNS: i32 = 72;
const MAX_SCHEDULE_ROWS: i32 = 8192;
const MAX_CELLS: i32 = 131072;
const TABLE_BYTES: usize = 8 * 1024 * 1024;
const CELL_BYTES: usize = 65536;
const REPORT_BYTES: usize = 16 * 1024 * 1024;

/// The bytes accepted by `isspace` in the C locale.
fn is_space(b: &u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn trimmed(s: &[u8]) -> &[u8] {
    let start = s.iter().position(|b| !is_space(b)).unwrap_or(s.len());
    let end = s
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |i| i + 1);
    &s[start..end]
}

fn holds_text(list: PlanRef<'_>, s: &CStr) -> bool {
    list.children().any(|item| item.as_text() == s)
}

fn key_among(key: &CStr, names: &[&str]) -> bool {
    let key = key.to_bytes();
    names.iter().any(|n| key.eq_ignore_ascii_case(n.as_bytes()))
}

fn mark_key(key: &CStr) -> bool {
    let names = ["no", "num", "number", "mark", "#", "tag", "id", "ref"];
    key_among(key, &names)
}

fn quantity_key(key: &CStr) -> bool {
    key_among(key, &["qty", "quantity", "count"])
}

fn column_for<'a>(columns: PlanItem<'a>, key: &CStr) -> Option<PlanItem<'a>> {
    columns.items().find(|c| c.is(c"key", key))
}

/// Put an independent tree in a field, replacing its old contents.
fn put_tree(object: &mut PlanEdit<'_>, key: &CStr, tree: ScheduleTree) {
    if let Some(value) = tree.into_owned() {
        object.replace(key, value);
    }
}

fn available_columns(
    p: PlanRef<'_>,
    def: PlanItem<'_>,
    rows: PlanRef<'_>,
    extra: bool,
) -> ScheduleTree {
    let mut tree = ScheduleTree::array();
    for c in def.item(c"columns").items() {
        if def.is(c"id", c"electrical-schedule") && c.is(c"key", c"total") {
            floor_columns(p, rows, &mut tree.edit());
        }
        if tree.item().count() < MAX_COLUMNS - 1 {
            push_tree(&mut tree.edit(), c.duplicate());
        }
    }
    if extra {
        for c in def.item(c"extraColumns").items() {
            if tree.item().count() < MAX_COLUMNS - 1
                && column_for(tree.item(), c.text(c"key")).is_none()
            {
                push_tree(&mut tree.edit(), c.duplicate());
            }
        }
    }
    tree
}

/// One count column for each floor that has a device.
fn floor_columns(p: PlanRef<'_>, rows: PlanRef<'_>, cols: &mut PlanEdit<'_>) {
    for l in p.field(c"levels").children() {
        let path = joined_text(320, &[c"level:", l.id()]);
        let used = rows.children().any(|r| r.num(&path) > 0.0);
        if used && cols.view().count() < MAX_COLUMNS - 2 {
            let mut col = cols.append_object();
            col.set_text(c"key", &path);
            col.set_text(c"label", l.text(c"name"));
            col.set_text(c"align", c"right");
        }
    }
}

/// Store a trimmed heading. A blank one uses the fallback, if there is one.
fn set_heading(o: &mut PlanEdit<'_>, key: &CStr, value: &CStr, fallback: Option<&CStr>) {
    let value = trimmed(value.to_bytes());
    if !value.is_empty() {
        o.set_text(key, &CString::new(value).unwrap_or_default());
    } else if let Some(fallback) = fallback {
        o.set_text(key, fallback);
    }
}

/// Apply the saved heading, total and alignment choices to one column.
fn style_column(c: &mut PlanEdit<'_>, spec: PlanRef<'_>, sum: bool) {
    let key = c.view().text(c"key").to_owned();
    let label = spec.field(c"labels").text(&key);
    if !label.is_empty() {
        set_heading(c, c"label", label, None);
    }
    let totals = spec.field(c"totals");
    if totals.kind() == ARRAY {
        c.set_flag(c"total", holds_text(totals, &key));
    }
    let format = c.view().field(c"format");
    let plain = format.is_null();
    if c.view().text(c"align").is_empty() {
        let number = !plain && format.as_text() != c"length";
        c.set_text(c"align", if number { c"right" } else { c"left" });
    }
    if quantity_key(&key) && sum && plain {
        c.set_text(c"format", c"count");
    }
}

fn chosen_columns(
    p: PlanRef<'_>,
    def: PlanItem<'_>,
    rows: PlanRef<'_>,
    all: PlanItem<'_>,
    spec: PlanRef<'_>,
    sum: bool,
) -> ScheduleTree {
    let mut tree = ScheduleTree::array();
    for key in spec.field(c"columns").children() {
        let key = key.as_text();
        if let Some(c) = column_for(all, key) {
            if column_for(tree.item(), key).is_none() {
                push_tree(&mut tree.edit(), c.duplicate());
            }
        }
    }
    if tree.item().count() == 0 {
        tree = available_columns(p, def, rows, false);
    }
    let mut cols = tree.edit();
    for i in 0..cols.view().count() {
        style_column(&mut cols.at(i), spec, sum);
    }
    let quantity = |c: PlanRef<'_>| quantity_key(c.text(c"key"));
    if sum && !cols.view().children().any(quantity) {
        add_quantity(&mut cols);
    }
    tree
}

/// Insert a quantity column after the leading marks.
fn add_quantity(cols: &mut PlanEdit<'_>) {
    let marks = cols
        .view()
        .children()
        .take_while(|c| mark_key(c.text(c"key")))
        .count();
    let mut c = cols.append_object();
    c.set_text(c"key", c"qty");
    c.set_text(c"label", c"Qty");
    c.set_text(c"align", c"right");
    c.set_text(c"format", c"count");
    c.set_flag(c"total", true);
    let last = cols.view().count() - 1;
    cols.move_slot(last, marks as i32);
}

/// Compare complete UTF-8 fields. Windows' natural sort keeps D2 before D10
/// and treats accents as equivalent for sorting, but not for room filters.
fn compare_text(a: &[u8], b: &[u8], sort: bool) -> Ordering {
    if a.is_empty() || b.is_empty() {
        return (!b.is_empty()).cmp(&!a.is_empty());
    }
    let order = if a.len() <= CELL_BYTES && b.len() <= CELL_BYTES {
        windows_order(a, b, sort)
    } else {
        None
    };
    order.unwrap_or_else(|| a.cmp(b))
}

/// The system's order, or nothing when either name is not valid UTF-8. The
/// caller limits both lengths, and neither is empty.
fn windows_order(a: &[u8], b: &[u8], sort: bool) -> Option<Ordering> {
    let mut local = [0u16; 512];
    let mut large = Vec::new();
    let buffer = if a.len() + b.len() <= local.len() {
        &mut local[..]
    } else {
        large.resize(a.len() + b.len(), 0);
        &mut large[..]
    };
    let (left, right) = buffer.split_at_mut(a.len());
    let decode = |s: &[u8], out: &mut [u16]| {
        let (n, room) = (s.len() as i32, out.len() as i32);
        let s = s.as_ptr().cast::<i8>().cast_mut();
        // SAFETY: both lengths describe live slices, and the text is only read.
        unsafe { MultiByteToWideChar(65001, 8, s, n, out.as_mut_ptr(), room) }
    };
    // UTF-16 never needs more units than UTF-8 has bytes.
    let (x, y) = (decode(a, left), decode(b, right));
    if x == 0 || y == 0 {
        return None;
    }
    let (w, z) = (left.as_mut_ptr(), right.as_mut_ptr());
    const NATURAL: u32 = 1 | 2 | 8;
    // SAFETY: x and y units were written to each half, and are only read.
    let order = unsafe {
        if sort {
            let (locale, version) = (null_mut(), null_mut());
            CompareStringEx(locale, NATURAL, w, x, z, y, version, null_mut(), 0)
        } else {
            CompareStringOrdinal(w, x, z, y, 1)
        }
    };
    (order != 0).then(|| order.cmp(&2))
}

/// Split at the first comma or slash. The rest starts after it.
fn next_name(s: &[u8]) -> (&[u8], &[u8]) {
    let end = s.iter().position(|b| matches!(b, b',' | b'/'));
    let (part, rest) = match end {
        Some(i) => (&s[..i], &s[i + 1..]),
        None => (s, &[][..]),
    };
    (trimmed(part), rest)
}

/// Whether `s` starts with every part of a name, in order.
fn match_name(mut s: &[u8], mut name: &[u8]) -> bool {
    while !s.is_empty() && !name.is_empty() {
        let (part, rest) = next_name(s);
        let (wanted, more) = next_name(name);
        if part.is_empty() || compare_text(part, wanted, false).is_ne() {
            return false;
        }
        if more.is_empty() {
            return true;
        }
        s = rest;
        name = more;
    }
    false
}

/// Whether any listed name appears in a joined field. No list accepts all.
fn match_names(s: &CStr, wanted: PlanRef<'_>) -> bool {
    if wanted.kind() != ARRAY {
        return true;
    }
    let mut s = s.to_bytes();
    while !s.is_empty() {
        if wanted
            .children()
            .any(|name| match_name(s, name.as_text().to_bytes()))
        {
            return true;
        }
        s = next_name(s).1;
    }
    false
}

/// Whether a filter by this name accepts a joined field.
pub(crate) fn name_in(joined: &CStr, name: &CStr) -> bool {
    let mut rest = joined.to_bytes();
    while !rest.is_empty() {
        if match_name(rest, name.to_bytes()) {
            return true;
        }
        rest = next_name(rest).1;
    }
    false
}

/// Show a number in the units of the plan. Infinite values are left blank.
fn number_text(n: f64, format: &CStr, p: PlanItem<'_>) -> TextBuf<64> {
    let shown = if format == c"count" {
        n.round()
    } else if n.abs() < 10000000000000.0 {
        (n * 100.0).round() / 100.0
    } else {
        n
    };
    // SAFETY: each formatter is limited to these 64 bytes, and the plan is a
    // live node or null.
    unsafe {
        TextBuf::fill(|out| match format.to_bytes() {
            _ if !n.is_finite() => {}
            b"length" => plan_length(out, n, p.raw()),
            b"area" => format_area(out, n, units(p.raw())),
            _ => {
                snprintf(out, 64, c"%.14g".as_ptr().cast_mut(), shown);
            }
        })
    }
}

fn cell_text<'a>(row: PlanRef<'a>, key: &CStr, format: &CStr, p: PlanItem<'_>) -> Cow<'a, CStr> {
    if row.field(key).kind() == NUMBER {
        Cow::Owned(number_text(row.num(key), format, p).text().to_owned())
    } else {
        Cow::Borrowed(row.text(key))
    }
}

/// One filtered row with its value in the sort column.
struct SortRow<'a> {
    row: PlanItem<'a>,
    number: Option<f64>,
    text: Cow<'a, CStr>,
}

impl<'a> SortRow<'a> {
    fn new(row: PlanItem<'a>, key: &CStr) -> Self {
        Self {
            row,
            number: (row.field(key).kind() == NUMBER).then(|| row.num(key)),
            text: cell_text(row.view(), key, c"", PlanItem::none()),
        }
    }

    fn order(&self, other: &Self) -> Ordering {
        match (self.number, other.number) {
            (Some(a), Some(b)) => number_sign(a - b),
            _ => compare_text(self.text.to_bytes(), other.text.to_bytes(), true),
        }
    }
}

/// Sort by one column, in either direction. Equal rows keep their order.
fn sort_table<'a>(rows: &mut Vec<PlanItem<'a>>, key: &CStr, descending: bool) {
    let mut order: Vec<_> = rows
        .iter()
        .map(|&row| SortRow::new(row, key))
        .enumerate()
        .collect();
    crt_sort(&mut order, |(i, a), (j, b)| {
        let order = a.order(b);
        let order = if descending { order.reverse() } else { order };
        order.then(i.cmp(j))
    });
    *rows = order.into_iter().map(|(_, r)| r.row).collect();
}

/// Sort assemblies by their heading rows, each with its layers below it.
fn sort_assemblies(rows: &mut Vec<PlanItem<'_>>, key: &CStr, descending: bool) {
    let mut blocks: Vec<Vec<PlanItem<'_>>> = Vec::new();
    for &row in rows.iter() {
        match blocks.last_mut() {
            Some(block) if !row.view().has(c"mark") => block.push(row),
            _ => blocks.push(vec![row]),
        }
    }
    let mut heads: Vec<_> = blocks.iter().map(|block| block[0]).collect();
    sort_table(&mut heads, key, descending);
    *rows = heads
        .iter()
        .filter_map(|head| blocks.iter().find(|b| b[0].view().same_node(head.view())))
        .flatten()
        .copied()
        .collect();
}

fn grouped_column(c: PlanRef<'_>) -> bool {
    let key = c.text(c"key");
    !c.flag(c"total") && !quantity_key(key) && !mark_key(key)
}

fn same_group(cols: PlanRef<'_>, a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    cols.children().filter(|&c| grouped_column(c)).all(|c| {
        let key = c.text(c"key");
        let numbers = [a, b].map(|r| r.field(key).kind() == NUMBER);
        match numbers {
            [false, false] => a.text(key) == b.text(key),
            [true, true] => a.num(key) == b.num(key),
            _ => false,
        }
    })
}

fn group_hash(cols: PlanRef<'_>, r: PlanItem<'_>) -> u64 {
    cols.children()
        .filter(|&c| grouped_column(c))
        .fold(0, |h, c| {
            // An empty field is the same as a missing one.
            let f = r.item(c.text(c"key"));
            if f.kind() == NUMBER || !f.as_text().is_empty() {
                f.stamp(h)
            } else {
                PlanItem::none().stamp(h)
            }
        })
}

/// Merge one column of a row into its group. Returns false when the joined
/// marks would be too long.
fn merge_cell(g: &mut PlanEdit<'_>, r: PlanItem<'_>, c: PlanRef<'_>, first: bool) -> bool {
    let key = c.text(c"key");
    if quantity_key(key) {
        let quantity = g.view().num(key) + r.number(key, 1.0);
        g.set_number(key, quantity);
    } else if mark_key(key) {
        let mark = cell_text(r.view(), key, c"", PlanItem::none());
        let old = g.view().text(key);
        let need = mark.count_bytes() + old.count_bytes() + 3;
        if need > CELL_BYTES {
            return false;
        }
        if !mark.is_empty() {
            let separator = if old.is_empty() { c"" } else { c", " };
            let joined = joined_text(need, &[old, separator, &mark]);
            g.set_text(key, &joined);
        }
    } else if first && !r.field(key).is_null() {
        put_tree(g, key, r.item(key).duplicate());
    } else if c.flag(c"total")
        && g.view().field(key).kind() == NUMBER
        && r.field(key).kind() == NUMBER
    {
        let total = g.view().num(key) + r.num(key);
        g.set_number(key, total);
    }
    true
}

/// Combine rows that agree on every descriptive column, in first-seen order.
fn group_rows(rows: &[PlanItem<'_>], cols: PlanRef<'_>, limited: &mut bool) -> ScheduleTree {
    let mut tree = ScheduleTree::array();
    let mut groups = tree.edit();
    // At most half full, so every search ends at an empty slot.
    let mut slots = vec![None; (rows.len() * 2).max(8).next_power_of_two()];
    let mask = slots.len() - 1;
    for &r in rows {
        let mut at = group_hash(cols, r) as usize & mask;
        while slots[at].is_some_and(|g| !same_group(cols, groups.view().at(g), r.view())) {
            at = (at + 1) & mask;
        }
        let first = slots[at].is_none();
        let index = *slots[at].get_or_insert_with(|| groups.view().count());
        if first {
            groups.append_object();
        }
        let mut g = groups.at(index);
        for c in cols.children() {
            if !merge_cell(&mut g, r, c, first) {
                *limited = true;
            }
        }
    }
    tree
}

/// A renumbered mark such as A-01.
fn custom_mark(spec: PlanRef<'_>, row: usize) -> TextBuf<256> {
    let start = clamp(
        spec.number(c"start", 1.0).round(),
        -100000000.0,
        100000000.0,
    );
    let number = start as i32 + row as i32;
    let zero = if spec.flag(c"leadingZero") && number < 10 {
        c"0"
    } else {
        c""
    };
    let prefix = spec.text(c"prefix");
    // SAFETY: the formatter is given the size of this buffer, and both strings
    // stay live. It also repairs a character split by the limit.
    unsafe {
        TextBuf::fill(|out| {
            let format = c"%.224s%s%d".as_ptr().cast_mut();
            format_utf8!(
                out,
                256usize,
                format,
                prefix.as_ptr(),
                zero.as_ptr(),
                number
            );
        })
    }
}

fn totals_line(cols: PlanRef<'_>, totals: &[f64], p: PlanItem<'_>) -> ScheduleTree {
    let mut line = ScheduleTree::array();
    let mut cells = line.edit();
    for (i, (c, &total)) in cols.children().zip(totals).enumerate() {
        if c.flag(c"total") {
            let text = number_text(total, c.text(c"format"), p);
            push_text(&mut cells, text.text());
        } else {
            push_text(&mut cells, if i != 0 { c"" } else { c"TOTAL" });
        }
    }
    line
}

/// The name under which rows may be filtered by floor, or by room.
fn filter_key(all: PlanItem<'_>, names: [&'static CStr; 2]) -> Option<&'static CStr> {
    names
        .into_iter()
        .find(|name| column_for(all, name).is_some())
}

const FLOOR_KEYS: [&CStr; 2] = [c"floor", c"level"];
const ROOM_KEYS: [&CStr; 2] = [c"room", c"location"];

/// Rows that pass both filters, up to the row limit.
fn filtered_rows<'a>(
    rows: PlanItem<'a>,
    all: PlanItem<'_>,
    spec: PlanRef<'_>,
    limited: &mut bool,
) -> Vec<PlanItem<'a>> {
    let filters = [
        (filter_key(all, FLOOR_KEYS), spec.field(c"floors")),
        (filter_key(all, ROOM_KEYS), spec.field(c"rooms")),
    ];
    let mut found = Vec::new();
    for r in rows.items() {
        let shown = filters
            .iter()
            .all(|&(key, wanted)| key.map_or(true, |key| match_names(r.text(key), wanted)));
        if !shown {
            continue;
        }
        if found.len() == MAX_SCHEDULE_ROWS as usize {
            *limited = true;
            break;
        }
        found.push(r);
    }
    found
}

fn build_table(
    p: PlanItem<'_>,
    def: PlanItem<'_>,
    rows: PlanItem<'_>,
    spec: PlanRef<'_>,
    sum: bool,
) -> ScheduleTree {
    // Layers belong to one assembly, so equal ones are never joined.
    let assemblies = construction::is_schedule(def.view().id());
    let sum = sum && !assemblies;
    let all = available_columns(p.view(), def, rows.view(), true);
    let columns = chosen_columns(p.view(), def, rows.view(), all.item(), spec, sum);
    let cols = columns.item().view();
    let mut limited = false;
    let mut shown = filtered_rows(rows, all.item(), spec, &mut limited);
    let sort = spec.text(c"sortBy");
    if !sort.is_empty() {
        let arrange = if assemblies { sort_assemblies } else { sort_table };
        arrange(&mut shown, sort, spec.flag(c"sortDesc"));
    }
    let groups = sum.then(|| group_rows(&shown, cols, &mut limited));
    if let Some(groups) = &groups {
        shown = groups.item().items().collect();
    }

    let renumber = !spec.field(c"prefix").is_null() || !spec.field(c"start").is_null();
    let mark = cols
        .children()
        .position(|c| mark_key(c.text(c"key")))
        .filter(|_| renumber);
    let mut totals = vec![0.0; cols.count().max(0) as usize];
    let mut lines = ScheduleTree::array();
    let mut out = lines.edit();
    let mut bytes = 0;
    let mut numbered = 0;
    for (i, r) in shown.iter().enumerate() {
        if (i + 1) * totals.len() > MAX_CELLS as usize || bytes >= TABLE_BYTES {
            limited = true;
            break;
        }
        let mut line = push_tree(&mut out, ScheduleTree::array());
        for (j, (c, total)) in cols.children().zip(&mut totals).enumerate() {
            let key = c.text(c"key");
            if r.field(key).kind() == NUMBER {
                *total += r.num(key);
            }
            let number;
            let mut text = cell_text(r.view(), key, c.text(c"format"), p);
            if mark == Some(j) && (!assemblies || r.view().has(c"mark")) {
                number = custom_mark(spec, numbered);
                numbered += 1;
                text = Cow::Borrowed(number.text());
            }
            if text.count_bytes() > CELL_BYTES {
                limited = true;
                text = Cow::Borrowed(c"(text too long)");
            }
            bytes += text.count_bytes();
            push_text(&mut line, &text);
        }
    }
    let minimum = clamp(spec.num(c"minRows").round(), 0.0, 200.0) as i32;
    while out.view().count() < minimum {
        let mut line = push_tree(&mut out, ScheduleTree::array());
        for _ in &totals {
            push_text(&mut line, c"");
        }
    }
    let total = cols
        .children()
        .any(|c| c.flag(c"total"))
        .then(|| totals_line(cols, &totals, p));

    let mut table = ScheduleTree::object();
    let mut t = table.edit();
    put_tree(&mut t, c"columns", columns);
    put_tree(&mut t, c"rows", lines);
    let title = def.text(c"title");
    set_heading(&mut t, c"title", spec.text(c"title"), Some(title));
    t.set_flag(c"headings", spec.option(c"headings", true));
    if let Some(total) = total {
        put_tree(&mut t, c"totals", total);
    }
    if limited {
        t.set_flag(c"limited", true);
    }
    table
}

#[no_mangle]
pub unsafe extern "C" fn schedule_build(
    p: *mut Json,
    def: *mut Json,
    rows: *mut Json,
    spec: *mut Json,
    sum: bool,
) -> *mut Json {
    let [p, def, rows] = [p, def, rows].map(|j| PlanItem::from_raw(j));
    build_table(p, def, rows, PlanRef::from_raw(spec), sum).into_raw()
}

/// # Safety
/// The editor's live catalog, drawing and preferences stay readable
/// until the report owns a complete copy of the requested rows.
unsafe fn current_table(
    drawing: PlanRef<'_>,
    key: &CStr,
    spec: PlanRef<'_>,
    sum: bool,
) -> ScheduleTree {
    // SAFETY: neither the active catalog nor the drawing can be replaced
    // during synchronous row generation.
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let def = PlanItem::from_view(library.field(c"schedules").find_id(key));
    let (rows, limited) = unsafe { schedule_rows_for(drawing, key) };
    let spec = if spec.is_null() {
        drawing.field(c"scheduleSpecs").field(key)
    } else {
        spec
    };
    let mut table = build_table(PlanItem::from_view(drawing), def, rows.item(), spec, sum);
    if limited || def.is_null() {
        table.edit().set_flag(c"limited", true);
    }
    table
}

/// The table a placed schedule shows, without the editor's cache.
pub(crate) fn placed_table_in(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    item: PlanRef<'_>,
    sum: bool,
) -> ScheduleTree {
    let key = item.text(c"scheduleId");
    let def = PlanItem::from_view(library.field(c"schedules").find_id(key));
    let (rows, limited) = schedule_rows_in(library, drawing, key, sum);
    let mut spec = item.field(c"spec");
    if spec.is_null() {
        spec = drawing.field(c"scheduleSpecs").field(key);
    }
    let similar = item.flag(c"sumSimilar");
    let mut table = build_table(PlanItem::from_view(drawing), def, rows.item(), spec, similar);
    if limited {
        table.edit().set_flag(c"limited", true);
    }
    table
}

/// Every row the drawing's own schedule shows, with the full set of fields
/// and the marks it prints. Similar rows are not merged any further.
pub(crate) fn schedule_records(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    key: &CStr,
    sum: bool,
) -> json::Owned {
    let def = PlanItem::from_view(library.field(c"schedules").find_id(key));
    let (rows, _) = schedule_rows_in(library, drawing, key, sum);
    let spec = drawing.field(c"scheduleSpecs").field(key);
    let assemblies = construction::is_schedule(key);
    let all = available_columns(drawing, def, rows.item().view(), true);
    let mut shown = filtered_rows(rows.item(), all.item(), spec, &mut false);
    let sort = spec.text(c"sortBy");
    if !sort.is_empty() {
        let arrange = if assemblies { sort_assemblies } else { sort_table };
        arrange(&mut shown, sort, spec.flag(c"sortDesc"));
    }
    let renumber = !spec.field(c"prefix").is_null() || !spec.field(c"start").is_null();
    let mut numbered = 0;
    let mut result = json::Owned::empty_array();
    let mut out = result.edit();
    for (i, row) in shown.iter().enumerate() {
        let Some(copy) = row.duplicate().into_owned() else {
            break;
        };
        out.append_owned(copy);
        if renumber {
            let mut row = out.at(i as i32);
            let mark = [c"mark", c"no"]
                .into_iter()
                .find(|mark| row.view().has(mark));
            if let Some(mark) = mark {
                row.set_text(mark, custom_mark(spec, numbered).text());
            }
            if mark.is_some() || !assemblies {
                numbered += 1;
            }
        }
    }
    result
}

/// # Safety
/// Called on the editor thread with readable input trees and a
/// terminated ID. The caller takes ownership of the result.
#[no_mangle]
pub unsafe extern "C" fn schedule_table(
    p: *mut Json,
    key: *mut i8,
    spec: *mut Json,
    sum: bool,
) -> *mut Json {
    if key.is_null() || !on_editor_thread() {
        return null_mut();
    }
    unsafe {
        current_table(
            PlanRef::from_raw(p),
            CStr::from_ptr(key),
            PlanRef::from_raw(spec),
            sum,
        )
        .into_raw()
    }
}

/// # Safety
/// `headers` holds `n` terminated strings. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn report_table(
    title: *mut i8,
    headers: *mut *mut i8,
    n: i32,
    numeric: i32,
) -> *mut Json {
    // SAFETY: take views of the native strings only for the table build.
    let title = if title.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(title) }
    };
    let labels = unsafe { report_cells(headers, n) }.iter().map(|&cell| {
        if cell.is_null() {
            c""
        } else {
            unsafe { CStr::from_ptr(cell) }
        }
    });
    report_data(title, labels, numeric).into_raw()
}

pub(crate) fn report_data<'a>(
    title: &CStr,
    headers: impl IntoIterator<Item = &'a CStr>,
    numeric: i32,
) -> json::Owned {
    let mut table = json::Owned::empty_object();
    let mut t = table.edit();
    t.default_array(c"columns");
    t.set_text(c"title", title);
    t.default_array(c"rows");
    let mut columns = t.field(c"columns");
    for (i, label) in headers.into_iter().enumerate() {
        let mut column = columns.append_object();
        column.set_text(c"label", label);
        if i as i32 >= numeric {
            column.set_text(c"align", c"right");
        }
    }
    table
}

/// # Safety
/// `cells` holds `n` pointers which stay unchanged for `'a`, or `n` is zero.
unsafe fn report_cells<'a>(cells: *mut *mut i8, n: i32) -> &'a [*mut i8] {
    if cells.is_null() || n <= 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(cells, n as usize) }
    }
}

/// One tab-separated cell for native reports. Keep pasted cells on one line
/// and treat spreadsheet formula prefixes as literal text.
fn report_cell(s: &[u8], last: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() + 4);
    write_report_cell(&mut out, s, last);
    out.push(0);
    out
}

fn write_report_cell(out: &mut Vec<u8>, s: &[u8], last: bool) {
    let breaks = |b: &u8| matches!(b, b'\t' | b'\r' | b'\n');
    let first = s.iter().find(|b| **b != b' ' && !breaks(b));
    if matches!(first, Some(b'=' | b'+' | b'-' | b'@')) {
        out.push(b'\'');
    }
    out.extend(s.iter().map(|b| if breaks(b) { b' ' } else { *b }));
    out.extend_from_slice(if last { b"\r\n" } else { b"\t" });
}

/// # Safety
/// `out` is empty, or owns a CRT block of `capacity` bytes holding `size`
/// bytes of text and a terminator. The caller later frees it.
unsafe fn append_report_cell(out: &mut ReportText, s: &[u8], last: bool) {
    if out.failed {
        return;
    }
    // Allow for a quote, a line ending and the terminator.
    let need = out.size.saturating_add(s.len()).saturating_add(4);
    if need > REPORT_BYTES
        || out.capacity > REPORT_BYTES
        || (!out.data.is_null() && out.size >= out.capacity)
        || (out.data.is_null() && (out.size != 0 || out.capacity != 0))
    {
        free(out.data.cast());
        *out = ReportText {
            failed: true,
            ..Default::default()
        };
        return;
    }
    if need > out.capacity {
        out.capacity = (need * 2).min(REPORT_BYTES);
        out.data = resize(out.data.cast(), out.capacity).cast();
    }
    let cell = report_cell(s, last);
    let end = out.data.add(out.size).cast::<u8>();
    end.copy_from_nonoverlapping(cell.as_ptr(), cell.len());
    out.size += cell.len() - 1;
}

#[no_mangle]
pub unsafe extern "C" fn append_report_row(out: *mut ReportText, cells: *mut *mut i8, n: i32) {
    let Some(out) = out.as_mut() else {
        return;
    };
    let cells = report_cells(cells, n);
    for (i, &s) in cells.iter().enumerate() {
        if out.failed || s.is_null() {
            return;
        }
        let s = CStr::from_ptr(s).to_bytes();
        append_report_cell(out, s, i + 1 == cells.len());
    }
}

/// Data rows, then the totals when there are any.
fn table_lines(t: PlanRef<'_>) -> impl Iterator<Item = PlanRef<'_>> {
    let totals = t.field(c"totals");
    let rows = t.field(c"rows").children();
    rows.chain((!totals.is_null()).then_some(totals))
}

/// Only the native append API uses the CRT buffer. A failed Rust report
/// immediately releases the allocation and never publishes a partial table.
#[derive(Default)]
pub(crate) struct TabbedReport {
    data: Vec<u8>,
    failed: bool,
}

impl TabbedReport {
    pub(crate) fn failed(&self) -> bool {
        self.failed
    }

    fn cell(&mut self, text: &CStr, last: bool) {
        if self.failed {
            return;
        }
        let bytes = text.to_bytes();
        let extra = bytes.len().saturating_add(4);
        let reserve = extra
            .max(self.data.capacity())
            .min(REPORT_BYTES - self.data.len());
        if extra > reserve
            || (extra > self.data.capacity() - self.data.len()
                && self.data.try_reserve_exact(reserve).is_err())
        {
            self.data = Vec::new();
            self.failed = true;
            return;
        }
        write_report_cell(&mut self.data, bytes, last);
    }

    pub(crate) fn row<const N: usize>(&mut self, cells: [&CStr; N]) {
        for (i, cell) in cells.into_iter().enumerate() {
            self.cell(cell, i + 1 == N);
        }
    }

    pub(crate) fn finish(self) -> Option<CString> {
        if self.failed || self.data.is_empty() {
            return None;
        }
        CString::new(self.data).ok()
    }
}

fn schedule_tsv(t: PlanRef<'_>) -> Option<CString> {
    let columns = t.field(c"columns");
    let n = columns.count();
    if n == 0 || t.flag(c"limited") {
        return None;
    }
    let mut out = TabbedReport::default();
    for (i, c) in columns.children().enumerate() {
        let last = i as i32 + 1 == n;
        out.cell(c.text(c"label"), last);
    }
    for row in table_lines(t) {
        if out.failed {
            break;
        }
        for j in 0..n {
            out.cell(row.at(j).as_text(), j + 1 == n);
        }
    }
    out.finish()
}

/// # Safety
/// The caller lends a valid table and owns the resulting CRT string.
#[no_mangle]
pub unsafe extern "C" fn report_tsv(t: *mut Json) -> *mut i8 {
    schedule_tsv(PlanRef::from_raw(t)).map_or(null_mut(), |text| {
        json::crt_copy(text.as_bytes_with_nul()).cast()
    })
}

fn write_schedule(out: &mut impl std::io::Write, table: PlanRef<'_>) -> std::io::Result<()> {
    let cols = table.field(c"columns");
    let n = cols.count();
    if table.flag(c"limited") || !(1..=MAX_COLUMNS).contains(&n) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let headers: Vec<_> = cols
        .children()
        .map(|c| TableColumn {
            label: c.text(c"label"),
            width: None,
        })
        .collect();
    let mut writer = Table::start(out, c"csv", table.text(c"title"), &headers)?;
    for row in table_lines(table) {
        for j in 0..n {
            writer.text(row.at(j).as_text())?
        }
        writer.end_row()?;
    }
    writer.finish(c"")
}

/// # Safety
/// Lend an immutable schedule and a writable stream for this call.
#[no_mangle]
pub unsafe extern "C" fn schedule_csv(f: *mut c_void, table: *mut Json) -> bool {
    let table = unsafe { PlanRef::from_raw(table) };
    (unsafe {
        NativeOutput::with(f, |mut out| {
            write_schedule(&mut out, table).is_ok() && out.ok()
        })
    }) == Some(true)
}

fn cell_count(t: PlanRef<'_>) -> u64 {
    u64::from(t.field(c"rows").count() as u32) * u64::from(t.field(c"columns").count() as u32)
}

/// Everything besides the plan that changes a placed schedule.
fn content_signature(p: PlanRef<'_>, o: PlanRef<'_>, spec: PlanRef<'_>, sum: bool) -> CString {
    let display = p.settings().field(c"unitDisplay");
    let stamp = display.stamp(spec.stamp(0));
    let units = plan_units(p);
    let similar = i32::from(o.flag(c"sumSimilar"));
    let code = format!("{stamp:x}/{units}/{similar}/{}", i32::from(sum));
    CString::new(code).unwrap_or_default()
}

fn cache_table<'a>(
    tables: &'a mut PlanEdit<'_>,
    key: &CStr,
    signature: &CStr,
    build: impl FnOnce() -> ScheduleTree,
) -> PlanEdit<'a> {
    let hit = tables
        .view()
        .children()
        .position(|t| t.is(c"id", key) && t.is(c"signature", signature));
    if let Some(index) = hit {
        return tables.at(index as i32);
    }
    let mut table = build();
    let mut data = table.edit();
    if data.view().is_null() {
        return PlanEdit::missing();
    }
    data.set_text(c"id", key);
    data.set_text(c"signature", signature);
    // Keep at most eight tables, also bounded by the capacity of one
    // full schedule. The estimate excludes the cached width metadata.
    let mut cells = tables
        .view()
        .children()
        .map(cell_count)
        .fold(cell_count(data.view()), u64::saturating_add);
    while tables.view().count() != 0 && (tables.view().count() >= 8 || cells > MAX_CELLS as u64) {
        cells = cells.saturating_sub(cell_count(tables.view().at(0)));
        tables.remove(0);
    }
    push_tree(tables, table)
}

/// # Safety
/// The editor thread exclusively lends its document cache. Neither the
/// operation nor the row builder may dispatch messages, change drawings
/// or request another cache entry. No cached node may be used as input.
pub(crate) unsafe fn with_schedule_cache<R>(
    use_cache: impl for<'a> FnOnce(PlanEdit<'a>) -> R,
) -> R {
    if !on_editor_thread() {
        return use_cache(PlanEdit::missing());
    }
    let mut cache = app().doc.get().schedule_cache;
    if cache.is_null() {
        cache = json::Owned::empty_object().into_raw();
        app().doc.update(|mut doc| {
            doc.schedule_cache = cache;
            doc
        });
    }
    // SAFETY: the document owns this root until invalidation. The scoped
    // edit cannot be returned by the closure or held across eviction.
    use_cache(unsafe { PlanEdit::from_raw(cache) })
}

/// # Safety
/// Only the editor thread may take the current document's cache. End
/// any previous native borrows first. The operation may draw or write
/// the table, but may not keep references to its contents.
pub(crate) unsafe fn with_drawing_cache<R>(paint: impl for<'a> FnOnce(PlanEdit<'a>) -> R) -> R {
    let Some(mark) = DrawingMark::capture() else {
        return paint(PlanEdit::missing());
    };
    let editor = app();
    let raw = editor.doc.get().schedule_cache;
    editor.doc.update(|mut doc| {
        doc.schedule_cache = null_mut();
        doc
    });
    // SAFETY: the document just transferred its sole ownership. Nested
    // painting and invalidation can only reach a new, separate cache.
    let mut owned =
        unsafe { json::Owned::take_root(raw) }.unwrap_or_else(json::Owned::empty_object);
    let result = paint(owned.edit());
    if mark.current() && editor.doc.get().schedule_cache.is_null() {
        editor.doc.update(|mut doc| {
            doc.schedule_cache = owned.into_raw();
            doc
        });
    }
    result
}

/// # Safety
/// The active drawing, preferences and catalog must stay readable until
/// the table is complete. The operation receives an exclusive cache entry
/// while the cache is either detached for drawing or borrowed for a query.
unsafe fn load_table<R>(
    mut cache: PlanEdit<'_>,
    drawing: PlanRef<'_>,
    item: PlanRef<'_>,
    operation: impl for<'a> FnOnce(PlanEdit<'a>) -> R,
) -> R {
    if !on_editor_thread() || drawing.is_null() || drawing.as_ptr() != plan() {
        return operation(PlanEdit::missing());
    }
    let key = item.text(c"scheduleId");
    let mut spec = item.field(c"spec");
    if spec.is_null() {
        spec = drawing.field(c"scheduleSpecs").field(key);
    }
    let sum = sum_openings(unsafe { PlanRef::from_raw(app().prefs.get()) });
    let code = content_signature(drawing, item, spec, sum);
    let mut tables = cache.require_array(c"tables");
    let table = cache_table(&mut tables, key, &code, || {
        // SAFETY: row generation is synchronous and uses only the active
        // drawing, the catalog and the editor preferences.
        unsafe { current_table(drawing, key, spec, item.flag(c"sumSimilar")) }
    });
    operation(table)
}

/// # Safety
/// The active drawing, preferences and catalog must stay readable. Do
/// not dispatch messages or access the cache again in the operation.
pub(crate) unsafe fn with_placed_table<R>(
    drawing: PlanRef<'_>,
    item: PlanRef<'_>,
    operation: impl for<'a> FnOnce(PlanEdit<'a>) -> R,
) -> R {
    if !on_editor_thread() || drawing.is_null() || drawing.as_ptr() != plan() {
        return operation(PlanEdit::missing());
    }
    // SAFETY: this measurement or copy finishes before the next lookup.
    unsafe { with_schedule_cache(|cache| load_table(cache, drawing, item, operation)) }
}

/// # Safety
/// Use live drawing and placement nodes on the editor thread. The
/// returned native borrow ends at the next cache request or document edit.
#[no_mangle]
pub unsafe extern "C" fn schedule_content(p: *mut Json, o: *mut Json) -> *mut Json {
    unsafe {
        with_placed_table(PlanRef::from_raw(p), PlanRef::from_raw(o), |mut t| {
            t.as_mut_ptr()
        })
    }
}

/// # Safety
/// Resolve the live editor's schedule cache on its owner thread. No
/// previous borrower may be using the cache during a width calculation.
pub(crate) unsafe fn placed_schedule_size(item: PlanRef<'_>) -> V {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    unsafe {
        with_placed_table(drawing, item, |mut t| {
            ScheduleMetrics::new(&mut t).size(item)
        })
    }
}

/// # Safety
/// The editor owns the schedule cache on this thread. Copy a complete
/// result before GDI can dispatch callbacks that replace a cached table.
pub(crate) unsafe fn placed_schedule(item: PlanRef<'_>) -> Option<json::Owned> {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    unsafe {
        with_placed_table(drawing, item, |table| {
            if table.view().flag(c"limited") {
                return None;
            }
            table.view().duplicate()
        })
    }
}

/// The layout of a placed table. `x` holds the edges of every column.
struct Grid {
    first: i32,
    end: i32,
    per: i32,
    blocks: i32,
    w: f64,
    h: f64,
    size: f64,
    title: f64,
    header: f64,
    row: f64,
    gap: f64,
    x: Vec<f64>,
    totals: bool,
}

fn text_width(s: &CStr, bold: bool, upper: bool) -> f64 {
    paper_width(s, bold, upper)
}

/// Natural column widths at unit text size. Measuring is slow, so each width
/// stays in the table.
fn column_widths(t: &mut PlanEdit<'_>) -> Vec<f64> {
    let headings = t.view().option(c"headings", true);
    let mut widths = Vec::new();
    for j in 0..t.view().field(c"columns").count() {
        let view = t.view();
        let c = view.field(c"columns").at(j);
        let mut w = c.num(c"_width");
        if w <= 0.0 {
            w = if headings {
                text_width(c.text(c"label"), true, true) * 0.92
            } else {
                0.0
            };
            let totals = view.field(c"totals");
            if !totals.is_null() {
                w = w.max(text_width(totals.at(j).as_text(), true, false));
            }
            for row in view.field(c"rows").children() {
                w = w.max(text_width(row.at(j).as_text(), false, false));
            }
            w = w.min(360.0) + 1.1;
            t.field(c"columns").at(j).set_number(c"_width", w);
        }
        widths.push(w);
    }
    widths
}

fn layout_grid(widths: &[f64], t: PlanRef<'_>, o: PlanRef<'_>, on_sheet: bool) -> Grid {
    let rows = t.field(c"rows").count();
    let requested = if on_sheet {
        clamp(o.number(c"fontSize", 9.0), 4.0, 144.0) / 72.0
    } else {
        clamp(o.number(c"size", 6.0), 0.125, 480.0) / 0.718
    };
    let mut x = vec![0.0];
    let mut edge = 0.0;
    for w in widths {
        edge += w;
        x.push(edge);
    }
    let width = edge.max(1.0);
    let mut w = if on_sheet {
        o.number(c"w", width * requested)
    } else {
        o.num(c"width")
    };
    if w <= 0.0 {
        let least = if on_sheet { 0.0 } else { 13.5 };
        w = (width * requested).max(requested * least);
    }
    let smallest = if on_sheet {
        4.0 / 72.0
    } else {
        requested * 0.5
    };
    let size = requested.min(w / width).max(smallest);
    let w = w.max(width * size);
    for edge in &mut x[1..] {
        *edge *= w / width;
    }
    let row = 1.85 * size;
    let header = if t.option(c"headings", true) {
        row
    } else {
        0.0
    };
    let title = if o.option(c"showTitle", true) {
        row * 1.3
    } else {
        0.0
    };
    let first = clamp(o.num(c"rowFrom"), 0.0, f64::from(rows)) as i32;
    let end = o.number(c"rowTo", f64::from(rows));
    let end = clamp(end, f64::from(first), f64::from(rows)) as i32;
    let totals = end == rows && !t.field(c"totals").is_null();
    let n = end - first;
    let mut per = n + 1;
    let wrap = o.num(c"wrap");
    if on_sheet && wrap > 0.0 {
        let fit = ((wrap - header - title + 1e-9) / row).floor();
        per = clamp(fit, 1.0, f64::from(n + 1)) as i32;
    }
    let mut blocks = if n != 0 { (n + per - 1) / per } else { 1 };
    // The total never starts a block without a data row above it.
    if totals && n > 1 && per > 1 && n % per == 0 {
        blocks += 1;
    }
    let mut lines = if blocks > 1 {
        per
    } else {
        n.max(1) + i32::from(totals)
    };
    if totals && n == per && blocks == 2 {
        lines = if n > 3 { n - 1 } else { 2 };
    }
    if per == 1 && totals {
        lines = 2;
    }
    Grid {
        first,
        end,
        per,
        blocks,
        w,
        h: header + title + row * f64::from(lines),
        size,
        title,
        header,
        row,
        gap: 0.25,
        x,
        totals,
    }
}

fn table_grid(t: &mut PlanEdit<'_>, o: PlanRef<'_>, on_sheet: bool) -> Grid {
    let widths = column_widths(t);
    layout_grid(&widths, t.view(), o, on_sheet)
}

impl Grid {
    fn extent(&self) -> V {
        let blocks = f64::from(self.blocks);
        v(self.w * blocks + (blocks - 1.0) * self.gap, self.h)
    }

    /// Whole rows and blocks that fit a sheet, and the first row left over.
    fn split(&self, space: V) -> Option<(i32, i32)> {
        let most = f64::from(MAX_SCHEDULE_ROWS);
        let per = (space.y - self.header - self.title + 1e-9) / self.row;
        let per = clamp(per.floor(), 0.0, most) as i32;
        let columns = (space.x + self.gap + 1e-6) / (self.w + self.gap);
        let columns = clamp(columns.floor(), 0.0, most) as i32;
        if per < 1 || columns < 1 || self.end == self.first || (self.totals && per < 2) {
            return None;
        }
        let mut to = self.first + per * columns;
        if self.totals && to == self.end {
            to -= 1;
        }
        let to = to.min(self.end);
        (to > self.first).then_some((columns, to))
    }
}

/// # Safety
/// Lend a separate readable item and an editable table for width caching.
#[no_mangle]
pub unsafe extern "C" fn schedule_dimensions(t: *mut Json, o: *mut Json, on_sheet: bool) -> V {
    let (mut table, item) = unsafe { (PlanEdit::from_raw(t), PlanRef::from_raw(o)) };
    table_grid(&mut table, item, on_sheet).extent()
}

/// One borrowed table, with column widths calculated before the first
/// page is laid out. Row splitting modifies only the pending sheet item.
pub(crate) struct ScheduleMetrics<'a> {
    data: PlanRef<'a>,
    widths: Vec<f64>,
}
impl<'a> ScheduleMetrics<'a> {
    pub(crate) fn new(table: &'a mut PlanEdit<'_>) -> Self {
        let widths = column_widths(table);
        Self {
            data: table.view(),
            widths,
        }
    }
    pub(crate) fn title(&self) -> &CStr {
        self.data.text(c"title")
    }
    pub(crate) fn rows(&self) -> i32 {
        self.data.field(c"rows").count()
    }
    fn grid(&self, item: PlanRef<'_>) -> Grid {
        layout_grid(&self.widths, self.data, item, true)
    }
    pub(crate) fn columns(&self, item: PlanRef<'_>) -> i32 {
        self.grid(item).blocks
    }
    pub(crate) fn size(&self, item: PlanRef<'_>) -> V {
        self.grid(item).extent()
    }

    /// Include the last data row on the same page as the total and
    /// reserve a title band on every column.
    pub(crate) fn split(&self, item: &mut PlanEdit<'_>, space: V) -> Option<i32> {
        item.unset(c"wrap");
        item.unset(c"rowTo");
        let grid = self.grid(item.view());
        if grid.w > space.x + 1e-6 {
            return None;
        }
        if grid.h <= space.y + 1e-6 {
            return Some(grid.end);
        }
        let (columns, to) = grid.split(space)?;
        if to < grid.end {
            item.set_number(c"rowTo", f64::from(to))
        }
        if columns > 1 {
            item.set_number(c"wrap", space.y)
        }
        Some(to)
    }
}

/// # Safety
/// Both table and item are live and separately editable. The table
/// stores calculated widths and the item receives the row range.
#[no_mangle]
pub unsafe extern "C" fn schedule_split(table: *mut Json, o: *mut Json, space: V) -> i32 {
    let (mut table, mut item) = unsafe { (PlanEdit::from_raw(table), PlanEdit::from_raw(o)) };
    ScheduleMetrics::new(&mut table)
        .split(&mut item, space)
        .unwrap_or(-1)
}

/// # Safety
/// Lend a separate readable item and an editable table for width caching.
#[no_mangle]
pub unsafe extern "C" fn schedule_columns(table: *mut Json, o: *mut Json) -> i32 {
    let (mut table, item) = unsafe { (PlanEdit::from_raw(table), PlanRef::from_raw(o)) };
    table_grid(&mut table, item, true).blocks
}

/// # Safety
/// The drawing and placement must be independent of the live table cache.
/// This query only reads the drawing and populates missing widths.
pub(crate) unsafe fn placed_bounds(drawing: PlanRef<'_>, item: PlanRef<'_>) -> Bounds {
    let pos = item.point(c"at");
    let size = unsafe {
        with_placed_table(drawing, item, |mut table| {
            table_grid(&mut table, item, false).extent()
        })
    };
    let mut bounds = Bounds::default();
    grow(&mut bounds, pos);
    grow(&mut bounds, add(pos, size));
    bounds
}

/// # Safety
/// Use readable nodes on the editor thread with exclusive cache access.
#[no_mangle]
pub unsafe extern "C" fn schedule_bounds(p: *mut Json, o: *mut Json) -> Bounds {
    unsafe { placed_bounds(PlanRef::from_raw(p), PlanRef::from_raw(o)) }
}

/// # Safety
/// The editor thread lends its catalog and schedule cache for the
/// duration of these measurements. No UI messages run here.
pub(crate) unsafe fn drawing_with_schedules(drawing: PlanRef<'_>, floor: Option<&CStr>) -> Bounds {
    if !on_editor_thread() {
        return Bounds::default();
    }
    let catalog = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut bounds = drawing_extent(catalog, drawing, floor);
    for item in drawing.field(c"planSchedules").children() {
        if floor.is_some_and(|id| !item.is(c"levelId", id)) {
            continue;
        }
        let placed = unsafe { placed_bounds(drawing, item) };
        grow(&mut bounds, placed.lo);
        grow(&mut bounds, placed.hi);
    }
    bounds
}

/// # Safety
/// Supply a readable plan and a null or terminated floor ID on the
/// editor thread. No other operation may use the schedule cache.
#[no_mangle]
pub unsafe extern "C" fn drawing_bounds(p: *mut Json, level: *mut i8) -> Bounds {
    let floor = (!level.is_null()).then(|| unsafe { CStr::from_ptr(level) });
    unsafe { drawing_with_schedules(PlanRef::from_raw(p), floor) }
}

/// # Safety
/// Read bounds with the current catalog on the editor thread. The
/// drawing must be editable and independent of the schedule cache.
unsafe fn new_plan_schedule<'a>(
    drawing: PlanEdit<'a>,
    level: &CStr,
    key: &CStr,
    sum: bool,
) -> Option<PlanEdit<'a>> {
    let source = drawing.view();
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    if library.field(c"schedules").find_id(key).is_null()
        || source.field(c"levels").find_id(level).is_null()
        || source.field(c"planSchedules").count() >= 256
    {
        return None;
    }
    let spec = source.field(c"scheduleSpecs").field(key).duplicate();
    // SAFETY: bounds are read before inserting the new entity.
    let bounds = unsafe { drawing_with_schedules(source, Some(level)) };
    let at = if bounds.valid {
        v(bounds.hi.x + 48., bounds.lo.y)
    } else {
        v(0., 0.)
    };
    let mut item = drawing.into_new_entity(c"planSchedules", Some(level));
    if item.view().is_null() {
        return None;
    }
    item.set_point(c"at", at);
    item.set_text(c"scheduleId", key);
    item.set_number(c"size", 6.);
    item.set_flag(c"sumSimilar", sum);
    if let Some(spec) = spec {
        item.replace(c"spec", spec);
    }
    Some(item)
}

/// # Safety
/// The drawing is editable on the editor thread. Level and schedule
/// IDs are terminated. The returned row belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn plan_schedule(
    p: *mut Json,
    level: *mut i8,
    key: *mut i8,
    sum: bool,
) -> *mut Json {
    if !on_editor_thread() || p.is_null() || key.is_null() || level.is_null() {
        return null_mut();
    }
    // SAFETY: copy names first in case either comes from this tree.
    let (level, key) = unsafe {
        (
            CStr::from_ptr(level).to_owned(),
            CStr::from_ptr(key).to_owned(),
        )
    };
    unsafe { new_plan_schedule(PlanEdit::from_raw(p), &level, &key, sum) }
        .map_or(null_mut(), |mut item| item.as_mut_ptr())
}

fn grid_pos(x: f64) -> i32 {
    clamp(x.round(), -16000000.0, 16000000.0) as i32
}

/// Headings are tinted, and alternate data rows are shaded.
fn row_color(i: i32, last: bool) -> u32 {
    let [r, g, b] = if i < 0 {
        [232, 230, 224]
    } else if !last && i % 2 != 0 {
        [247, 246, 242]
    } else {
        [255; 3]
    };
    u32::from_le_bytes([r, g, b, 0])
}

fn grid_title(t: PlanRef<'_>, first: i32) -> CString {
    let continued = if first != 0 { c" (continued)" } else { c"" };
    let incomplete = if t.flag(c"limited") {
        c" (incomplete)"
    } else {
        c""
    };
    joined_text(2048, &[t.text(c"title"), continued, incomplete])
}

fn grid_label(run: &TextRun<'_>, mut r: tagRECT, s: &CStr, align: i32, pad: i32, upper: bool) {
    if s.is_empty() {
        return;
    }
    let mut w = [0u16; 4096];
    write_wide_label(&mut w, s);
    let n = wide_content(&w).len();
    if upper {
        upper_wide(&mut w[..n]);
    }
    r.left = r.left.saturating_add(pad);
    r.right = r.right.saturating_sub(pad);
    run.fitted(r, &w[..n], align);
}

struct GridFonts {
    regular: UiFont,
    bold: UiFont,
    title: UiFont,
    heading: UiFont,
}

impl GridFonts {
    fn new(px: i32) -> Option<Self> {
        let heading = (f64::from(px) * 0.92).round().max(1.0) as i32;
        let font = |height: i32, weight| UiFont::new(-height, 0, weight, false, false, 4);
        Some(Self {
            regular: font(px, 400)?,
            bold: font(px, 700)?,
            title: font(px * 13 / 10, 700)?,
            heading: font(heading, 700)?,
        })
    }

    fn row(&self, heading: bool, last: bool) -> &UiFont {
        if heading {
            &self.heading
        } else if last {
            &self.bold
        } else {
            &self.regular
        }
    }
}

/// # Safety
/// The drawing thread lends a live DC and a separate, editable table.
/// The placement must remain readable for the duration of layout.
#[no_mangle]
pub unsafe extern "C" fn schedule_draw(
    dc: *mut c_void,
    r: tagRECT,
    t: *mut Json,
    o: *mut Json,
    ink: u32,
    on_sheet: bool,
) {
    let Some(mut dc) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    let (table, item) = unsafe { (PlanEdit::from_raw(t), PlanRef::from_raw(o)) };
    paint_schedule(&mut dc, r, table, item, ink, on_sheet);
}

pub(crate) fn paint_schedule(
    dc: &mut SavedDc,
    r: tagRECT,
    mut table: PlanEdit<'_>,
    item: PlanRef<'_>,
    ink: u32,
    on_sheet: bool,
) {
    if !dc.visible(r) {
        return;
    }
    let grid = table_grid(&mut table, item, on_sheet);
    draw_table(dc, r, table.view(), &grid, ink);
}

fn draw_table(dc: &mut SavedDc, r: tagRECT, t: PlanRef<'_>, g: &Grid, ink: u32) {
    let scale = (f64::from(r.right) - f64::from(r.left)) / g.extent().x;
    let sy = (f64::from(r.bottom) - f64::from(r.top)) / g.h;
    let px = clamp((g.size * scale.min(sy)).round(), 1.0, 2048.0) as i32;
    let Some(fonts) = GridFonts::new(px) else {
        return;
    };
    if !dc.clip(r) {
        return;
    }
    dc.transparent();
    let mut start = g.first;
    for k in 0..g.blocks {
        let left = f64::from(r.left) + (g.w + g.gap) * scale * f64::from(k);
        let mut end = (start + g.per).min(g.end);
        if g.totals && k + 1 < g.blocks && end == g.end {
            end -= 1;
        }
        let title = tagRECT {
            left: grid_pos(left),
            top: r.top,
            right: grid_pos(left + g.w * scale),
            bottom: grid_pos(f64::from(r.top) + g.title * sy),
        };
        if k == 0 && g.title > 0.0 && px >= 3 {
            if let Some(mut run) = dc.font(&fonts.title) {
                run.style(ink, 0, None);
                grid_label(&run, title, &grid_title(t, start), 1, 0, true);
            }
        }
        let block = GridBlock {
            g,
            t,
            fonts: &fonts,
            ink,
            start,
            count: end - start,
            totals: g.totals && k + 1 == g.blocks,
            left,
            top: r.top,
            scale,
            sy,
            px,
        };
        block.draw(dc);
        start = end;
    }
}

/// One column of rows on screen or paper.
struct GridBlock<'a> {
    g: &'a Grid,
    t: PlanRef<'a>,
    fonts: &'a GridFonts,
    ink: u32,
    start: i32,
    count: i32,
    totals: bool,
    left: f64,
    top: i32,
    scale: f64,
    sy: f64,
    px: i32,
}

impl GridBlock<'_> {
    fn draw(&self, dc: &mut SavedDc) {
        let g = self.g;
        let lines = self.count.max(1) + i32::from(self.totals);
        for i in if g.header > 0.0 { -1 } else { 0 }..lines {
            let last = self.totals && i + 1 == lines;
            let y = f64::from(self.top) + (g.title + g.header + g.row * f64::from(i)) * self.sy;
            let row = tagRECT {
                left: grid_pos(self.left),
                top: grid_pos(y),
                right: grid_pos(self.left + g.w * self.scale),
                bottom: grid_pos(y + g.row * self.sy),
            };
            if !dc.visible(row) {
                continue;
            }
            dc.rectangle(
                tagRECT {
                    bottom: row.bottom + 1,
                    ..row
                },
                self.ink,
                row_color(i, last),
            );
            let Some(mut run) = dc.font(self.fonts.row(i < 0, last)) else {
                continue;
            };
            run.style(self.ink, 0, None);
            if self.count == 0 && i == 0 && !last {
                grid_label(&run, row, c"No items", 1, 0, false);
                continue;
            }
            let cells = if last {
                self.t.field(c"totals")
            } else {
                self.t.field(c"rows").at(self.start + i)
            };
            self.draw_cells(&mut run, row, (i >= 0).then_some(cells));
        }
    }

    /// Draw the cells of one row, or the headings.
    fn draw_cells(&self, run: &mut TextRun<'_>, row: tagRECT, cells: Option<PlanRef<'_>>) {
        let cols = self.t.field(c"columns").children();
        for (j, (c, x)) in cols.zip(self.g.x.windows(2)).enumerate() {
            let cell = tagRECT {
                left: grid_pos(self.left + self.scale * x[0]),
                top: row.top,
                right: grid_pos(self.left + self.scale * x[1]),
                bottom: row.bottom,
            };
            if j != 0 {
                run.divider(cell.left, row.top, row.bottom, self.ink);
            }
            if self.px < 3 {
                continue;
            }
            let align = match c.text(c"align").to_bytes() {
                b"right" => 2,
                b"center" => 1,
                _ => 0,
            };
            let text = cells.map_or(c.text(c"label"), |cells| cells.at(j as i32).as_text());
            grid_label(run, cell, text, align, self.px / 3, cells.is_none());
        }
    }
}

/// Layout and data for one output pass. The table belongs to a detached
/// cache and all placement coordinates are copied before painting.
pub(crate) struct PlanSchedule<'a> {
    table: PlanRef<'a>,
    grid: Grid,
    at: V,
}

impl PlanSchedule<'_> {
    pub(crate) fn corners(&self) -> [V; 4] {
        let at = self.at;
        let end = add(at, self.grid.extent());
        [at, v(end.x, at.y), end, v(at.x, end.y)]
    }

    pub(crate) fn paint(&self, dc: &mut SavedDc, rect: tagRECT, ink: u32) {
        if dc.visible(rect) {
            draw_table(dc, rect, self.table, &self.grid, ink);
        }
    }

    pub(crate) fn export(self, writer: &mut DxfWriter, ink: u32) {
        write_schedule_rows(writer, self.table, self.at, ink, self.grid);
    }
}

/// # Safety
/// This thread owns the drawing, scene and schedule cache for the plan
/// pass. The output closure only gets the measured, privately held table.
pub(crate) unsafe fn render_plan_schedule(
    drawing: PlanRef<'_>,
    item: PlanRef<'_>,
    output: impl for<'a> FnOnce(PlanSchedule<'a>),
) {
    // SAFETY: the exclusive cache is returned after the output finishes
    // only if the current document still owns this revision.
    unsafe {
        with_drawing_cache(|cache| {
            load_table(cache, drawing, item, |mut table| {
                let grid = table_grid(&mut table, item, false);
                let at = item.point(c"at");
                output(PlanSchedule {
                    table: table.view(),
                    grid,
                    at,
                });
            })
        });
    }
}

/// # Safety
/// Lend an exclusive writer and schedule table for the column width cache.
/// The placed schedule is readable throughout the call.
#[no_mangle]
pub unsafe extern "C" fn schedule_dxf(w: *mut DxfWriter, t: *mut Json, o: *mut Json, ink: u32) {
    let Some(writer) = (unsafe { w.as_mut() }) else {
        return;
    };
    let g = unsafe { table_grid(&mut PlanEdit::from_raw(t), PlanRef::from_raw(o), false) };
    let (table, object) = unsafe { (PlanRef::from_raw(t), PlanRef::from_raw(o)) };
    write_schedule_rows(writer, table, object.point(c"at"), ink, g);
}

fn write_schedule_rows(w: &mut DxfWriter, t: PlanRef<'_>, origin: V, ink: u32, g: Grid) {
    let caption = |w: &mut DxfWriter, p: V, s: &CStr, size: f64, align: u32| {
        w.caption(p, s, size, 0., ink, align, 1)
    };
    if g.title > 0.0 {
        let middle = add(origin, v(g.w * 0.5, g.title * 0.5));
        caption(w, middle, &grid_title(t, g.first), g.size * 0.935, 6);
    }
    let n = g.end - g.first;
    let lines = n.max(1) + i32::from(g.totals);
    for i in if g.header > 0.0 { -1 } else { 0 }..lines {
        if !w.ready() {
            break;
        }
        let y = origin.y + g.title + g.header + g.row * f64::from(i);
        let last = g.totals && i + 1 == lines;
        let r = [
            v(origin.x, y),
            v(origin.x + g.w, y),
            v(origin.x + g.w, y + g.row),
            v(origin.x, y + g.row),
        ];
        w.path(&r, true, ink, row_color(i, last), 1.0, 0);
        let middle = y + g.row * 0.5;
        if n == 0 && i == 0 && !last {
            let p = v(origin.x + g.w * 0.5, middle);
            caption(w, p, c"No items", g.size * 0.72, 6);
            continue;
        }
        let cells = if last {
            t.field(c"totals")
        } else {
            t.field(c"rows").at(g.first + i)
        };
        let cols = t.field(c"columns").children();
        for (j, (c, x)) in cols.zip(g.x.windows(2)).enumerate() {
            let (left, right) = (origin.x + x[0], origin.x + x[1]);
            if j != 0 {
                let q = [v(left, y), v(left, y + g.row)];
                w.path(&q, false, ink, u32::MAX, 1.0, 0);
            }
            let (align, x) = match c.text(c"align").to_bytes() {
                b"right" => (2, right - g.size / 3.0),
                b"center" => (6, (left + right) * 0.5),
                _ => (0, left + g.size / 3.0),
            };
            let (text, size) = if i < 0 {
                (c.text(c"label"), 0.66)
            } else {
                (cells.at(j as i32).as_text(), 0.72)
            };
            caption(w, v(x, middle), text, g.size * size, align);
        }
    }
}

/// Filter names as one editable line, while whole names fit.
fn filter_text(items: PlanRef<'_>) -> CString {
    let mut out = Vec::new();
    for item in items.children() {
        let name = item.as_text().to_bytes();
        if out.len() + name.len() + 3 >= 1024 {
            break;
        }
        if !out.is_empty() {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(name);
    }
    CString::new(out).unwrap_or_default()
}

/// Read distinct names from an edited line. A blank line removes the filter.
fn store_filter(spec: &mut PlanEdit<'_>, name: &CStr, line: &CStr) {
    let mut list = ScheduleTree::array();
    for part in line.to_bytes().split(|&b| b == b',') {
        let part = trimmed(part);
        if part.is_empty() || part.len() >= 1024 {
            continue;
        }
        let part = CString::new(part).unwrap_or_default();
        if !holds_text(list.item().view(), &part) {
            push_text(&mut list.edit(), &part);
        }
    }
    if list.item().count() == 0 {
        spec.unset(name);
    } else {
        put_tree(spec, name, list);
    }
}

/// Keep the original column caption and generated draft paths together.
struct ColumnField {
    title: [u16; 256],
    order: CString,
    label: CString,
    total: CString,
}

impl ColumnField {
    fn new(i: usize, label: &CStr) -> Self {
        let name = |kind: &str| CString::new(format!("{kind}{i}")).unwrap_or_default();
        let mut title = [0; 256];
        write_wide(&mut title, label);
        Self {
            title,
            order: name("order"),
            label: name("label"),
            total: name("total"),
        }
    }
}

/// Copy the current state of every column to flat fields for the dialog.
fn load_columns(
    draft: &mut PlanEdit<'_>,
    all: PlanRef<'_>,
    shown: PlanRef<'_>,
) -> Vec<ColumnField> {
    let mut fields = Vec::new();
    for (i, col) in all.children().enumerate() {
        let field = ColumnField::new(i, col.text(c"label"));
        let name = col.text(c"key");
        let position = shown
            .children()
            .position(|c| c.is(c"key", name))
            .map_or(0, |j| j + 1);
        let view = draft.view();
        let spec = view.field(c"spec");
        let mut label = spec.field(c"labels").text(name);
        if label.is_empty() {
            label = col.text(c"label");
        }
        let label = label.to_owned();
        let totals = spec.field(c"totals");
        let total = if totals.is_null() {
            col.flag(c"total")
        } else {
            holds_text(totals, name)
        };
        draft.set_number(&field.order, position as f64);
        draft.set_text(&field.label, &label);
        draft.set_flag(&field.total, total);
        fields.push(field);
    }
    fields
}

/// Build the edited specification. Returns false when every column is hidden.
/// `filters` holds the floor and room lines as they were first shown.
fn store_columns(
    mut draft: PlanEdit<'_>,
    all: PlanRef<'_>,
    fields: &[ColumnField],
    filters: [(&CStr, &CStr); 2],
) -> bool {
    let mut columns = ScheduleTree::array();
    let mut labels = ScheduleTree::object();
    let mut totals = ScheduleTree::array();
    let edited = draft.view();
    for position in 1..=fields.len() {
        for (c, field) in all.children().zip(fields) {
            if edited.num(&field.order) == position as f64 {
                push_text(&mut columns.edit(), c.text(c"key"));
            }
        }
    }
    for (c, field) in all.children().zip(fields) {
        let name = c.text(c"key");
        let label = edited.text(&field.label);
        if !label.is_empty() && !c.is(c"label", label) {
            set_heading(&mut labels.edit(), name, label, None);
        }
        if edited.flag(&field.total) {
            push_text(&mut totals.edit(), name);
        }
    }
    let visible = columns.item().count() != 0;
    let custom = edited.flag(c"custom");
    let title = edited.field(c"spec").field(c"title");
    let title = (!title.is_null()).then(|| title.as_text().to_owned());
    let filters = filters.map(|(name, before)| {
        let line = edited.text(name);
        (name, (line != before).then(|| line.to_owned()))
    });

    let mut spec = draft.field(c"spec");
    if let Some(title) = title {
        set_heading(&mut spec, c"title", &title, Some(c""));
    }
    put_tree(&mut spec, c"columns", columns);
    put_tree(&mut spec, c"labels", labels);
    put_tree(&mut spec, c"totals", totals);
    for (name, line) in filters {
        if let Some(line) = line {
            store_filter(&mut spec, name, &line);
        }
    }
    if custom {
        spec.default_number(c"start", 1.0);
    } else {
        for key in [c"start", c"prefix", c"leadingZero"] {
            spec.unset(key);
        }
    }
    visible
}

fn sort_choices(all: PlanRef<'_>) -> json::Owned {
    let mut tree = json::Owned::empty_array();
    let mut choices = tree.edit();
    let mut add = |id: &CStr, label: &CStr| {
        let mut row = choices.append_object();
        row.set_text(c"id", id);
        row.set_text(c"label", label);
    };
    add(c"", c"Schedule order");
    for c in all.children() {
        add(c.text(c"key"), c.text(c"label"));
    }
    tree
}

fn placement_settings(fields: &mut InspectorFields, on_sheet: bool) {
    let page = wide_str!("Placement");
    fields
        .add(
            page,
            c"display.showTitle",
            wide_str!("Show title"),
            CHECK_BOX,
        )
        .initial(1.);
    if on_sheet {
        let most = f64::from(MAX_SCHEDULE_ROWS);
        fields
            .add(
                page,
                c"display.fontSize",
                wide_str!("Character height"),
                PAPER_HEIGHT,
            )
            .range(9., 4., 144.);
        fields
            .add(page, c"display.w", wide_str!("Table width"), PAPER_LENGTH)
            .range(8., 0.1, 240.);
        fields
            .add(
                page,
                c"display.wrap",
                wide_str!("Wrap at height (0 off)"),
                PAPER_LENGTH,
            )
            .range(0., 0., 240.);
        fields
            .add(
                page,
                c"display.rowFrom",
                wide_str!("Skip first rows"),
                INTEGER,
            )
            .range(0., 0., most);
        fields
            .add(
                page,
                c"display.rowTo",
                wide_str!("Last row (0 to end)"),
                INTEGER,
            )
            .range(0., 0., most);
    } else {
        fields
            .add(page, c"display.size", wide_str!("Text height"), POSITIVE)
            .range(6., 0.125, 480.);
        fields
            .add(
                page,
                c"display.width",
                wide_str!("Width (0 for automatic)"),
                DISTANCE,
            )
            .range(0., 0., 1000000.);
    }
}

fn numbering_settings(fields: &mut InspectorFields) {
    let page = wide_str!("Numbering");
    fields.add(page, c"custom", wide_str!("Use custom numbers"), CHECK_BOX);
    fields.add(page, c"spec.prefix", wide_str!("Prefix"), LABEL);
    fields
        .add(page, c"spec.start", wide_str!("First number"), INTEGER)
        .range(1., 0., 1000000.);
    fields.add(
        page,
        c"spec.leadingZero",
        wide_str!("Leading zero"),
        CHECK_BOX,
    );
}

fn general_settings(all: PlanItem<'_>, title: &CStr, placed: bool) -> InspectorFields {
    let page = wide_str!("General");
    let mut fields = InspectorFields::default();
    fields
        .add(page, c"spec.title", wide_str!("Title"), LABEL)
        .options(title);
    fields.add(page, c"sum", wide_str!("Sum similar rows"), CHECK_BOX);
    fields
        .add(
            page,
            c"spec.headings",
            wide_str!("Column headings"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(page, c"spec.minRows", wide_str!("Minimum rows"), INTEGER)
        .range(0., 0., 200.);
    fields
        .add(page, c"spec.sortBy", wide_str!("Sort by"), CHOICE)
        .items(sort_choices(all.view()));
    fields.add(page, c"spec.sortDesc", wide_str!("Descending"), CHECK_BOX);
    if filter_key(all, FLOOR_KEYS).is_some() {
        fields.add(
            page,
            c"floors",
            wide_str!("Floor names, comma separated"),
            LABEL,
        );
    }
    if filter_key(all, ROOM_KEYS).is_some() {
        fields.add(
            page,
            c"rooms",
            wide_str!("Rooms or locations, comma separated"),
            LABEL,
        );
    }
    let reset: &[u16] = if placed {
        wide_str!("Use schedule defaults")
    } else {
        wide_str!("Reset to original defaults")
    };
    fields.add(page, c"reset", reset, CHECK_BOX);
    fields
}

fn column_settings(fields: &mut InspectorFields, columns: &[ColumnField]) {
    let most = columns.len() as f64;
    for col in columns {
        fields
            .add(
                wide_str!("Order (0 hides a column)"),
                &col.order,
                &col.title,
                INTEGER,
            )
            .range(0., 0., most);
    }
    for col in columns {
        fields.add(wide_str!("Column headings"), &col.label, &col.title, LABEL);
    }
    for col in columns {
        fields.add(
            wide_str!("Calculate totals"),
            &col.total,
            &col.title,
            CHECK_BOX,
        );
    }
}

/// Placement fields edited beside the specification of a placed schedule.
const DISPLAY_KEYS: [&CStr; 8] = [
    c"w",
    c"wrap",
    c"fontSize",
    c"showTitle",
    c"width",
    c"size",
    c"rowFrom",
    c"rowTo",
];

/// Everything Windows needs is owned by this invocation. No drawing
/// nodes, catalog titles or child pointers live across the inspector.
struct ScheduleForm {
    fields: InspectorFields,
    draft: json::Owned,
    columns: Vec<ColumnField>,
    all: ScheduleTree,
    floors: CString,
    rooms: CString,
    original: PropertyMark,
}

impl ScheduleForm {
    /// # Safety
    /// Capture the editor's current drawing, selection and catalog on
    /// their owner thread. The supplied item may also be a private draft.
    unsafe fn prepare(placed: PlanRef<'_>, key: &CStr, sum: bool) -> Option<Self> {
        let original = unsafe { PropertyMark::capture() }?;
        // SAFETY: gather the form before dispatching any messages.
        let (source, library) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(scene_library().data),
            )
        };
        let def = PlanItem::from_view(library.field(c"schedules").find_id(key));
        if def.is_null() {
            return None;
        }
        let (rows, _) = unsafe { schedule_rows_for(source, key) };
        let mut base = placed.field(c"spec");
        if base.is_null() {
            base = source.field(c"scheduleSpecs").field(key);
        }
        let spec = if base.kind() == OBJECT {
            base.duplicate()?
        } else {
            json::Owned::empty_object()
        };
        let all = available_columns(source, def, rows.item().view(), true);
        let shown = chosen_columns(
            source,
            def,
            rows.item().view(),
            all.item(),
            spec.view(),
            false,
        );
        let floors = filter_text(base.field(c"floors"));
        let rooms = filter_text(base.field(c"rooms"));
        let custom = spec.view().has(c"prefix") || spec.view().has(c"start");
        let mut draft = json::Owned::empty_object();
        let mut edit = draft.edit();
        edit.replace(c"spec", spec);
        edit.set_text(c"floors", &floors);
        edit.set_text(c"rooms", &rooms);
        edit.set_flag(c"sum", sum);
        let mut fields = general_settings(all.item(), def.text(c"title"), !placed.is_null());
        if all.item().children().any(|c| mark_key(c.text(c"key"))) {
            edit.set_flag(c"custom", custom);
            numbering_settings(&mut fields);
        }
        if !placed.is_null() {
            let mut display = json::Owned::empty_object();
            for key in DISPLAY_KEYS {
                display.edit().copy_field(placed, key);
            }
            edit.replace(c"display", display);
            placement_settings(&mut fields, placed.is(c"kind", c"schedule"));
        }
        let columns = load_columns(&mut edit, all.item().view(), shown.item().view());
        column_settings(&mut fields, &columns);
        Some(Self {
            fields,
            draft,
            columns,
            all,
            floors,
            rooms,
            original,
        })
    }

    /// # Safety
    /// The owner is a live editor window or null. An inspector may replace
    /// the document or the selection, including during validation.
    unsafe fn show(mut self, owner: *mut c_void) -> Option<ScheduleChange> {
        let before = self.draft.view().stamp(0);
        let options = Inspector {
            owner,
            ..Default::default()
        };
        let accepted = unsafe {
            self.fields.edit_using(
                wide_str!("Schedule Specification"),
                &mut self.draft,
                options,
            )
        };
        if !accepted || before == self.draft.view().stamp(0) || !unsafe { self.original.current() }
        {
            return None;
        }
        let reset = self.draft.view().flag(c"reset");
        if !reset {
            let filters = [
                (c"floors", self.floors.as_c_str()),
                (c"rooms", self.rooms.as_c_str()),
            ];
            if !store_columns(
                self.draft.edit(),
                self.all.item().view(),
                &self.columns,
                filters,
            ) {
                if !spec_result(false) {
                    unsafe {
                        native_prompt(
                            owner,
                            wide_ptr!("Keep at least one column visible."),
                            wide_ptr!("Schedule Specification"),
                            48,
                        );
                    }
                }
                return None;
            }
        }
        let value = self.draft.view();
        Some(ScheduleChange {
            sum: value.flag(c"sum"),
            spec: if reset {
                None
            } else {
                Some(value.field(c"spec").duplicate()?)
            },
            display: value.field(c"display").duplicate(),
        })
    }
}

struct ScheduleChange {
    sum: bool,
    spec: Option<json::Owned>,
    display: Option<json::Owned>,
}

impl ScheduleChange {
    fn write_spec(&mut self, mut destination: PlanEdit<'_>, key: &CStr) {
        if let Some(spec) = self.spec.take() {
            destination.replace(key, spec);
        } else {
            destination.unset(key);
        }
    }

    fn place(mut self, mut item: PlanEdit<'_>) {
        self.write_spec(item.reborrow(), c"spec");
        if let Some(fields) = self.display {
            item.merge(fields);
        }
        if item.view().num(c"rowTo") <= 0. {
            item.unset(c"rowTo");
        }
        if !item.view().is(c"kind", c"schedule") && item.view().num(c"width") <= 0. {
            item.unset(c"width");
        }
        item.set_flag(c"sumSimilar", self.sum);
    }

    /// # Safety
    /// Apply to an independently held sheet draft. This thread owns the
    /// live schedule cache. No messages run during measurement.
    unsafe fn sheet(self, mut item: PlanEdit<'_>) {
        self.place(item.reborrow());
        // SAFETY: the cached widths are independent of this private item.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let (title, height) = unsafe {
            with_placed_table(drawing, item.view(), |mut table| {
                let metrics = ScheduleMetrics::new(&mut table);
                (metrics.title().to_owned(), metrics.size(item.view()).y)
            })
        };
        item.set_text(c"title", &title);
        item.set_number(c"h", height);
    }
}

/// # Safety
/// The owner may open a modal inspector on the current editor thread.
/// The supplied draft is private to the calling sheet editor.
pub(crate) unsafe fn sheet_schedule_options(owner: *mut c_void, item: &mut json::Owned) -> bool {
    let value = item.view();
    let Some(form) = (unsafe {
        ScheduleForm::prepare(value, value.text(c"scheduleId"), value.flag(c"sumSimilar"))
    }) else {
        return false;
    };
    let Some(change) = (unsafe { form.show(owner) }) else {
        return false;
    };
    unsafe {
        change.sheet(item.edit());
    }
    true
}

/// # Safety
/// The editor and optional owner are live. The key is copied before
/// dispatch because its original storage might be replaced by the dialog.
unsafe fn schedule_defaults(owner: *mut c_void, key: CString, sum: bool) -> Option<bool> {
    let form = unsafe { ScheduleForm::prepare(PlanRef::empty(), &key, sum) }?;
    let mut change = unsafe { form.show(owner) }?;
    // SAFETY: the form revalidated the drawing, view and selection.
    let mut current = unsafe { PlanEdit::from_raw(plan()) };
    change.write_spec(current.ensure_object(c"scheduleSpecs"), &key);
    unsafe {
        changed(true);
    }
    Some(change.sum)
}

/// # Safety
/// This is an editor command. A live plan schedule is identified by
/// membership and re-resolved before any fields are written.
unsafe fn plan_schedule_options(
    owner: *mut c_void,
    identity: *mut Json,
    key: &CStr,
    sum: bool,
) -> Option<bool> {
    let current = unsafe { PlanRef::from_raw(plan()) };
    let row = DrawingRow::capture(current, c"planSchedules", identity)?;
    let item = current.field(c"planSchedules").resolve_child(identity);
    let form = unsafe { ScheduleForm::prepare(item, key, sum) }?;
    let change = unsafe { form.show(owner) }?;
    let sum = change.sum;
    // SAFETY: look up the original row only through the current root.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let index = row.locate(drawing.view())?;
    change.place(drawing.field(c"planSchedules").at(index));
    Some(sum)
}

/// # Safety
/// The owner is live on the editor thread. A detached native item
/// belongs to the caller for the whole modal call. Drawing rows are
/// never dereferenced by identity after Windows has handled messages.
unsafe fn native_schedule_options(
    owner: *mut c_void,
    identity: *mut Json,
    key: CString,
    sum: bool,
) -> Option<bool> {
    if identity.is_null() {
        return unsafe { schedule_defaults(owner, key, sum) };
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if drawing
        .field(c"planSchedules")
        .child_index(identity)
        .is_some()
    {
        return unsafe { plan_schedule_options(owner, identity, &key, sum) };
    }
    let slot = SheetItem::find(drawing.field(c"layout"), identity);
    // SAFETY: the item is live on entry, whether placed or detached.
    let placed = unsafe { PlanRef::from_raw(identity) };
    let before = placed.stamp(0);
    let form = unsafe { ScheduleForm::prepare(placed, &key, sum) }?;
    let change = unsafe { form.show(owner) }?;
    let sum = change.sum;
    if let Some(slot) = slot {
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let current = slot.edit(drawing.field(c"layout"));
        if current.view().as_ptr() != identity || current.view().stamp(0) != before {
            return None;
        }
        // Measure against a detached copy to avoid overlapping the
        // layout edit with a fresh read of the active plan.
        let mut copy = current.view().duplicate()?;
        unsafe {
            change.sheet(copy.edit());
        }
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        if !slot.edit(drawing.field(c"layout")).replace_contents(copy) {
            return None;
        }
    } else {
        // SAFETY: callers retain independent drafts across the dialog.
        let current = unsafe { PlanEdit::from_raw(identity) };
        if current.view().stamp(0) != before {
            return None;
        }
        if current.view().is(c"kind", c"schedule") {
            unsafe {
                change.sheet(current);
            }
        } else {
            change.place(current);
        }
    }
    Some(sum)
}

/// # Safety
/// The key is terminated and the writable sum flag is independent of
/// the drawing and lives through the dialog. The item is a placed
/// schedule, a caller-owned draft that remains live, or null.
#[no_mangle]
pub unsafe extern "C" fn schedule_options(
    h: *mut c_void,
    item: *mut Json,
    key: *mut i8,
    sum: *mut bool,
) -> bool {
    if !on_editor_thread() || key.is_null() || sum.is_null() {
        return false;
    }
    let (key, initial) = unsafe { (CStr::from_ptr(key).to_owned(), sum.read()) };
    let Some(value) = (unsafe { native_schedule_options(h, item, key, initial) }) else {
        return false;
    };
    unsafe {
        sum.write(value);
    }
    true
}

/// # Safety
/// Open a property inspector on the editor thread. Match the selection
/// against this drawing before reading even the schedule ID.
pub(crate) unsafe fn edit_plan_schedule(identity: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let item = drawing.field(c"planSchedules").resolve_child(identity);
    if !item.has(c"scheduleId") || !item.has(c"at") {
        return false;
    }
    let key = item.text(c"scheduleId").to_owned();
    let sum = item.flag(c"sumSimilar");
    if unsafe { plan_schedule_options(app().main.get(), identity, &key, sum) }.is_some() {
        unsafe {
            changed(true);
        }
    }
    true
}

/// # Safety
/// The item is a live placed schedule or an independent native draft
/// valid until the call returns.
#[no_mangle]
pub unsafe extern "C" fn schedule_specification(o: *mut Json) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    if unsafe { edit_plan_schedule(o) } {
        return true;
    }
    let item = unsafe { PlanRef::from_raw(o) };
    if !item.has(c"scheduleId") || !item.has(c"at") {
        return false;
    }
    let key = item.text(c"scheduleId").to_owned();
    let sum = item.flag(c"sumSimilar");
    if unsafe { native_schedule_options(app().main.get(), o, key, sum) }.is_some() {
        unsafe {
            changed(true);
        }
    }
    true
}

pub(crate) struct ScheduleChoice {
    pub(crate) key: CString,
    pub(crate) sum: bool,
}

impl ScheduleChoice {
    fn form(library: PlanRef<'_>, sum: bool) -> (InspectorFields, json::Owned) {
        let schedules = library.field(c"schedules");
        let mut choices = json::Owned::empty_array();
        for schedule in schedules.children() {
            let mut rows = choices.edit();
            let mut row = rows.append_object();
            row.set_text(c"label", schedule.text(c"title"));
            row.set_text(c"id", schedule.id());
        }
        let mut draft = json::Owned::empty_object();
        draft.edit().set_text(c"schedule", schedules.at(0).id());
        draft.edit().set_flag(c"sum", sum);
        let page = wide_str!("Schedule");
        let mut fields = InspectorFields::default();
        fields
            .add(page, c"schedule", wide_str!("Schedule"), CHOICE)
            .items(choices);
        fields.add(page, c"sum", wide_str!("Sum similar rows"), CHECK_BOX);
        fields
            .add(page, c"note", wide_str!("Page flow"), READ_FIELD)
            .options(c"Long schedules wrap into columns and continue on the next page.");
        (fields, draft)
    }

    /// # Safety
    /// The owner is a live editor window. Do not lend a catalog row
    /// across the modal settings dialog. Look up the chosen ID again.
    pub(crate) unsafe fn pick(owner: *mut c_void, sum: bool) -> Option<Self> {
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let (mut fields, mut draft) = Self::form(library, sum);
        let options = Inspector {
            owner,
            ..Default::default()
        };
        if !unsafe { fields.edit_using(wide_str!("Add Schedule"), &mut draft, options) } {
            return None;
        }
        let key = draft.view().text(c"schedule");
        let catalog = unsafe { PlanRef::from_raw(scene_library().data) };
        let found = catalog.field(c"schedules").find_id(key);
        if found.is_null() {
            return None;
        }
        Some(Self {
            key: found.id().to_owned(),
            sum: draft.view().flag(c"sum"),
        })
    }

    pub(crate) fn apply(&self, mut item: PlanEdit<'_>) {
        if !item.view().is(c"scheduleId", &self.key) {
            for key in [c"spec", c"rowFrom", c"rowTo"] {
                item.unset(key)
            }
        }
        item.set_text(c"scheduleId", &self.key);
        item.set_flag(c"sumSimilar", self.sum);
    }
}

/// # Safety
/// The caller lends a live owner and an independent, writable sum flag
/// for the modal call. The returned ID belongs to the current catalog.
#[no_mangle]
pub unsafe extern "C" fn choose_schedule(h: *mut c_void, sum: *mut bool) -> *mut i8 {
    if !on_editor_thread() || sum.is_null() {
        return null_mut();
    }
    let Some(choice) = (unsafe { ScheduleChoice::pick(h, sum.read()) }) else {
        return null_mut();
    };
    let schedules = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"schedules");
    let row = schedules.find_id(&choice.key);
    if row.is_null() {
        return null_mut();
    }
    unsafe { sum.write(choice.sum) };
    row.id().as_ptr().cast_mut()
}

#[derive(Clone, Copy)]
pub(crate) enum TableSizing {
    New,
    Fit,
    Contents,
}

/// # Safety
/// Only the editor thread may load a schedule or fill its width cache.
/// The item is an independent draft outside the live drawing and cache.
pub(crate) unsafe fn measure_schedule(mut item: PlanEdit<'_>, sizing: TableSizing) -> bool {
    if matches!(sizing, TableSizing::Fit) {
        item.unset(c"w")
    }
    // SAFETY: finish using this cached table before the next request
    // or UI event, neither of which occurs while calculating dimensions.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some((title, width, height)) = (unsafe {
        with_placed_table(drawing, item.view(), |table| {
            table_measurements(table, item.view(), sizing)
        })
    }) else {
        return false;
    };
    item.set_text(c"title", &title);
    if let Some(width) = width {
        item.set_number(c"w", width);
    }
    item.set_number(c"h", height);
    true
}

fn table_measurements(
    mut table: PlanEdit<'_>,
    item: PlanRef<'_>,
    sizing: TableSizing,
) -> Option<(CString, Option<f64>, f64)> {
    if table.view().is_null() || table.view().flag(c"limited") {
        return None;
    }
    let widths = column_widths(&mut table);
    let grid = layout_grid(&widths, table.view(), item, true);
    let extent = grid.extent();
    let (width, height) = match sizing {
        TableSizing::New => (Some(extent.x), extent.y),
        TableSizing::Contents => (None, extent.y),
        TableSizing::Fit => {
            if grid.blocks <= 0 {
                return None;
            }
            let width = (extent.x - 0.25 * f64::from(grid.blocks - 1)) / f64::from(grid.blocks);
            let width = clamp(width, 0.1, 240.);
            let mut draft = item.duplicate()?;
            draft.edit().set_number(c"w", width);
            (
                Some(width),
                layout_grid(&widths, table.view(), draft.view(), true)
                    .extent()
                    .y,
            )
        }
    };
    Some((table.view().text(c"title").to_owned(), width, height))
}

#[test]
fn schedule_edits_keep_row_limits_only_for_the_same_schedule() {
    let catalog = json::Owned::from_bytes(
        br#"{"schedules":[{"id":"windows","title":"Windows"},{"id":"doors","title":"Doors"}]}"#,
    )
    .unwrap();
    let (fields, draft) = ScheduleChoice::form(catalog.view(), true);
    std::mem::drop(catalog);
    assert!(draft.view().is(c"schedule", c"windows") && draft.view().flag(c"sum"));
    assert_eq!(fields.entry(0).unwrap().3, 2);
    let mut item =
        json::Owned::from_bytes(br#"{"scheduleId":"windows","spec":{},"rowFrom":4,"rowTo":11}"#)
            .unwrap();
    ScheduleChoice {
        key: c"windows".to_owned(),
        sum: false,
    }
    .apply(item.edit());
    assert_eq!(item.view().num(c"rowFrom"), 4.);
    assert!(item.view().has(c"spec"));
    ScheduleChoice {
        key: c"doors".to_owned(),
        sum: true,
    }
    .apply(item.edit());
    for key in [c"spec", c"rowFrom", c"rowTo"] {
        assert!(!item.view().has(key))
    }
    assert!(item.view().flag(c"sumSimilar"))
}

struct ScheduleOption {
    key: CString,
    label: Vec<u16>,
}

struct ScheduleDialog {
    table: json::Owned,
    choices: Vec<ScheduleOption>,
    index: usize,
    layout: DialogFrame,
    objects: Option<Vec<Option<DrawingRow>>>,
    locate: Option<DrawingRow>,
    drawing: Option<DrawingMark>,
}

const SCHEDULE_LIMIT: usize = 64;
thread_local! {
    static SUMMED:std::cell::Cell<[bool;SCHEDULE_LIMIT]>=const{std::cell::Cell::new([false;SCHEDULE_LIMIT])};
}

fn sum_choice(index: usize) -> bool {
    SUMMED.get().get(index).copied().unwrap_or(false)
}
fn remember_sum(index: usize, value: bool) {
    let mut choices = SUMMED.get();
    if let Some(choice) = choices.get_mut(index) {
        *choice = value;
        SUMMED.set(choices);
    }
}

fn schedule_label(title: &CStr) -> Vec<u16> {
    let mut out = [0; 512];
    write_wide_label(&mut out, title);
    let len = wide_content(&out).len();
    out[..=len].to_vec()
}

fn schedule_columns_for(table: PlanRef<'_>) -> Vec<ReportColumn<'_>> {
    let rows = table.field(c"rows");
    let totals = table.field(c"totals");
    table
        .field(c"columns")
        .children()
        .enumerate()
        .map(|(i, col)| {
            let j = i as i32;
            let title = col.text(c"label");
            let mut width = paper_width(title, true, false) * 14. + 26.;
            for row in rows.children() {
                width = width.max(paper_width(row.at(j).as_text(), false, false) * 13. + 22.);
            }
            if !totals.is_null() {
                width = width.max(paper_width(totals.at(j).as_text(), true, false) * 13. + 22.);
            }
            let align = match col.text(c"align").to_bytes() {
                b"right" => ColumnAlign::Right,
                b"center" => ColumnAlign::Center,
                _ => ColumnAlign::Left,
            };
            ReportColumn {
                title,
                width: clamp(width, 60., 540.) as i32,
                align,
            }
        })
        .collect()
}

fn report_status(table: PlanRef<'_>) -> Vec<u16> {
    let rows = table.field(c"rows").count();
    if table.flag(c"limited") {
        return wide_str!("Incomplete schedule. Reduce the number of rows or columns.").to_vec();
    }
    if rows == 0 {
        return wide_str!("No items in this schedule.").to_vec();
    }
    let columns = table.field(c"columns").count();
    let suffix = if rows == 1 { "" } else { "s" };
    format!("{rows} row{suffix}     {columns} columns")
        .encode_utf16()
        .chain([0])
        .collect()
}

fn display_schedule(
    window: DialogWindow<'_>,
    list: ReportList<'_>,
    table: PlanRef<'_>,
    key: Option<&CStr>,
    custom: bool,
) -> Option<()> {
    let _redraw = list.refill()?;
    let label = schedule_label(table.text(c"title"));
    if key.is_some() {
        let mut caption: Vec<_> = "Schedules - ".encode_utf16().collect();
        caption.extend(label);
        window.title(&caption);
    } else {
        window.title(&label);
    }
    if !list.live() {
        return None;
    }
    let columns = schedule_columns_for(table);
    if !list.measured_columns(&columns, table.option(c"headings", true)) {
        return None;
    }
    let rows = table.field(c"rows");
    let totals = table.field(c"totals");
    let mut value = [0; 4096];
    for (index, row) in rows
        .children()
        .chain((!totals.is_null()).then_some(totals))
        .enumerate()
    {
        if columns.is_empty() {
            break;
        }
        write_wide_label(&mut value, row.at(0).as_text());
        let target = list.insert_row(index as i32, &value, None)?;
        for col in 1..columns.len() {
            if !list.live() {
                return None;
            }
            write_wide_label(&mut value, row.at(col as i32).as_text());
            list.set_cell(target, col as i32, &value);
        }
    }
    window.child_text(17, &report_status(table));
    if key.is_some_and(|key| {
        matches!(
            key.to_bytes(),
            b"hvac-schedule" | b"plumbing-fixture-schedule"
        )
    }) {
        window.show_child(21);
    } else {
        window.hide_child(21);
    }
    let complete = !table.flag(c"limited");
    for id in [13, 14, 18, 19] {
        window.enable_child(id, complete);
    }
    if key.is_some() {
        window.enable_child(15, custom);
    }
    window.enable_child(20, complete && rows.count() > 0);
    list.live().then_some(())
}

fn schedule_filename(title: &CStr) -> Vec<u16> {
    let mut name = [0; 1024];
    write_wide(&mut name, title);
    let mut file = wide_content(&name).to_vec();
    for unit in &mut file {
        if *unit < 128 && br#"\/:*?"<>|"#.contains(&(*unit as u8)) {
            *unit = 32;
        }
    }
    file.extend(".csv".encode_utf16());
    file
}

#[test]
fn schedule_name_keeps_room_for_the_extension() {
    let long = CString::new("a".repeat(1023)).unwrap();
    assert_eq!(schedule_filename(&long).len(), 1027);
    assert_eq!(
        String::from_utf16(&schedule_filename(c"House: A/B")).unwrap(),
        "House  A B.csv"
    );
}

/// # Safety
/// The table belongs to the modal form and cannot be replaced during
/// the nested file picker. Validate the window before showing errors.
unsafe fn export_schedule(window: DialogWindow<'_>, table: PlanRef<'_>) {
    let h = window.handle;
    let name = schedule_filename(table.text(c"title"));
    // SAFETY: the request owns the filename. No window fields are borrowed.
    let Some(path) = (unsafe { choose_file(&name, true, "csv", "CSV files (*.csv)\0*.csv\0") })
    else {
        return;
    };
    let ok = StagedFile::create(&path)
        .is_some_and(|file| file.write_with(|mut out| write_schedule(&mut out, table).is_ok()));
    if !ok && window.is_live() {
        unsafe {
            native_prompt(
                h,
                wide_ptr!("Could not write the complete schedule."),
                wide_ptr!("Schedules"),
                48,
            );
        }
    }
}

/// # Safety
/// The form pins its table and all column headings until the modal
/// printer returns, even if the original window has closed.
unsafe fn print_schedule(window: DialogWindow<'_>, table: PlanRef<'_>) {
    let h = window.handle;
    let show = table.option(c"headings", true);
    let headers: Vec<_> = table
        .field(c"columns")
        .children()
        .map(|col| if show { col.text(c"label") } else { c"" })
        .collect();
    let mut title = [0; 512];
    write_wide(&mut title, table.text(c"title"));
    if !print_rows(
        h,
        &title,
        &headers,
        table.field(c"rows"),
        table.field(c"totals"),
    ) && window.is_live()
    {
        native_prompt(
            h,
            wide_ptr!("Could not print the schedule."),
            wide_ptr!("Schedules"),
            48,
        );
    }
}

/// # Safety
/// The caller owns a live schedule window on the editor thread. Snapshot
/// the layout and key before opening the modal destination picker.
unsafe fn send_schedule(window: DialogWindow<'_>, key: &CStr, sum: bool) -> bool {
    let h = window.handle;
    let Some(mark) = (unsafe { DocumentMark::capture() }) else {
        return false;
    };
    let mut layout = unsafe { PlanRef::from_raw(plan()) }
        .field(c"layout")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let pages = layout.view().field(c"sheets");
    let mut index = -1;
    if pages.count() != 0 {
        let mut choices = vec![ListChoice::new(
            c"New sheet",
            c"Add pages at the end of the set",
            0,
            true,
        )];
        for (i, page) in pages.children().enumerate() {
            choices.push(ListChoice::new(
                page.text(c"name"),
                page.text(c"number"),
                i as i32 + 1,
                true,
            ));
        }
        let prompt = ChoicePrompt::new(
            wide_str!("Send Schedule to Layout"),
            choices,
            0,
            wide_str!("Place"),
        );
        let which = unsafe { prompt.show(h) };
        if which < 0 || !window.is_live() || !unsafe { mark.current() } {
            return false;
        }
        index = which - 1;
    }
    if !unsafe { add_sheet_schedule(layout.edit(), index, key, sum) } {
        unsafe {
            native_prompt(h,wide_ptr!("The schedule does not fit in this sheet set. Try a larger paper size or fewer columns."),wide_ptr!("Schedules"),48)
        };
        return false;
    }
    if !window.is_live() || !unsafe { mark.current() } {
        return false;
    }
    unsafe { PlanEdit::from_raw(plan()) }.replace(c"layout", layout);
    unsafe { changed(true) };
    true
}

impl ScheduleDialog {
    fn report(table: json::Owned) -> Self {
        Self {
            table,
            choices: Vec::new(),
            index: 0,
            layout: DialogFrame::default(),
            objects: None,
            locate: None,
            drawing: DrawingMark::capture(),
        }
    }

    fn catalog(defs: PlanRef<'_>, key: &CStr) -> Option<Self> {
        let choices: Vec<_> = defs
            .children()
            .take(SCHEDULE_LIMIT)
            .map(|row| ScheduleOption {
                key: row.id().to_owned(),
                label: schedule_label(row.text(c"title")),
            })
            .collect();
        let index = choices
            .iter()
            .rposition(|option| option.key.as_c_str() == key)
            .unwrap_or(0);
        if choices.is_empty() {
            return None;
        }
        Some(Self {
            choices,
            index,
            ..Self::report(json::Owned::empty_object())
        })
    }

    /// # Safety
    /// The original window and report control belong to this form.
    /// Refresh from the current drawing before delivering any messages.
    unsafe fn refresh(&mut self, window: DialogWindow<'_>, list: ReportList<'_>) -> Option<()> {
        let key = self.choices.get(self.index).map(|c| c.key.as_c_str());
        let mut custom = false;
        if let Some(key) = key {
            if !self.drawing?.same_drawing() {
                return None;
            }
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            custom = drawing.field(c"scheduleSpecs").has(key);
            let sum = sum_choice(self.index);
            self.table =
                unsafe { current_table(drawing, key, PlanRef::empty(), sum) }.into_owned()?;
            self.drawing = DrawingMark::capture();
            window.check(11, sum);
        }
        display_schedule(window, list, self.table.view(), key, custom)
    }

    /// # Safety
    /// Reacquire the selected object through its owner on the editor
    /// thread. A total row or a stale object never enables navigation.
    unsafe fn select(&mut self, window: DialogWindow<'_>, index: Option<i32>, open: bool) {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        self.locate = index
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| self.objects.as_ref()?.get(i).copied().flatten())
            .filter(|row| row.locate(drawing).is_some());
        window.enable_child(18, self.locate.is_some());
        if open && self.locate.is_some() {
            window.end_with(18);
        }
    }

    /// # Safety
    /// Only run for the registered schedule resource. Recursive sends
    /// may close the dialog but cannot re-enter this mutable state.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        let h = window.handle;
        if msg == 272 {
            static CONTROLS: [DialogAnchor; 11] = [
                DialogAnchor {
                    id: 12,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 13,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 14,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 15,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 16,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 17,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 20,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 18,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 19,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 21,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
            ];
            self.layout = unsafe { dialog_layout(h, &CONTROLS) };
            let Some(list) = (unsafe { ReportList::attach(window, 16) }) else {
                window.end(false);
                return 1;
            };
            list.configure();
            if self.choices.is_empty() {
                for id in [10, 11, 12, 15, 18, 19] {
                    window.hide_child(id);
                }
                if unsafe { self.refresh(window, list) }.is_none() {
                    window.end(false);
                    return 1;
                }
                if let Some(objects) = &self.objects {
                    list.single_selection(true);
                    window.child_text(18, wide_str!("Find in Plan"));
                    window.show_child(18);
                    if !objects.is_empty() {
                        list.select(0);
                    }
                    unsafe {
                        self.select(window, list.selected(), false);
                    }
                }
                window.focus_child(16);
                return 0;
            }
            let labels = self.choices.iter().map(|c| c.label.as_slice());
            if window.combo(10, labels, self.index as i32).is_none()
                || unsafe { self.refresh(window, list) }.is_none()
            {
                window.end(false);
            }
            return 1;
        }
        if unsafe { resize_dialog(h, self.layout, msg, wp, lp) } {
            return 1;
        }
        if !matches!(msg, 78 | 273) {
            return 0;
        }
        let Some(list) = (unsafe { ReportList::attach(window, 16) }) else {
            return 0;
        };
        if msg == 78 {
            if self.objects.is_none() {
                return 0;
            }
            // SAFETY: check the sender and notification before copying
            // either a header or an item activation from WM_NOTIFY.
            let (index, open) = match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => (list.selected(), false),
                Some(ReportEvent::Return) => (list.selected(), true),
                Some(ReportEvent::Click {
                    row, twice: true, ..
                }) => (Some(row), true),
                _ => return 0,
            };
            unsafe {
                self.select(window, index, open);
            }
            return 1;
        }
        let cmd = (wp & 65535) as i32;
        match cmd {
            1 | 2 => {
                window.end_with(1);
                return 1;
            }
            18 if self.objects.is_some() => {
                unsafe {
                    self.select(window, list.selected(), true);
                }
                return 1;
            }
            13 | 14 | 20 => {
                let table = self.table.view();
                if table.flag(c"limited") {
                    return 1;
                }
                // SAFETY: the form owns its immutable table and is removed
                // from dispatch while a picker or printer pumps messages.
                if cmd == 13 {
                    unsafe {
                        export_schedule(window, table);
                    }
                } else if cmd == 14 {
                    unsafe {
                        print_schedule(window, table);
                    }
                } else {
                    let block = schedule_tsv(table).and_then(|tsv| ClipboardBlock::text(&tsv));
                    if !block.is_some_and(|data| unsafe { data.give_to(h) }) && window.is_live() {
                        unsafe {
                            native_prompt(
                                h,
                                wide_ptr!("Could not copy the table."),
                                wide_ptr!("Copy"),
                                48,
                            );
                        }
                    }
                }
                return 1;
            }
            _ => {}
        }
        let Some(current) = self.choices.get(self.index) else {
            return 0;
        };
        if !self.drawing.is_some_and(DrawingMark::current) {
            window.end(false);
            return 1;
        }
        let key = current.key.as_c_str();
        match cmd {
            10 if (wp >> 16) & 65535 == 1 => {
                let Some(index) = window.combo_index(10).map(|i| i as usize) else {
                    return 0;
                };
                if index >= self.choices.len() {
                    return 0;
                }
                self.index = index;
            }
            11 => remember_sum(self.index, window.checked(11)),
            12 => {
                let Some(sum) =
                    (unsafe { schedule_defaults(h, key.to_owned(), sum_choice(self.index)) })
                else {
                    return 1;
                };
                remember_sum(self.index, sum);
            }
            15 => {
                unsafe { PlanEdit::from_raw(plan()) }
                    .field(c"scheduleSpecs")
                    .unset(key);
                unsafe {
                    changed(true);
                }
            }
            18 if !self.table.view().flag(c"limited") => {
                window.end_with(18);
                return 1;
            }
            19 if !self.table.view().flag(c"limited") => {
                if unsafe { send_schedule(window, key, sum_choice(self.index)) } {
                    window.end_with(19);
                }
                return 1;
            }
            21 if matches!(
                key.to_bytes(),
                b"hvac-schedule" | b"plumbing-fixture-schedule"
            ) =>
            {
                // SAFETY: snapshot the detail table before opening another
                // instance of the same resource. The two states are disjoint.
                let table = unsafe {
                    run_table(
                        PlanRef::from_raw(scene_library().data),
                        PlanRef::from_raw(plan()),
                        None,
                        key == c"hvac-schedule",
                    )
                };
                unsafe {
                    Self::report(table).show(h);
                }
                return 1;
            }
            _ => return 0,
        }
        if window.is_live() && unsafe { self.refresh(window, list) }.is_none() {
            window.end(false);
        }
        1
    }

    /// # Safety
    /// The owner is a live editor window. The returned state has no
    /// outstanding list control or notification borrows.
    unsafe fn show(self, owner: *mut c_void) -> (i64, Self) {
        unsafe { run_form(owner, 210, self, Self::message) }
    }
}

/// # Safety
/// Use on the editor thread with the main window available.
pub(crate) unsafe fn show_owned_report(table: json::Owned) {
    unsafe {
        ScheduleDialog::report(table).show(app().main.get());
    }
}

/// # Safety
/// The caller retains the source table. It only needs to be readable
/// while being copied before the first window message.
#[no_mangle]
pub unsafe extern "C" fn show_report(t: *mut Json) {
    if !on_editor_thread() {
        return;
    }
    if let Some(table) = unsafe { PlanRef::from_raw(t) }.duplicate() {
        unsafe {
            show_owned_report(table);
        }
    }
}

fn report_objects(drawing: PlanRef<'_>, sources: PlanRef<'_>) -> Vec<Option<DrawingRow>> {
    let objects = drawing.field(c"objects");
    sources
        .children()
        .map(|source| {
            let object = objects.find_id(source.id());
            DrawingRow::capture(drawing, c"objects", object.as_ptr().cast_mut())
        })
        .collect()
}

/// # Safety
/// Resolve the target on the editor thread after each operation that
/// may send messages. Never follow an identity stored by a closed form.
unsafe fn find_report_object(target: DrawingRow) {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = target.locate(drawing) else {
        return;
    };
    let level = drawing.field(c"objects").at(index).text(c"levelId");
    let Some(floor) = drawing.field(c"levels").id_index(level) else {
        return;
    };
    let floor_row = drawing.field(c"levels").at(floor);
    let Some(destination) = DrawingRow::capture(drawing, c"levels", floor_row.as_ptr().cast_mut())
    else {
        return;
    };
    let current = |level: i32| {
        // SAFETY: each comparison borrows only the current drawing.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        app().view.get() == PLAN_VIEW
            && app().level.get() == level
            && destination.on_floor(level).locate(drawing) == Some(floor)
            && target.on_floor(level).locate(drawing).is_some()
    };
    unsafe {
        show_view(PLAN_VIEW);
    }
    if !current(app().level.get()) {
        return;
    }
    unsafe {
        change_floor(floor);
    }
    if !current(floor) {
        return;
    }
    unsafe {
        set_tool(SELECT_TOOL);
    }
    if !current(floor) || !workspace_active().is_null() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = target.on_floor(floor).locate(drawing) else {
        return;
    };
    let item = drawing.field(c"objects").at(index);
    let point = item.xy();
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    if !group_locked(library, drawing, c"objects", item) {
        unsafe {
            select_one(item.as_ptr().cast_mut());
        }
        if !current(floor) {
            return;
        }
    }
    app().center.set(point);
    unsafe {
        update_ui();
        redraw();
    }
}

/// # Safety
/// Capture the report and identities on the editor thread. Each
/// cabinet or fixture row points to its first matching object.
pub(crate) unsafe fn show_object_report(key: &CStr) {
    if !on_editor_thread() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let def = PlanItem::from_view(library.field(c"schedules").find_id(key));
    let (sources, limited) = unsafe { schedule_rows_for(drawing, key) };
    let mut spec = json::Owned::empty_object();
    if key == c"cabinet-schedule" {
        spec.edit().set_strings(c"totals", [c"qty"]);
    }
    let Some(mut table) = build_table(
        PlanItem::from_view(drawing),
        def,
        sources.item(),
        spec.view(),
        false,
    )
    .into_owned() else {
        return;
    };
    if limited {
        table.edit().set_flag(c"limited", true);
    }
    let mut dialog = ScheduleDialog::report(table);
    dialog.objects = Some(report_objects(drawing, sources.item().view()));
    std::mem::drop(sources);
    let (result, dialog) = unsafe { dialog.show(app().main.get()) };
    if let (18, Some(target)) = (result, dialog.locate) {
        unsafe {
            find_report_object(target);
        }
    }
}

/// # Safety
/// A non-null key is terminated and readable on entry.
#[no_mangle]
pub unsafe extern "C" fn object_report(key: *mut i8) {
    if !on_editor_thread() || key.is_null() {
        return;
    }
    let key = unsafe { CStr::from_ptr(key) }.to_owned();
    unsafe {
        show_object_report(&key);
    }
}

/// # Safety
/// The active drawing and main window are available on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn schedule_command(cmd: i32) -> bool {
    const KEYS: [&CStr; 6] = [
        c"",
        c"door-schedule",
        c"window-schedule",
        c"room-finish-schedule",
        c"wall-schedule",
        c"note-schedule",
    ];
    if !(SCHEDULES..=SCHED_NOTE).contains(&cmd) {
        return false;
    }
    KEYS.get((cmd - SCHEDULES) as usize)
        .is_some_and(|key| unsafe { show_catalog_schedule(key) })
}

/// # Safety
/// Use the active drawing and catalog on their owner thread. The
/// schedule list and selected key are copied before the dialog opens.
pub(crate) unsafe fn show_catalog_schedule(key: &CStr) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let catalog = unsafe { PlanRef::from_raw(scene_library().data) };
    let Some(dialog) = ScheduleDialog::catalog(catalog.field(c"schedules"), key) else {
        return false;
    };
    let (result, dialog) = unsafe { dialog.show(app().main.get()) };
    if result == 19 {
        unsafe {
            sheet_editor();
        }
    }
    if result != 18 {
        return true;
    }
    let Some(mark) = dialog.drawing.filter(|m| m.current()) else {
        return true;
    };
    let Some(option) = dialog.choices.get(dialog.index) else {
        return true;
    };
    let sum = sum_choice(dialog.index);
    unsafe {
        show_view(PLAN_VIEW);
    }
    if app().view.get() != PLAN_VIEW || !mark.current() {
        return true;
    }
    unsafe {
        set_tool(SELECT_TOOL);
    }
    if !mark.current() || app().view.get() != PLAN_VIEW || !workspace_active().is_null() {
        return true;
    }
    let floor = app().level.get();
    let drawing = unsafe { PlanEdit::from_raw(plan()) };
    let level = drawing.view().field(c"levels").at(floor).id().to_owned();
    let Some(mut placed) = (unsafe { new_plan_schedule(drawing, &level, &option.key, sum) }) else {
        unsafe {
            notice(wide_ptr!("Cannot place another schedule in this plan."));
        }
        return true;
    };
    let identity = placed.as_mut_ptr();
    unsafe {
        select_one(identity);
        changed(true);
    }
    if mark.same_drawing()
        && app().sel.get() == identity
        && !unsafe { PlanRef::from_raw(plan()) }
            .field(c"planSchedules")
            .resolve_child(identity)
            .is_null()
    {
        unsafe {
            zoom_to_selection();
            redraw();
        }
    }
    true
}

/// # Safety
/// A non-null key is terminated and readable on entry.
#[no_mangle]
pub unsafe extern "C" fn open_schedule_key(key: *mut i8) -> bool {
    if !on_editor_thread() || key.is_null() {
        return false;
    }
    let key = unsafe { CStr::from_ptr(key) }.to_owned();
    unsafe { show_catalog_schedule(&key) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_paint_keeps_both_tables_alive_and_keeps_the_newer_cache() {
        with_test_editor(|| {
            let mut model = json::Owned::empty_object();
            // SAFETY: the test owns its thread-local drawing. Each paint
            // gets a different tree. TrialDrawing frees the remaining one.
            unsafe {
                let _trial = TrialDrawing::install(model.edit());
                with_drawing_cache(|mut t| t.set_text(c"mark", c"first"));
                let first = app().doc.get().schedule_cache;
                assert!(!first.is_null());
                with_drawing_cache(|mut held| {
                    assert_eq!(held.as_mut_ptr(), first);
                    assert!(app().doc.get().schedule_cache.is_null());
                    with_drawing_cache(|mut nested| nested.set_text(c"mark", c"second"));
                    assert!(held.view().is(c"mark", c"first"));
                    assert_ne!(app().doc.get().schedule_cache, first);
                });
                with_drawing_cache(|held| assert!(held.view().is(c"mark", c"second")));
            }
        });
    }

    #[test]
    fn stale_or_interrupted_paint_does_not_restore_the_old_cache() {
        with_test_editor(|| {
            let mut model = json::Owned::empty_object();
            // SAFETY: the trial owns all cache roots and no raw cache
            // borrow overlaps the revision change or the interrupted paint.
            unsafe {
                let _trial = TrialDrawing::install(model.edit());
                with_drawing_cache(|mut cache| {
                    cache.set_text(c"mark", c"old");
                    app().doc.update(|mut doc| {
                        doc.revision = doc.revision.wrapping_add(1);
                        doc
                    });
                });
                assert!(app().doc.get().schedule_cache.is_null());
                let exit = std::panic::catch_unwind(|| {
                    with_drawing_cache(|mut cache| {
                        cache.set_text(c"mark", c"discard");
                        panic!("cancel painting")
                    });
                });
                assert!(exit.is_err());
                assert!(app().doc.get().schedule_cache.is_null());
            }
        });
    }

    #[test]
    fn cached_tables_reuse_exact_inputs_and_evict_older_settings() {
        let mut cache = json::Owned::empty_array();
        let mut entries = cache.edit();
        for i in 0..9 {
            let version = CString::new(format!("{i}")).unwrap();
            let mut row = cache_table(&mut entries, c"doors", &version, ScheduleTree::object);
            row.set_number(c"width", 12.);
            let hit = cache_table(&mut entries, c"doors", &version, || panic!("cache miss"));
            assert_eq!(hit.view().num(c"width"), 12.);
        }
        assert_eq!(entries.view().count(), 8);
        assert!(entries.view().at(0).is(c"signature", c"1"));
        let copy = entries.view().at(0).duplicate().unwrap();
        cache_table(&mut entries, c"windows", c"1", ScheduleTree::object);
        assert!(entries.view().at(0).is(c"signature", c"2"));
        assert!(copy.view().is(c"id", c"doors"));
        assert!(copy.view().is(c"signature", c"1"));
    }

    #[test]
    fn schedule_cache_limits_total_cells_even_below_the_table_count_limit() {
        let mut tables = json::Owned::empty_array();
        let mut entries = tables.edit();
        for version in [c"1", c"2", c"3"] {
            cache_table(&mut entries, c"doors", version, || {
                let mut table = ScheduleTree::object();
                for (key, count) in [(c"columns", 64), (c"rows", 1024)] {
                    let mut data = table.edit();
                    let mut values = data.require_array(key);
                    for _ in 0..count {
                        values.append_object();
                    }
                }
                table
            });
        }
        assert_eq!(entries.view().count(), 2);
        assert!(entries.view().at(0).is(c"signature", c"2"));
        assert!(entries.view().at(1).is(c"signature", c"3"));
    }

    fn cells(table: &ScheduleTree) -> Vec<Vec<String>> {
        table_lines(table.item().view())
            .map(|line| {
                line.children()
                    .map(|c| c.as_text().to_str().unwrap().to_owned())
                    .collect()
            })
            .collect()
    }

    fn doors() -> (ScheduleTree, ScheduleTree) {
        let def = test_tree(
            r#"{"title":"Doors","columns":[{"key":"mark","label":"Mark"},
                {"key":"size","label":"Size"},{"key":"floor","label":"Floor"},
                {"key":"room","label":"Room"},{"key":"area","label":"Area","total":true}],
                "extraColumns":[{"key":"finish","label":"Finish"}]}"#,
        );
        let rows = test_tree(
            r#"[{"mark":"D10","size":"3068","floor":"1","room":"Kitchen / Dining","area":10},
                {"mark":"D2","size":"2868","floor":"2","room":"Den","area":20.126},
                {"mark":"D1","size":"3068","floor":"1","room":"Kitchen / Dining","area":30}]"#,
        );
        (def, rows)
    }

    fn table(spec: &str, sum: bool) -> ScheduleTree {
        let (def, rows) = doors();
        let spec = test_tree(spec);
        let spec = spec.item().view();
        build_table(PlanItem::none(), def.item(), rows.item(), spec, sum)
    }

    #[test]
    fn chosen_columns_sort_naturally_in_both_directions() {
        let spec =
            r#"{"columns":["mark","unknown","mark"],"sortBy":"mark","labels":{"mark":" No. "}"#;
        let up = table(&format!("{spec}}}"), false);
        assert_eq!(cells(&up), [["D1"], ["D2"], ["D10"]]);
        let columns = up.item().item(c"columns");
        assert_eq!(columns.count(), 1);
        assert_eq!(columns.at(0).text(c"label"), c"No.");
        assert_eq!(up.item().text(c"title"), c"Doors");
        let down = table(&format!(r#"{spec},"sortDesc":true}}"#), false);
        assert_eq!(cells(&down), [["D10"], ["D2"], ["D1"]]);
    }

    #[test]
    fn equal_rows_keep_their_order_when_reversed() {
        let rows = test_tree(
            r#"[{"id":"a","n":1},{"id":"b","n":2},{"id":"c","n":1},{"id":"d"},{"id":"e","n":2}]"#,
        );
        let sorted = |descending| {
            let mut list: Vec<_> = rows.item().items().collect();
            sort_table(&mut list, c"n", descending);
            let ids = list.iter().map(|r| r.id().to_str().unwrap());
            ids.collect::<String>()
        };
        assert_eq!(sorted(false), "acbed");
        assert_eq!(sorted(true), "dbeac");
    }

    #[test]
    fn similar_rows_join_their_marks_and_add_their_totals() {
        let grouped = table(r#"{"columns":["mark","size","area"]}"#, true);
        assert_eq!(
            cells(&grouped),
            [
                ["D10, D1", "2", "3068", "40"],
                ["D2", "1", "2868", "20.13"],
                ["TOTAL", "3", "", "60.13"],
            ]
        );
        let columns = grouped.item().item(c"columns");
        let keys: Vec<_> = columns.children().map(|c| c.text(c"key")).collect();
        assert_eq!(keys, [c"mark", c"qty", c"size", c"area"]);
    }

    #[test]
    fn custom_marks_and_blank_rows_follow_the_specification() {
        let t = table(
            r#"{"columns":["mark"],"prefix":"X","start":9,"leadingZero":true,
                "minRows":4,"headings":false,"title":"  Mine "}"#,
            false,
        );
        assert_eq!(cells(&t), [["X09"], ["X10"], ["X11"], [""]]);
        assert_eq!(t.item().text(c"title"), c"Mine");
        assert!(!t.item().option(c"headings", true));
        assert!(t.item().field(c"totals").is_null());
        assert!(t.item().field(c"limited").is_null());
    }

    #[test]
    fn filters_match_whole_names_at_any_part() {
        let names = test_tree(r#"["dining"," Den ","Bath / Hall"]"#);
        let wanted = names.item().view();
        for (room, found) in [
            (c"Kitchen / Dining", true),
            (c"DEN", true),
            (c"Dining Room", false),
            (c"Bath", false),
            (c"Foyer, Bath , Hall", true),
            (c"", false),
            (c" , / ", false),
        ] {
            assert_eq!(match_names(room, wanted), found, "{room:?}");
        }
        assert!(match_names(c"anything", PlanItem::none().view()));
        let t = table(
            r#"{"columns":["mark"],"rooms":["kitchen"],"floors":["1"]}"#,
            false,
        );
        assert_eq!(cells(&t), [["D10"], ["D1"]]);
        let t = table(r#"{"columns":["mark"],"floors":[]}"#, false);
        assert!(cells(&t).is_empty());
    }

    #[test]
    fn empty_names_sort_last_and_bad_text_falls_back_to_bytes() {
        assert_eq!(compare_text(b"", b"", true), Ordering::Equal);
        assert_eq!(compare_text(b"", b"a", true), Ordering::Greater);
        assert_eq!(compare_text(b"a", b"", true), Ordering::Less);
        assert_eq!(compare_text(b"D2", b"d10", true), Ordering::Less);
        assert_eq!(compare_text(b"den", b"DEN", false), Ordering::Equal);
        assert_eq!(compare_text(b"\xff", b"a", true), Ordering::Greater);
        let long = [b'a'; 600];
        assert_eq!(compare_text(&long, &long, false), Ordering::Equal);
        assert_eq!(compare_text(&long, &long[1..], false), Ordering::Greater);
    }

    #[test]
    fn numbers_follow_their_column_format() {
        let show = |n, format| number_text(n, format, PlanItem::none()).text().to_owned();
        assert_eq!(show(2.6, c"count").as_c_str(), c"3");
        assert_eq!(show(2.678, c"").as_c_str(), c"2.68");
        assert_eq!(show(-0.5, c"").as_c_str(), c"-0.5");
        assert_eq!(show(f64::INFINITY, c"length").as_c_str(), c"");
        assert_eq!(show(f64::NAN, c"count").as_c_str(), c"");
    }

    #[test]
    fn device_columns_appear_before_the_total_for_used_floors() {
        let p = test_tree(r#"{"levels":[{"id":"a","name":"Main"},{"id":"b","name":"Attic"}]}"#);
        let def = test_tree(
            r#"{"id":"electrical-schedule","columns":[{"key":"symbol"},{"key":"total"}]}"#,
        );
        let rows = test_tree(r#"[{"level:a":2}]"#);
        let cols = available_columns(p.item().view(), def.item(), rows.item().view(), true);
        let keys: Vec<_> = cols
            .item()
            .children()
            .map(|c| c.text(c"key").to_owned())
            .collect();
        assert_eq!(keys, [c"symbol", c"level:a", c"total"].map(CStr::to_owned));
    }

    #[test]
    fn report_cells_stay_on_one_line_and_never_become_formulas() {
        assert_eq!(report_cell(b"a\tb\r\nc", false), b"a b  c\t\0");
        assert_eq!(report_cell(b"=1", false), b"'=1\t\0");
        assert_eq!(report_cell(b" \t@user", true), b"'  @user\r\n\0");
        assert_eq!(report_cell(b"", true), b"\r\n\0");
        assert_eq!(report_cell(b"a=b", false), b"a=b\t\0");
    }

    #[test]
    fn oversized_reports_fail_and_release_their_text() {
        let mut out = ReportText::default();
        // SAFETY: this report starts empty and is released at the end.
        unsafe {
            append_report_cell(&mut out, b"one", false);
            append_report_cell(&mut out, b"two", true);
            assert_eq!(CStr::from_ptr(out.data), c"one\ttwo\r\n");
            assert_eq!(out.size, 9);
            let large = vec![b'x'; REPORT_BYTES - 12];
            append_report_cell(&mut out, &large, true);
        }
        assert!(out.failed && out.data.is_null() && out.size == 0);
    }

    #[test]
    fn owned_report_keeps_totals_quoting_and_line_endings() {
        let t = test_tree(
            r#"{"columns":[{"label":"Day"},{"label":"Rate"}],"rows":[["Mon\tAM","-1"]],"totals":["Total","=1"]}"#,
        );
        let result = schedule_tsv(t.item().view()).unwrap();
        assert_eq!(
            result.as_bytes(),
            b"Day\tRate\r\nMon AM\t'-1\r\nTotal\t'=1\r\n"
        );
        let mut report = TabbedReport::default();
        report.row([c"old", c"text"]);
        let big = CString::new(vec![b'x'; REPORT_BYTES]).unwrap();
        report.row([&big, c"new"]);
        assert_eq!(report.data.capacity(), 0);
        assert!(report.finish().is_none());
    }

    #[test]
    fn wrapped_grids_keep_a_row_with_the_total() {
        let t = test_tree(r#"{"headings":false,"rows":[[],[],[],[],[],[]],"totals":[]}"#);
        let o = |source: &str| test_tree(source);
        let plain = o(r#"{"fontSize":72,"showTitle":false}"#);
        let g = layout_grid(&[2.0, 3.0], t.item().view(), plain.item().view(), true);
        assert_eq!((g.first, g.end, g.blocks, g.totals), (0, 6, 1, true));
        assert_eq!(g.x, [0.0, 2.0, 5.0]);
        assert_eq!(g.extent().x, 5.0);
        assert!((g.h - 7.0 * 1.85).abs() < 1e-9);
        // Three rows per block fill two blocks, so the total needs a third.
        let wrapped = o(r#"{"fontSize":72,"showTitle":false,"wrap":5.6}"#);
        let g = layout_grid(&[2.0, 3.0], t.item().view(), wrapped.item().view(), true);
        assert_eq!((g.per, g.blocks), (3, 3));
        assert_eq!(g.extent().x, 15.5);
        assert_eq!(g.split(v(10.5, 5.6)), Some((2, 5)));
        assert_eq!(g.split(v(5.5, 5.6)), Some((1, 3)));
        assert_eq!(g.split(v(5.5, 1.9)), None);
        let part = o(r#"{"fontSize":72,"rowFrom":2,"rowTo":4}"#);
        let g = layout_grid(&[1.0], t.item().view(), part.item().view(), true);
        assert_eq!((g.first, g.end, g.totals), (2, 4, false));
    }

    #[test]
    fn filter_lines_round_trip_without_duplicates() {
        let mut spec = test_tree(r#"{"rooms":["Old"]}"#);
        store_filter(&mut spec.edit(), c"rooms", c" Den, Hall,, Den ,Bath / Spa ");
        let rooms = spec.item().field(c"rooms");
        assert_eq!(rooms.count(), 3);
        assert_eq!(filter_text(rooms).as_c_str(), c"Den, Hall, Bath / Spa");
        store_filter(&mut spec.edit(), c"rooms", c" , ");
        assert!(spec.item().field(c"rooms").is_null());
    }

    #[test]
    fn edited_columns_return_to_the_specification() {
        let all = test_tree(
            r#"[{"key":"mark","label":"Mark"},{"key":"size","label":"Size"},
                {"key":"area","label":"Area","total":true}]"#,
        );
        let shown = test_tree(r#"[{"key":"size"},{"key":"mark"}]"#);
        let mut draft = test_tree(
            r#"{"spec":{"prefix":"A","start":3,"labels":{"size":"W x H"}},"floors":"1","rooms":"Den"}"#,
        );
        let view = all.item().view();
        let fields = load_columns(&mut draft.edit(), view, shown.item().view());
        let order: Vec<_> = fields.iter().map(|f| draft.item().num(&f.order)).collect();
        assert_eq!(order, [2.0, 1.0, 0.0]);
        assert_eq!(draft.item().text(c"label1"), c"W x H");
        assert!(draft.item().flag(c"total2"));
        draft.edit().set_number(c"order2", 3.0);
        let filters = [(c"floors", c"1"), (c"rooms", c"Old")];
        assert!(store_columns(draft.edit(), view, &fields, filters));
        let spec = draft.item().field(c"spec");
        let keys: Vec<_> = spec
            .field(c"columns")
            .children()
            .map(|k| k.as_text())
            .collect();
        assert_eq!(keys, [c"size", c"mark", c"area"]);
        assert_eq!(spec.field(c"labels").count(), 1);
        assert_eq!(spec.field(c"labels").text(c"size"), c"W x H");
        assert!(holds_text(spec.field(c"totals"), c"area"));
        assert!(spec.field(c"floors").is_null());
        assert!(holds_text(spec.field(c"rooms"), c"Den"));
        assert!(spec.field(c"prefix").is_null() && spec.field(c"start").is_null());
        for field in &fields {
            draft.edit().set_number(&field.order, 0.0);
        }
        assert!(!store_columns(draft.edit(), view, &fields, filters));
    }
}
