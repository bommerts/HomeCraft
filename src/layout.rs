//! Layout sheets, the drawings placed on them and their default pages.
//!
//! The exported functions keep the native ABI. Every tree pointer they take is
//! null or a live tree, text is terminated, and no tree is edited on another
//! thread. They open a `PlanRef` or `PlanEdit` at that boundary, then pass it to
//! safe code. Raw nodes remain only where another module still needs them, such
//! as the projections behind a plan extent or a schedule size.

use crate::*;
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    ffi::{CStr, CString},
    iter::once,
    ops::RangeInclusive,
};

pub(crate) const MAX_SHEETS: i32 = 128;
const MAX_ITEMS: i32 = 2048;
const MAX_PICTURES: i32 = 256;
const MAX_PICTURE_BYTES: usize = 12 * 1024 * 1024;
const EPSILON: f64 = 1e-6;
const MASTER: &CStr = c"__master__";
/// Where the title block goes. A page can override the project default.
const STRIPS: [&CStr; 4] = [c"none", c"right", c"bottom", c"auto"];

/// Paper names and sizes in inches.
const PAPERS: [(&CStr, f64, f64); 10] = [
    (c"letter", 8.5, 11.0),
    (c"legal", 8.5, 14.0),
    (c"tabloid", 11.0, 17.0),
    (c"arch-c", 18.0, 24.0),
    (c"arch-d", 24.0, 36.0),
    (c"arch-e", 36.0, 48.0),
    (c"a4", 210.0 / 25.4, 297.0 / 25.4),
    (c"a3", 297.0 / 25.4, 420.0 / 25.4),
    (c"a2", 420.0 / 25.4, 594.0 / 25.4),
    (c"a1", 594.0 / 25.4, 841.0 / 25.4),
];
const DEFAULT_PAPER: usize = 4;

/// Files store the name and the native editor uses the position. Keep the
/// existing order and add new scales at the end.
const SCALES: [(&CStr, f64); 21] = [
    (c"1/16", 192.0),
    (c"3/32", 128.0),
    (c"1/8", 96.0),
    (c"3/16", 64.0),
    (c"1/4", 48.0),
    (c"3/8", 32.0),
    (c"1/2", 24.0),
    (c"3/4", 16.0),
    (c"1", 12.0),
    (c"1:200", 200.0),
    (c"1:100", 100.0),
    (c"1:50", 50.0),
    (c"1:20", 20.0),
    (c"1-1/2", 8.0),
    (c"3", 4.0),
    (c"6", 2.0),
    (c"12", 1.0),
    (c"1:10", 10.0),
    (c"1:5", 5.0),
    (c"1:2", 2.0),
    (c"1:1", 1.0),
];
const DEFAULT_SCALE: usize = 4;
const FIRST_METRIC: usize = 9;
const LAST_METRIC: usize = 12;
/// Enlarged detail scales, each ending with full size.
const LARGE_IMPERIAL: RangeInclusive<usize> = 13..=16;
const LARGE_METRIC: RangeInclusive<usize> = 17..=20;

/// Drawing kinds with their display names and layout layers.
const KINDS: [(&CStr, &CStr, &CStr); 13] = [
    (c"plan", c"Plan View", c"views"),
    (c"view3d", c"3D View", c"views"),
    (c"elevation", c"Elevation View", c"views"),
    (c"schedule", c"Schedule", c"schedules"),
    (c"text", c"Text", c"text"),
    (c"image", c"Picture", c"pictures"),
    (c"line", c"Line", c"cad"),
    (c"rect", c"Box", c"cad"),
    (c"circle", c"Circle", c"cad"),
    (c"cloud", c"Revision Cloud", c"cad"),
    (c"dim", c"Dimension", c"dims"),
    (c"callout", c"Callout", c"text"),
    (c"table", c"Layout Table", c"schedules"),
];

// The native dialogs and tests read these tables. They are never written.
#[no_mangle]
pub static paper: [PaperSize; 10] = {
    let mut out = [PaperSize {
        id: StaticText::new(c""),
        w: 0.0,
        h: 0.0,
    }; 10];
    let mut i = 0;
    while i < out.len() {
        let (id, w, h) = PAPERS[i];
        out[i] = PaperSize {
            id: StaticText::new(id),
            w,
            h,
        };
        i += 1;
    }
    out
};
#[no_mangle]
pub static scales: [DrawingScale; SCALES.len()] = {
    let mut out = [DrawingScale {
        name: StaticText::new(c""),
        divisor: 0.0,
    }; SCALES.len()];
    let mut i = 0;
    while i < out.len() {
        let (name, divisor) = SCALES[i];
        out[i] = DrawingScale {
            name: StaticText::new(name),
            divisor,
        };
        i += 1;
    }
    out
};

fn key(name: &CStr) -> *mut i8 {
    name.as_ptr().cast_mut()
}

fn require_kind(target: &mut PlanEdit<'_>, name: &CStr, kind: i32) {
    if target.view().field(name).kind() != kind {
        let value = if kind == ARRAY {
            json::Owned::empty_array()
        } else {
            json::Owned::empty_object()
        };
        target.replace(name, value);
    }
}

fn new_key(item: &mut PlanEdit<'_>) {
    item.set_text(c"id", &entity_name(b'i'))
}

/// Keep a copied section's number bubbles attached to the copied frames.
pub(crate) fn rekey_sheet_items(mut items: PlanEdit<'_>, prefix: u8) {
    let mut moved = HashMap::new();
    for index in 0..items.view().count() {
        let mut item = items.at(index);
        let id = entity_name(prefix);
        if is_detail(item.view()) && !item.view().id().is_empty() {
            moved.insert(item.view().id().to_owned(), id.clone());
        }
        item.set_text(c"id", &id);
    }
    for index in 0..items.view().count() {
        let mut item = items.at(index);
        if let Some(id) = moved.get(item.view().text(c"linkFrame")) {
            item.set_text(c"linkFrame", id);
        }
    }
}

pub(crate) fn section_label(items: PlanRef<'_>, bubble: PlanRef<'_>) -> CString {
    let id = bubble.text(c"linkFrame");
    if id.is_empty() {
        return bubble.text(c"text").to_owned();
    }
    let frame = items.find_id(id);
    if is_detail(frame) {
        detail_number(frame.text(c"detailNumber"))
    } else {
        c"?".to_owned()
    }
}

/// Copy text and its terminator into a native buffer, cutting it to fit.
///
/// # Safety
/// `out` must have room for `capacity` bytes, which cannot be zero.
unsafe fn write_text(out: *mut i8, capacity: usize, text: &CStr) {
    let bytes = text.to_bytes();
    let n = bytes.len().min(capacity - 1);
    std::ptr::copy_nonoverlapping(bytes.as_ptr().cast(), out, n);
    out.add(n).write(0);
}

fn c_string(text: Vec<u8>) -> CString {
    CString::new(text).unwrap_or_default()
}

/// Join text that may have been cut within a character, dropping the parts.
fn join_text(parts: &[&[u8]]) -> CString {
    let joined = parts.concat();
    let valid = joined
        .utf8_chunks()
        .flat_map(|chunk| chunk.valid().bytes())
        .collect();
    c_string(valid)
}

fn cut(text: &CStr, limit: usize) -> &[u8] {
    let bytes = text.to_bytes();
    &bytes[..bytes.len().min(limit)]
}

/// The spaces of the C locale, including the vertical tab.
fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t'..=b'\r')
}

fn after_space(text: &[u8]) -> &[u8] {
    let n = text.iter().take_while(|&&b| is_space(b)).count();
    &text[n..]
}

fn starts_with_ignoring_case(text: &[u8], prefix: &[u8]) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// Read leading digits, stopping at the largest value like `strtol`.
fn leading_number(text: &[u8]) -> Option<(i32, &[u8])> {
    let n = text.iter().take_while(|b| b.is_ascii_digit()).count();
    let (digits, rest) = text.split_at(n);
    let value = digits.iter().fold(0i32, |value, &b| {
        value.saturating_mul(10).saturating_add(i32::from(b - b'0'))
    });
    (n != 0).then_some((value, rest))
}

fn one_of(o: PlanRef<'_>, name: &CStr, options: &[&CStr]) -> bool {
    let value = o.text(name);
    options.iter().any(|&option| option == value)
}

fn kind_is(o: PlanRef<'_>, kinds: &[&CStr]) -> bool {
    one_of(o, c"kind", kinds)
}

fn item_kind(o: PlanRef<'_>) -> Option<&'static CStr> {
    let kind = o.text(c"kind");
    KINDS.iter().map(|k| k.0).find(|&k| k == kind)
}

fn is_master(sheet: PlanRef<'_>) -> bool {
    sheet.is(c"id", MASTER)
}

pub(crate) fn is_two_point(o: PlanRef<'_>) -> bool {
    kind_is(o, &[c"line", c"dim"])
}

fn is_picture(o: PlanRef<'_>) -> bool {
    kind_is(o, &[c"image", c"view3d"])
}

fn scale_position(o: PlanRef<'_>) -> Option<usize> {
    let name = o.text(c"scale");
    SCALES.iter().position(|scale| scale.0 == name)
}

pub(crate) fn scale_of(o: PlanRef<'_>) -> usize {
    scale_position(o).unwrap_or(DEFAULT_SCALE)
}

pub(crate) fn divisor_of(o: PlanRef<'_>) -> f64 {
    SCALES[scale_of(o)].1
}

/// Scales written as inches per foot. The others are metric ratios.
pub(crate) fn imperial_scale(index: usize) -> bool {
    index < FIRST_METRIC || LARGE_IMPERIAL.contains(&index)
}

/// A fixed scale, or none for "auto".
fn chosen_scale(o: PlanRef<'_>) -> Option<usize> {
    (!o.is(c"scale", c"auto")).then(|| scale_of(o))
}

/// The last scale which fits, or the first when none of them do.
pub(crate) fn last_fit(range: RangeInclusive<usize>, fits: impl Fn(f64) -> bool) -> usize {
    let first = *range.start();
    range.rev().find(|&i| fits(SCALES[i].1)).unwrap_or(first)
}

fn metric_plan() -> bool {
    // SAFETY: the current plan is live and only read here.
    unsafe { units(plan()) >= MM }
}

fn middle(b: Bounds) -> V {
    mul(add(b.lo, b.hi), 0.5)
}

fn extent(b: Bounds) -> V {
    sub(b.hi, b.lo)
}

#[no_mangle]
pub unsafe extern "C" fn scale_index(o: *mut Json) -> i32 {
    scale_of(PlanRef::from_raw(o)) as i32
}

fn paper_index(o: PlanRef<'_>) -> Option<usize> {
    let name = o.text(c"paper");
    PAPERS.iter().position(|size| size.0 == name)
}

pub(crate) fn frame_of(layout: PlanRef<'_>, sheet: PlanRef<'_>) -> PaperFrame {
    let defaults = layout.field(c"defaults");
    let (_, short, long) = PAPERS[paper_index(sheet).unwrap_or(DEFAULT_PAPER)];
    let (w, h) = if sheet.is(c"orientation", c"portrait") {
        (short, long)
    } else {
        (long, short)
    };
    let mut frame = PaperFrame {
        w,
        h,
        m: clamp(defaults.number(c"margin", 0.5), 0.1, fmin(w, h) / 6.0),
        right: 0.0,
        bottom: 0.0,
        pad: if fmax(w, h) >= 20.0 { 0.3 } else { 0.2 },
    };
    let strips = if one_of(sheet, c"strip", &STRIPS) {
        sheet
    } else {
        defaults
    };
    if !strips.is(c"strip", c"none") {
        if strips.is(c"strip", c"right")
            || (!strips.is(c"strip", c"bottom") && w >= h && w >= 16.5)
        {
            frame.right = clamp(w * 0.09, 2.25, 3.5);
        } else {
            frame.bottom = clamp(h * 0.115, 0.95, 1.6);
        }
    }
    frame
}

#[no_mangle]
pub unsafe extern "C" fn sheet_frame(layout: *mut Json, sheet: *mut Json) -> PaperFrame {
    frame_of(PlanRef::from_raw(layout), PlanRef::from_raw(sheet))
}

/// The plan position kept by a layer set, copied out of the drawing.
pub(crate) struct SavedPlanView {
    pub(crate) level: CString,
    pub(crate) center: V,
}

impl SavedPlanView {
    /// None when the set or its floor is gone, or no position was saved.
    pub(crate) fn read(drawing: PlanRef<'_>, set: &CStr) -> Option<Self> {
        if set.is_empty() {
            return None;
        }
        let position = PlanPosition::read(drawing.field(c"layerSets").find_id(set))?;
        if drawing.field(c"levels").find_id(&position.level).is_null() {
            return None;
        }
        Some(Self {
            level: position.level,
            center: v(position.center[0], position.center[1]),
        })
    }
}

pub(crate) fn is_detail(o: PlanRef<'_>) -> bool {
    o.is(c"kind", c"plan") && !o.text(c"detailId").is_empty()
}

pub(crate) fn follows_plan(o: PlanRef<'_>) -> bool {
    o.is(c"kind", c"plan") && o.flag(c"followView") && !is_detail(o)
}

/// Copy the current saved position into a linked frame. The copy is what
/// the frame shows if its layer set is later removed.
pub(crate) fn sync_plan_view(o: &mut PlanEdit<'_>, drawing: PlanRef<'_>) -> bool {
    if !follows_plan(o.view()) {
        return false;
    }
    let Some(saved) = SavedPlanView::read(drawing, o.view().text(c"layerSetId")) else {
        return false;
    };
    o.set_text(c"levelId", &saved.level);
    o.set_number(c"cx", saved.center.x);
    o.set_number(c"cy", saved.center.y);
    true
}

/// Stop following the layer set without moving what the frame shows.
pub(crate) fn unlink_plan_view(o: &mut PlanEdit<'_>, drawing: PlanRef<'_>) {
    sync_plan_view(o, drawing);
    o.unset(c"followView");
}

/// Bounds with this middle which contain all of the drawing.
fn extent_about(b: Bounds, center: V) -> Bounds {
    let reach = if b.valid {
        v(
            fmax(fabs(b.lo.x - center.x), fabs(b.hi.x - center.x)),
            fmax(fabs(b.lo.y - center.y), fabs(b.hi.y - center.y)),
        )
    } else {
        v(0.0, 0.0)
    };
    Bounds {
        lo: sub(center, reach),
        hi: add(center, reach),
        valid: true,
    }
}

pub(crate) fn detail_name(def: PlanRef<'_>) -> &CStr {
    let name = def.text(c"name");
    if name.is_empty() {
        c"Detail"
    } else {
        name
    }
}

/// Keep a detail number short enough for its title and callouts.
pub(crate) fn detail_number(text: &CStr) -> CString {
    let text = after_space(text.to_bytes());
    let end = text
        .iter()
        .rposition(|&b| !is_space(b))
        .map_or(0, |i| i + 1);
    join_text(&[&text[..end.min(12)]])
}

/// One past the highest numbered detail in the layout.
pub(crate) fn next_detail_number(layout: PlanRef<'_>) -> CString {
    let last = once(layout.field(c"master"))
        .chain(
            layout
                .field(c"sheets")
                .children()
                .map(|s| s.field(c"items")),
        )
        .flat_map(|items| items.children())
        .filter(|&o| is_detail(o))
        .filter_map(|o| o.text(c"detailNumber").to_str().ok()?.parse::<u32>().ok())
        .filter(|&n| n < 99_999)
        .max()
        .unwrap_or(0);
    c_string((last + 1).to_string().into_bytes())
}

/// Details do not draw a floor, but their frames still name one. Point a
/// frame at the first floor when its own has been deleted.
pub(crate) fn repair_detail_floors(drawing: &mut PlanEdit<'_>) {
    let levels: Vec<CString> = drawing
        .view()
        .field(c"levels")
        .children()
        .map(|level| level.id().to_owned())
        .collect();
    let Some(first) = levels.first() else { return };
    let repair = |mut items: PlanEdit<'_>| {
        for i in 0..items.view().count() {
            let row = items.view().at(i);
            let level = row.text(c"levelId");
            if is_detail(row) && !levels.iter().any(|id| id.as_c_str() == level) {
                items.at(i).set_text(c"levelId", first);
            }
        }
    };
    let mut layout = drawing.field(c"layout");
    repair(layout.field(c"master"));
    let mut sheets = layout.field(c"sheets");
    for i in 0..sheets.view().count() {
        repair(sheets.at(i).into_field(c"items"));
    }
}

/// The least drawing size to make room for. It is a foot, or one inch of
/// paper at the enlarged scales so small details keep small frames.
fn least_extent(divisor: f64) -> f64 {
    fmin(12.0, divisor)
}

fn floor_box(b: Bounds, divisor: f64) -> V {
    let least = least_extent(divisor);
    v(fmax(least, b.hi.x - b.lo.x), fmax(least, b.hi.y - b.lo.y))
}

/// The paper needed for a drawing and the space around it.
pub(crate) fn plan_paper(b: Bounds, divisor: f64) -> V {
    let ext = floor_box(b, divisor);
    v(ext.x / divisor + 0.6, ext.y / divisor + 0.6)
}

fn fits_within(size: V, room: V) -> bool {
    size.x <= room.x + 1e-9 && size.y <= room.y + 1e-9
}

fn floor_space(b: PaperFrame, title: bool) -> V {
    let x = b.m + b.pad;
    let heading = if title { 0.7 } else { 0.0 };
    v(
        b.w - 2.0 * x - b.right,
        fmax(1.0, b.h - 2.0 * x - b.bottom - heading),
    )
}

fn position_plan(
    o: &mut PlanEdit<'_>,
    frame: PaperFrame,
    drawn: Bounds,
    metric: bool,
    scale: Option<usize>,
) {
    let title = o.view().flag(c"showTitle");
    let room = floor_space(frame, title);
    let center = middle(drawn);
    o.set_number(c"cx", center.x);
    o.set_number(c"cy", center.y);
    let scale = scale.unwrap_or_else(|| {
        let range = if metric { FIRST_METRIC..=11 } else { 0..=4 };
        last_fit(range, |divisor| {
            fits_within(plan_paper(drawn, divisor), room)
        })
    });
    let (name, divisor) = SCALES[scale];
    o.set_text(c"scale", name);
    let size = if title {
        let size = plan_paper(drawn, divisor);
        v(fmin(room.x, size.x), fmin(room.y, size.y))
    } else {
        room
    };
    let start = frame.m + frame.pad;
    o.set_xy(add(v(start, start), mul(sub(room, size), 0.5)));
    set_span(o, size);
}

/// # Safety
/// The editor thread owns the drawing. Measure the detached item with
/// the active layer overrides scoped to the measurement.
unsafe fn place_plan(mut item: PlanEdit<'_>, frame: PaperFrame, scale: Option<usize>) {
    sync_plan_view(&mut item, unsafe { PlanRef::from_raw(plan()) });
    let drawn = unsafe { measured_sheet_extent(item.view()) };
    place_measured(&mut item, frame, drawn, metric_plan(), scale);
}

/// Details choose from more scales than floors. A linked frame is sized
/// around the saved center, which it must keep.
fn place_measured(
    item: &mut PlanEdit<'_>,
    frame: PaperFrame,
    drawn: Bounds,
    metric: bool,
    scale: Option<usize>,
) {
    if is_detail(item.view()) {
        let scale = scale.unwrap_or_else(|| {
            let room = floor_space(frame, item.view().flag(c"showTitle"));
            detail_fit(drawn, room, metric)
        });
        position_plan(item, frame, drawn, metric, Some(scale));
    } else if follows_plan(item.view()) {
        let center = v(item.view().num(c"cx"), item.view().num(c"cy"));
        position_plan(item, frame, extent_about(drawn, center), metric, scale);
        item.set_number(c"cx", center.x);
        item.set_number(c"cy", center.y);
    } else {
        position_plan(item, frame, drawn, metric, scale);
    }
}

/// The scales up to one inch per foot or 1:20.
fn standard_scales(metric: bool) -> RangeInclusive<usize> {
    if metric {
        FIRST_METRIC..=LAST_METRIC
    } else {
        0..=FIRST_METRIC - 1
    }
}

/// The largest enlarged scale that fits. Full size is left for the user
/// to choose.
fn enlarged_fit(metric: bool, fits: impl Fn(f64) -> bool) -> Option<usize> {
    let large = if metric { LARGE_METRIC } else { LARGE_IMPERIAL };
    large
        .rev()
        .find(|&i| SCALES[i].1 > 1.0 && fits(SCALES[i].1))
}

/// Enlarge a new detail only while it takes up to a third of the sheet each
/// way, which leaves room to stack others beside it.
pub(crate) fn detail_fit(drawn: Bounds, room: V, metric: bool) -> usize {
    let share = mul(room, 1.0 / 3.0);
    enlarged_fit(metric, |divisor| {
        fits_within(plan_paper(drawn, divisor), share)
    })
    .unwrap_or_else(|| {
        last_fit(standard_scales(metric), |divisor| {
            fits_within(plan_paper(drawn, divisor), room)
        })
    })
}

/// # Safety
/// The page and layout are readable and the item editable on the editor
/// thread. The item cannot alias the active drawing's layer overrides.
#[no_mangle]
pub unsafe extern "C" fn fit_item(layout: *mut Json, s: *mut Json, o: *mut Json) {
    let frame = unsafe { frame_of(PlanRef::from_raw(layout), PlanRef::from_raw(s)) };
    unsafe { place_plan(PlanEdit::from_raw(o), frame, None) };
}

/// # Safety
/// The active drawing is live on the editor thread. Only the detached
/// layout item is changed. Its source level is read before measuring.
unsafe fn floor_view(
    mut item: PlanEdit<'_>,
    frame: PaperFrame,
    level: PlanRef<'_>,
    set: &CStr,
    scale: Option<usize>,
) {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let set = if drawing.field(c"layerSets").find_id(set).is_null() {
        drawing.text(c"activeLayerSet")
    } else {
        set
    };
    item.set_text(c"kind", c"plan");
    item.set_text(c"levelId", level.id());
    item.set_text(c"layerSetId", set);
    item.set_text(c"title", &floor_title(level.text(c"name")));
    item.set_flag(c"generatedTitle", true);
    item.set_flag(c"showTitle", true);
    unsafe { place_plan(item, frame, scale) };
}

/// # Safety
/// Use a private draft on the drawing's editor thread.
unsafe fn add_active_plan(
    mut layout: PlanEdit<'_>,
    destination: SheetDestination,
) -> Option<SheetItem> {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let level = drawing.field(c"levels").at(app().level.get());
    let slot = SheetItem::append(
        layout.reborrow(),
        destination.page,
        c"plan",
        Some(level.id()),
    )?;
    unsafe {
        floor_view(
            slot.edit(layout),
            destination.frame,
            level,
            drawing.text(c"activeLayerSet"),
            None,
        )
    };
    Some(slot)
}

/// # Safety
/// The sheet belongs to the editable draft or is its master template.
/// The returned item stays owned by that draft.
#[no_mangle]
pub unsafe extern "C" fn add_plan(layout: *mut Json, s: *mut Json) -> *mut Json {
    let mut layout = unsafe { PlanEdit::from_raw(layout) };
    let Some(page) = SheetDestination::from_sheet(layout.view(), unsafe { PlanRef::from_raw(s) })
    else {
        return null_mut();
    };
    let Some(item) = (unsafe { add_active_plan(layout.reborrow(), page) }) else {
        return null_mut();
    };
    item.edit(layout).as_mut_ptr()
}

/// Keep the letters of a page number and replace its digits.
fn sheet_number(number: &CStr, page: i32) -> CString {
    let text = after_space(number.to_bytes());
    let n = text.iter().take_while(|b| b.is_ascii_alphabetic()).count();
    let (mut letters, rest) = text.split_at(n);
    let mut next = after_space(rest);
    if let Some(rest) = next.strip_prefix(b"-") {
        next = after_space(rest);
    }
    if n == 0 || !next.first().is_some_and(u8::is_ascii_digit) {
        letters = b"A";
    }
    let mut out = letters[..letters.len().min(24)].to_ascii_uppercase();
    out.extend_from_slice(format!("-{page}").as_bytes());
    c_string(out)
}

pub(crate) fn renumber_sheets(sheets: &mut PlanEdit<'_>) {
    for i in 0..sheets.view().count() {
        let mut sheet = sheets.at(i);
        if !sheet.view().flag(c"customNumber") {
            let number = sheet_number(sheet.view().text(c"number"), i + 1);
            sheet.set_text(c"number", &number);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn renumber(sheets: *mut Json) {
    renumber_sheets(&mut PlanEdit::from_raw(sheets));
}

fn orientation_name(portrait: bool) -> &'static CStr {
    if portrait {
        c"portrait"
    } else {
        c"landscape"
    }
}

/// Create a page, returning a checked position rather than borrowing a
/// row across renumbering or a later append.
pub(crate) fn append_page(layout: &mut PlanEdit<'_>, label: &CStr) -> Option<i32> {
    let defaults = layout.view().field(c"defaults");
    let paper_id = defaults.text(c"paper");
    let paper_id = if paper_id.is_empty() {
        c"arch-d"
    } else {
        paper_id
    }
    .to_owned();
    let orientation = orientation_name(defaults.is(c"orientation", c"portrait"));
    let index = layout.view().field(c"sheets").count();
    let mut sheet = layout.append_entity(c"sheets", None);
    if sheet.view().is_null() {
        return None;
    }
    sheet.set_text(c"paper", &paper_id);
    sheet.set_text(c"orientation", orientation);
    sheet.set_text(c"name", label);
    sheet.replace(c"items", json::Owned::empty_array());
    renumber_sheets(&mut layout.field(c"sheets"));
    Some(index)
}

/// # Safety
/// The layout must be editable. Adding a plan reads the active floor
/// and its drawing on the editor thread. The result belongs to the layout.
#[no_mangle]
pub unsafe extern "C" fn new_sheet(layout: *mut Json, with_plan: bool) -> *mut Json {
    let label = if with_plan {
        unsafe { PlanRef::from_raw(floor_data()) }
            .text(c"name")
            .to_owned()
    } else {
        c"Sheet".to_owned()
    };
    let mut edit = unsafe { PlanEdit::from_raw(layout) };
    let Some(index) = append_page(&mut edit, &label) else {
        return null_mut();
    };
    if with_plan {
        if let Some(page) = SheetDestination::at(edit.view(), index) {
            unsafe { add_active_plan(edit.reborrow(), page) };
        }
    }
    edit.field(c"sheets").at(index).as_mut_ptr()
}

/// Check for letters and digits with a hyphen between them.
fn standard_number(number: &CStr) -> bool {
    let text = after_space(number.to_bytes());
    let n = text.iter().take_while(|b| b.is_ascii_alphabetic()).count();
    let Some(rest) = after_space(&text[n..]).strip_prefix(b"-") else {
        return false;
    };
    n != 0
        && leading_number(after_space(rest)).is_some_and(|(_, rest)| after_space(rest).is_empty())
}

/// The paper for sheets without a valid choice of their own.
#[derive(Clone, Copy)]
struct PaperDefaults {
    size: &'static CStr,
    portrait: bool,
}

impl PaperDefaults {
    const STANDARD: Self = Self {
        size: PAPERS[DEFAULT_PAPER].0,
        portrait: false,
    };

    fn new(defaults: PlanRef<'_>) -> Self {
        Self {
            size: PAPERS[paper_index(defaults).unwrap_or(DEFAULT_PAPER)].0,
            portrait: defaults.is(c"orientation", c"portrait"),
        }
    }

    fn apply(self, sheet: &mut PlanEdit<'_>) {
        if paper_index(sheet.view()).is_none() {
            sheet.set_text(c"paper", self.size);
        }
        if !one_of(sheet.view(), c"orientation", &[c"portrait", c"landscape"]) {
            sheet.set_text(c"orientation", orientation_name(self.portrait));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn two_point_item(o: *mut Json) -> bool {
    is_two_point(PlanRef::from_raw(o))
}

/// Values from outside the layout that fill in older drawings. Reading them
/// first ends every borrow of the plan before its layout is edited.
#[derive(Default)]
struct PlanFacts {
    first_level: CString,
    layer_set: CString,
    overview: Bounds,
}

impl PlanFacts {
    fn new(library: PlanRef<'_>, drawing: PlanRef<'_>, layout: PlanRef<'_>) -> Self {
        let wanted = once(layout.field(c"master"))
            .chain(
                layout
                    .field(c"sheets")
                    .children()
                    .map(|s| s.field(c"items")),
            )
            .any(|items| items.children().any(wants_overview));
        Self {
            first_level: drawing.field(c"levels").at(0).id().to_owned(),
            layer_set: drawing.text(c"activeLayerSet").to_owned(),
            overview: if wanted {
                drawing_extent(library, drawing, None)
            } else {
                Bounds::default()
            },
        }
    }
}

fn wants_overview(o: PlanRef<'_>) -> bool {
    o.is(c"kind", c"view3d")
        && o.text(c"cameraId").is_empty()
        && o.field(c"pose").is_null()
        && o.text(c"imageId").is_empty()
}

/// Entity and picture names found while cleaning a layout.
struct Seen {
    ids: HashSet<CString>,
    pictures: HashSet<CString>,
}

impl Seen {
    /// Give a blank or repeated entry its own ID.
    fn claim(&mut self, o: &mut PlanEdit<'_>) {
        if o.view().id().is_empty() || self.ids.contains(o.view().id()) {
            new_key(o);
        }
        self.ids.insert(o.view().id().to_owned());
    }
}

fn clean_items(items: &mut PlanEdit<'_>, seen: &mut Seen, facts: Option<&PlanFacts>) {
    for i in (0..items.view().count()).rev() {
        let entry = items.view().at(i);
        let kind = item_kind(entry).filter(|_| entry.kind() == OBJECT);
        let Some(kind) = kind else {
            items.remove(i);
            continue;
        };
        let mut o = items.at(i);
        seen.claim(&mut o);
        let picture = o.view().text(c"imageId");
        if !picture.is_empty() && is_picture(o.view()) {
            seen.pictures.insert(picture.to_owned());
        }
        let least = if is_two_point(o.view()) {
            -5000.0
        } else {
            0.05
        };
        for (name, fallback, low) in [
            (c"x", 1.0, -5000.0),
            (c"y", 1.0, -5000.0),
            (c"w", 4.0, least),
            (c"h", 3.0, least),
        ] {
            let value = clamp(o.view().number(name, fallback), low, 5000.0);
            o.set_number(name, value);
        }
        if let Some(facts) = facts {
            fill_item(&mut o, kind, facts);
        }
    }
}

/// Give new items the IDs and default fields that loading a plan would add,
/// so a saved page reads back exactly as it was made.
pub(crate) fn settle_items(items: &mut PlanEdit<'_>, level: &CStr, set: &CStr) {
    let facts = PlanFacts {
        first_level: level.to_owned(),
        layer_set: set.to_owned(),
        overview: Bounds::default(),
    };
    let mut seen = Seen {
        ids: HashSet::new(),
        pictures: HashSet::new(),
    };
    clean_items(items, &mut seen, Some(&facts));
}

/// Supply the fields missing from a drawing in an older or imported plan.
fn fill_item(o: &mut PlanEdit<'_>, kind: &CStr, facts: &PlanFacts) {
    let any = |kinds: &[&CStr]| kinds.iter().any(|&k| k == kind);
    if any(&[c"plan"]) {
        if o.view().text(c"levelId").is_empty() {
            o.set_text(c"levelId", &facts.first_level);
        }
        if o.view().field(c"layerSetId").is_null() && !facts.layer_set.is_empty() {
            o.set_text(c"layerSetId", &facts.layer_set);
        }
    }
    if any(&[c"plan", c"elevation"]) {
        let scale = scale_of(o.view());
        o.set_text(c"scale", SCALES[scale].0);
    }
    if any(&[c"elevation"])
        && !one_of(o.view(), c"side", &[c"front", c"back", c"left", c"right"])
        && o.view().text(c"cameraId").is_empty()
    {
        o.set_text(c"side", c"front");
    }
    if wants_overview(o.view()) {
        o.replace(c"pose", overview_pose(facts.overview, false));
    }
    let shapes = [c"split", c"box", c"hexagon", c"circle"];
    if any(&[c"callout"]) && !one_of(o.view(), c"shape", &shapes) {
        o.set_text(c"shape", c"circle");
    }
    if any(&[c"table"]) && !o.view().is(c"table", c"revisions") {
        o.set_text(c"table", c"pages");
    }
    if any(&[c"dim", c"schedule", c"table", c"text", c"callout"]) {
        let fallback = if any(&[c"text", c"callout"]) {
            10.0
        } else {
            8.0
        };
        let size = clamp(o.view().number(c"fontSize", fallback), 2.0, 144.0);
        o.set_number(c"fontSize", size);
    }
    if any(&[c"line", c"circle", c"rect", c"cloud", c"callout"]) {
        let weight = clamp(o.view().number(c"weight", 0.35), 0.05, 4.0);
        o.set_number(c"weight", weight);
        if o.view().text(c"color").is_empty() {
            o.set_text(c"color", c"#000000");
        }
    }
    if any(&[c"schedule"]) && o.view().text(c"scheduleId").is_empty() {
        o.set_text(c"scheduleId", c"room-schedule");
    }
    if any(&[c"dim"]) {
        o.default_number(c"offset", 0.375);
    }
    if any(&[c"table", c"schedule", c"plan", c"view3d", c"elevation"])
        && o.view().field(c"showTitle").is_null()
    {
        o.set_flag(c"showTitle", true);
    }
}

/// Repair a layout, then return the pictures it uses. The facts are present
/// only while a plan is loading.
fn clean_layout(layout: &mut PlanEdit<'_>, facts: Option<&PlanFacts>) -> HashSet<CString> {
    require_kind(layout, c"defaults", OBJECT);
    for name in [c"sheets", c"master", c"revisions"] {
        require_kind(layout, name, ARRAY);
    }
    require_kind(layout, c"titleBlock", OBJECT);

    let mut defaults = layout.field(c"defaults");
    PaperDefaults::STANDARD.apply(&mut defaults);
    if !one_of(defaults.view(), c"strip", &STRIPS) {
        defaults.set_text(c"strip", c"auto");
    }
    let margin = clamp(defaults.view().number(c"margin", 0.5), 0.1, 2.0);
    defaults.set_number(c"margin", margin);
    let defaults = PaperDefaults::new(defaults.view());

    let mut seen = Seen {
        ids: HashSet::from([MASTER.to_owned()]),
        pictures: HashSet::new(),
    };
    clean_items(&mut layout.field(c"master"), &mut seen, facts);

    let mut sheets = layout.field(c"sheets");
    let mut i = 0;
    while i < sheets.view().count() {
        let mut s = sheets.at(i);
        if s.view().kind() != OBJECT {
            sheets.remove(i);
            continue;
        }
        seen.claim(&mut s);
        if s.view().text(c"name").is_empty() {
            s.set_text(c"name", c"Sheet");
        }
        let number = s.view().text(c"number");
        if number.is_empty() {
            s.unset(c"customNumber");
        } else if facts.is_some()
            && s.view().field(c"customNumber").is_null()
            && !standard_number(number)
        {
            s.set_flag(c"customNumber", true);
        }
        defaults.apply(&mut s);
        if !one_of(s.view(), c"strip", &STRIPS) {
            s.unset(c"strip");
        }
        require_kind(&mut s, c"items", ARRAY);
        crate::sheet_sets::clean_marks(&mut s);
        clean_items(&mut s.field(c"items"), &mut seen, facts);
        i += 1;
    }
    renumber_sheets(&mut sheets);
    crate::sheet_sets::clean_record(layout);

    let (mut revisions, sheets) = layout.field_with(c"revisions", c"sheets");
    for i in (0..revisions.view().count()).rev() {
        let revision = revisions.view().at(i);
        let sheet = revision.text(c"sheetId");
        if revision.kind() != OBJECT || (!sheet.is_empty() && sheets.find_id(sheet).is_null()) {
            revisions.remove(i);
        } else {
            seen.claim(&mut revisions.at(i));
        }
    }
    seen.pictures
}

fn remove_unused_pictures(images: &mut PlanEdit<'_>, used: &HashSet<CString>) {
    if images.view().kind() != OBJECT {
        return;
    }
    for i in (0..images.view().count()).rev() {
        let entry = images.view().at(i);
        let keep = entry.kind() == STRING && entry.key().is_some_and(|name| used.contains(name));
        if !keep {
            images.remove(i);
        }
    }
}

fn clean_drawing_sheets(drawing: &mut PlanEdit<'_>, library: Option<PlanRef<'_>>) {
    if let Some(library) = library {
        print_layers(drawing, library)
    }
    let layout = drawing.view().field(c"layout");
    if layout.kind() != OBJECT {
        return;
    }
    let facts = library.map(|lib| PlanFacts::new(lib, drawing.view(), layout));
    let used = clean_layout(&mut drawing.field(c"layout"), facts.as_ref());
    remove_unused_pictures(&mut drawing.field(c"layoutImages"), &used);
    repair_detail_floors(drawing);
}

/// # Safety
/// The drawing is exclusively editable. Loading may read the current
/// scene's library, which must remain live for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn normalize_layout(p: *mut Json, loading: bool) {
    let library = loading.then(|| unsafe { PlanRef::from_raw(scene_library().data) });
    clean_drawing_sheets(&mut unsafe { PlanEdit::from_raw(p) }, library);
}

pub(crate) fn draft_layout(library: PlanRef<'_>, drawing: PlanRef<'_>) -> Option<json::Owned> {
    let original = drawing.field(c"layout");
    let mut layout = if original.is_null() {
        json::Owned::empty_object()
    } else if original.kind() == OBJECT {
        original.duplicate()?
    } else {
        return None;
    };
    let facts = PlanFacts::new(library, drawing, layout.view());
    clean_layout(&mut layout.edit(), Some(&facts));
    if original.is_null() {
        layout.edit().field(c"titleBlock").set_flag(c"autoTitles", true);
    }
    Some(layout)
}

/// # Safety
/// The drawing and scene library are readable for the call. The caller
/// owns the returned draft and may pass it to apply_layout.
#[no_mangle]
pub unsafe extern "C" fn layout_draft(p: *mut Json) -> *mut Json {
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    draft_layout(library, drawing).map_or(null_mut(), json::Owned::into_raw)
}

fn accepted_layout(draft: PlanRef<'_>) -> bool {
    draft.kind() == OBJECT && draft.field(c"sheets").count() <= MAX_SHEETS
}

pub(crate) fn install_layout(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    mut layout: json::Owned,
) -> bool {
    if !accepted_layout(layout.view()) || drawing.view().kind() != OBJECT {
        return false;
    }
    let extra = layout.view().field(c"_pictures");
    if extra.count() != 0 {
        require_kind(&mut drawing, c"layoutImages", OBJECT);
        let mut images = drawing.field(c"layoutImages");
        for picture in extra.children() {
            if let Some(name) = picture.key() {
                images.set_text(name, picture.as_text());
            }
        }
    }
    if layout.view().flag(c"_printLayers") {
        print_layers(&mut drawing, library)
    }
    layout.edit().unset(c"_printLayers");
    layout.edit().unset(c"_pictures");
    drawing.replace(c"layout", layout);
    clean_drawing_sheets(&mut drawing, None);
    true
}

/// # Safety
/// The drawing is exclusively editable and the draft is a separate
/// owned tree. On success the drawing consumes the draft. On failure
/// its caller retains ownership. The scene library must remain live.
#[no_mangle]
pub unsafe extern "C" fn apply_layout(p: *mut Json, layout: *mut Json) -> bool {
    if !accepted_layout(unsafe { PlanRef::from_raw(layout) })
        || unsafe { PlanRef::from_raw(p) }.kind() != OBJECT
    {
        return false;
    }
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let Some(layout) = (unsafe { json::Owned::take_root(layout) }) else {
        return false;
    };
    install_layout(unsafe { PlanEdit::from_raw(p) }, library, layout)
}

pub(crate) fn page_items<'a>(layout: PlanRef<'a>, sheet: PlanRef<'a>) -> PlanRef<'a> {
    if is_master(sheet) {
        layout.field(c"master")
    } else {
        sheet.field(c"items")
    }
}

/// # Safety
/// Both trees are readable. The result borrows their item array.
#[no_mangle]
pub unsafe extern "C" fn sheet_items(layout: *mut Json, s: *mut Json) -> *mut Json {
    let (layout, page) = unsafe { (PlanRef::from_raw(layout), PlanRef::from_raw(s)) };
    page_items(layout, page).as_ptr().cast_mut()
}

pub(crate) fn page_template(layout: PlanRef<'_>) -> json::Owned {
    let mut page = json::Owned::empty_object();
    let mut s = page.edit();
    s.set_text(c"id", MASTER);
    s.set_text(c"number", c"0");
    s.set_text(c"name", c"Page Template");
    s.set_flag(c"noMaster", true);
    PaperDefaults::new(layout.field(c"defaults")).apply(&mut s);
    page
}

/// # Safety
/// The layout must be readable. The caller owns the independent template.
#[no_mangle]
pub unsafe extern "C" fn layout_page_zero(layout: *mut Json) -> *mut Json {
    page_template(unsafe { PlanRef::from_raw(layout) }).into_raw()
}

pub(crate) fn move_sheet(mut layout: PlanEdit<'_>, from: i32, to: i32) -> bool {
    let mut sheets = layout.field(c"sheets");
    if from == to || !sheets.move_slot(from, to) {
        return false;
    }
    renumber_sheets(&mut sheets);
    true
}

/// # Safety
/// The layout must be exclusively editable.
#[no_mangle]
pub unsafe extern "C" fn exchange_sheet(layout: *mut Json, index: i32, dest: i32) -> bool {
    move_sheet(unsafe { PlanEdit::from_raw(layout) }, index, dest)
}

/// The source is commonly another page in this same array. Copy just
/// the fields required by Insert or Duplicate before growing that array.
pub(crate) struct PageSeed(json::Owned);

impl PageSeed {
    pub(crate) fn capture(
        layout: PlanRef<'_>,
        from: PlanRef<'_>,
        copy_items: bool,
    ) -> Option<Self> {
        let mut seed = json::Owned::empty_object();
        if from.is_null() {
            return (!copy_items).then_some(Self(seed));
        }
        let mut out = seed.edit();
        for key in [c"paper", c"orientation", c"number"] {
            out.set_text(key, from.text(key))
        }
        if copy_items {
            let name = join_text(&[cut(from.text(c"name"), 1000), b" (copy)"]);
            out.set_text(c"name", &name);
            if from.has(c"description") {
                out.set_text(c"description", from.text(c"description"))
            }
            if from.has(c"inTable") {
                out.set_flag(c"inTable", from.flag(c"inTable"))
            }
            if from.flag(c"noMaster") {
                out.set_flag(c"noMaster", true)
            }
            if let Some(items) = page_items(layout, from).duplicate() {
                out.replace(c"items", items)
            }
        }
        Some(Self(seed))
    }

    pub(crate) fn insert(self, layout: &mut PlanEdit<'_>, at: i32) -> bool {
        let rows = layout.ensure_array(c"sheets");
        let count = rows.view().count();
        if rows.view().is_null() || count >= MAX_SHEETS || !(0..=count).contains(&at) {
            return false;
        }
        let Some(index) = append_page(layout, c"Sheet") else {
            return false;
        };
        let mut sheets = layout.field(c"sheets");
        let mut sheet = sheets.at(index);
        sheet.merge(self.0);
        rekey_sheet_items(sheet.field(c"items"), b'i');
        sheets.move_slot(index, at);
        renumber_sheets(&mut sheets);
        true
    }
}

/// # Safety
/// The layout is exclusively editable. The optional source must be
/// readable during capture. The returned page is borrowed from the layout.
#[no_mangle]
pub unsafe extern "C" fn insert_sheet(
    layout: *mut Json,
    at0: i32,
    source: *mut Json,
    duplicate: bool,
) -> *mut Json {
    let (layout_view, source) = unsafe { (PlanRef::from_raw(layout), PlanRef::from_raw(source)) };
    let Some(seed) = PageSeed::capture(layout_view, source, duplicate) else {
        return null_mut();
    };
    let mut layout = unsafe { PlanEdit::from_raw(layout) };
    if !seed.insert(&mut layout, at0) {
        return null_mut();
    }
    layout.field(c"sheets").at(at0).as_mut_ptr()
}

pub(crate) fn remove_sheet(layout: &mut PlanEdit<'_>, index: i32) -> bool {
    let sheet = layout.view().field(c"sheets").at(index);
    if sheet.is_null() {
        return false;
    }
    let id = sheet.id().to_owned();
    let mut revisions = layout.field(c"revisions");
    for i in (0..revisions.view().count()).rev() {
        if revisions.view().at(i).is(c"sheetId", &id) {
            revisions.remove(i);
        }
    }
    let mut sheets = layout.field(c"sheets");
    sheets.remove(index);
    renumber_sheets(&mut sheets);
    true
}

#[no_mangle]
pub unsafe extern "C" fn delete_sheet(layout: *mut Json, index: i32) -> bool {
    remove_sheet(&mut PlanEdit::from_raw(layout), index)
}

/// Read pages such as "2, 5-3, 7 to 8" as indices in the order given. Each
/// page appears once. Malformed text gives none.
fn parse_pages(text: &[u8], pages: i32) -> Option<Vec<i32>> {
    if !(1..=MAX_SHEETS).contains(&pages) {
        return None;
    }
    let mut out: Vec<i32> = Vec::new();
    let mut text = after_space(text);
    while let Some(&first) = text.first() {
        if matches!(first, b',' | b';') {
            text = after_space(&text[1..]);
            continue;
        }
        let (start, rest) = leading_number(text)?;
        let mut end = start;
        text = after_space(rest);
        let joined = if starts_with_ignoring_case(text, b"to") {
            Some(&text[2..])
        } else {
            text.strip_prefix(b"-")
                .or_else(|| text.strip_prefix("\u{2013}".as_bytes()))
        };
        if let Some(rest) = joined {
            let (value, rest) = leading_number(after_space(rest))?;
            end = value;
            text = after_space(rest);
        }
        if !matches!(text.first(), None | Some(b',' | b';')) {
            return None;
        }
        for page in start.min(end).max(1)..=start.max(end).min(pages) {
            if !out.contains(&(page - 1)) {
                out.push(page - 1);
            }
        }
    }
    Some(out)
}

/// # Safety
/// `out` must have room for every page.
unsafe fn write_pages(pages: &[i32], out: *mut i32) -> i32 {
    std::ptr::copy_nonoverlapping(pages.as_ptr(), out, pages.len());
    pages.len() as i32
}

/// # Safety
/// The text must be null or terminated, and `out` null or `MAX_SHEETS` long.
#[no_mangle]
pub unsafe extern "C" fn page_range(s: *mut i8, pages: i32, out: *mut i32) -> i32 {
    if s.is_null() || out.is_null() {
        return 0;
    }
    let chosen = parse_pages(CStr::from_ptr(s).to_bytes(), pages);
    write_pages(&chosen.unwrap_or_default(), out)
}

pub(crate) fn chosen_pages(sheets: PlanRef<'_>, page: i32, choice: PlanRef<'_>) -> Vec<i32> {
    let n = sheets.count();
    if n > MAX_SHEETS {
        return Vec::new();
    }
    if choice.is(c"mode", c"page") {
        let found = !sheets.at(page).is_null();
        return found.then_some(page).into_iter().collect();
    }
    let range = choice.text(c"range");
    if choice.is(c"mode", c"range") || (choice.field(c"mode").is_null() && !range.is_empty()) {
        return parse_pages(range.to_bytes(), n).unwrap_or_default();
    }
    (0..n)
        .filter(|&i| sheets.at(i).field(c"items").count() != 0)
        .collect()
}

/// # Safety
/// `out` must be null or have room for `MAX_SHEETS` pages.
#[no_mangle]
pub unsafe extern "C" fn output_pages(
    sheets: *mut Json,
    page: i32,
    choice: *mut Json,
    out: *mut i32,
) -> i32 {
    if out.is_null() {
        return 0;
    }
    let pages = chosen_pages(PlanRef::from_raw(sheets), page, PlanRef::from_raw(choice));
    write_pages(&pages, out)
}

fn layer_of(o: PlanRef<'_>) -> &'static CStr {
    let kind = o.text(c"kind");
    KINDS.iter().find(|k| k.0 == kind).map_or(c"cad", |k| k.2)
}

#[no_mangle]
pub unsafe extern "C" fn item_layer(o: *mut Json) -> *mut i8 {
    key(layer_of(PlanRef::from_raw(o)))
}

pub(crate) fn is_hidden(layout: PlanRef<'_>, o: PlanRef<'_>) -> bool {
    let layer = layer_of(o);
    layout
        .field(c"hidden")
        .children()
        .any(|hidden| hidden.as_text() == layer)
}

#[no_mangle]
pub unsafe extern "C" fn sheet_hidden(layout: *mut Json, o: *mut Json) -> bool {
    is_hidden(PlanRef::from_raw(layout), PlanRef::from_raw(o))
}

/// An unknown kind returns its own text, which belongs to the drawing.
pub(crate) fn sheet_item_label(item: PlanRef<'_>) -> &CStr {
    if is_detail(item) {
        return c"CAD Detail";
    }
    if follows_plan(item) {
        return c"Linked Plan View";
    }
    let kind = item.text(c"kind");
    KINDS.iter().find(|k| k.0 == kind).map_or(kind, |k| k.1)
}

/// # Safety
/// The item must be readable and the returned text is borrowed.
#[no_mangle]
pub unsafe extern "C" fn sheet_item_name(o: *mut Json) -> *mut i8 {
    key(sheet_item_label(unsafe { PlanRef::from_raw(o) }))
}

#[no_mangle]
pub extern "C" fn sheet_point(pos: V, snap: bool) -> V {
    if snap {
        v(
            round(pos.x / 0.0625) * 0.0625,
            round(pos.y / 0.0625) * 0.0625,
        )
    } else {
        pos
    }
}

fn span(o: PlanRef<'_>) -> V {
    v(o.num(c"w"), o.num(c"h"))
}

pub(crate) fn set_span(o: &mut PlanEdit<'_>, d: V) {
    o.set_number(c"w", d.x);
    o.set_number(c"h", d.y);
}

fn set_box(o: &mut PlanEdit<'_>, a: V, b: V) {
    o.set_xy(v(fmin(a.x, b.x), fmin(a.y, b.y)));
    set_span(
        o,
        v(fmax(0.05, fabs(b.x - a.x)), fmax(0.05, fabs(b.y - a.y))),
    );
}

fn dimension_shift(o: PlanRef<'_>) -> V {
    mul(perp(unit(span(o))), -o.number(c"offset", 0.375))
}

/// Text, schedules and tables take their size from their contents.
///
/// # Safety
/// The drawing must be live, with no edit of it in progress.
unsafe fn item_size(layout: PlanRef<'_>, page: PlanRef<'_>, item: PlanRef<'_>) -> V {
    let mut size = span(item);
    if item.is(c"kind", c"text") {
        size.y = sheet_note_height(layout, page, item);
    } else if item.is(c"kind", c"schedule") {
        size = unsafe { placed_schedule_size(item) };
    } else if item.is(c"kind", c"table") {
        let mut table = index_table(layout, page, item);
        size = ScheduleMetrics::new(&mut table.edit()).size(item);
    }
    size
}

fn outline(o: PlanRef<'_>, size: V) -> Bounds {
    let mut b = Bounds::default();
    let pos = o.xy();
    grow(&mut b, pos);
    grow(&mut b, add(pos, size));
    if o.is(c"kind", c"dim") {
        let shift = dimension_shift(o);
        grow(&mut b, add(pos, shift));
        grow(&mut b, add(add(pos, size), shift));
    }
    b
}

/// # Safety
/// Only schedule sizing needs the editor. Its cache must be available
/// exclusively during the width calculation on this thread.
pub(crate) unsafe fn page_item_bounds(
    layout: PlanRef<'_>,
    page: PlanRef<'_>,
    item: PlanRef<'_>,
) -> Bounds {
    if item.is_null() {
        return Bounds::default();
    }
    outline(item, unsafe { item_size(layout, page, item) })
}

/// # Safety
/// Native inputs are readable during the bounds query on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn sheet_bounds(layout: *mut Json, s: *mut Json, o: *mut Json) -> Bounds {
    unsafe {
        page_item_bounds(
            PlanRef::from_raw(layout),
            PlanRef::from_raw(s),
            PlanRef::from_raw(o),
        )
    }
}

fn hits(o: PlanRef<'_>, b: Bounds, pos: V, tolerance: f64) -> bool {
    if pos.x < b.lo.x - tolerance
        || pos.x > b.hi.x + tolerance
        || pos.y < b.lo.y - tolerance
        || pos.y > b.hi.y + tolerance
    {
        return false;
    }
    let near = |a: V, b: V, reach: f64| dist(pos, closest(pos, a, b)) <= reach;
    if is_two_point(o) {
        let a = o.xy();
        let z = add(a, span(o));
        if !o.is(c"kind", c"dim") {
            return near(a, z, tolerance);
        }
        let shift = dimension_shift(o);
        let (c, d) = (add(a, shift), add(z, shift));
        let reach = fmax(tolerance, o.num(c"fontSize") / 72.0);
        return near(a, c, tolerance) || near(z, d, tolerance) || near(c, d, reach);
    }
    let solid = !o.text(c"fill").is_empty();
    if o.is(c"kind", c"circle") {
        let center = middle(b);
        let radius = sub(b.hi, center);
        let d = sub(pos, center);
        let r = hypot(d.x / fmax(0.001, radius.x), d.y / fmax(0.001, radius.y));
        return (solid && r < 1.0) || fabs(r - 1.0) * fmin(radius.x, radius.y) <= tolerance;
    }
    if kind_is(o, &[c"cloud", c"rect"]) {
        let inset = fmin(
            fmin(pos.x - b.lo.x, b.hi.x - pos.x),
            fmin(pos.y - b.lo.y, b.hi.y - pos.y),
        );
        return solid || inset <= tolerance;
    }
    true
}

/// # Safety
/// Use on the editor thread with the schedule cache available for sizing.
pub(crate) unsafe fn page_hit(
    layout: PlanRef<'_>,
    page: PlanRef<'_>,
    pos: V,
    tolerance: f64,
) -> Option<i32> {
    let items = page_items(layout, page);
    (0..items.count()).rev().find(|&i| {
        let item = items.at(i);
        !is_hidden(layout, item)
            && hits(
                item,
                unsafe { page_item_bounds(layout, page, item) },
                pos,
                tolerance,
            )
    })
}

/// # Safety
/// The layout and sheet remain readable during this editor query.
#[no_mangle]
pub unsafe extern "C" fn sheet_hit(layout: *mut Json, s: *mut Json, pos: V, tolerance: f64) -> i32 {
    unsafe {
        page_hit(
            PlanRef::from_raw(layout),
            PlanRef::from_raw(s),
            pos,
            tolerance,
        )
    }
    .unwrap_or(-1)
}

/// Fill in a newly drawn item. The caller measures the height of a table.
fn start_item(o: &mut PlanEdit<'_>, cmd: i32, from: V, to: V, number: &CStr) {
    o.set_xy(from);
    let tiny = dist(from, to) < 0.1;
    match cmd {
        LY_TEXT => {
            set_span(o, v(3.0, 0.5));
            o.set_text(c"text", c"Text");
            o.set_number(c"fontSize", 12.0);
            o.set_text(c"align", c"left");
        }
        LY_CALLOUT => {
            let size = v(0.625, 0.625);
            set_span(o, size);
            o.set_text(c"shape", c"split");
            o.set_text(c"text", c"1");
            o.set_text(c"sub", number);
            o.set_number(c"fontSize", 10.0);
            o.set_number(c"weight", 0.35);
            o.set_xy(sub(from, mul(size, 0.5)));
        }
        LY_PAGES | LY_REVISIONS => {
            let table = if cmd == LY_PAGES {
                c"pages"
            } else {
                c"revisions"
            };
            o.set_text(c"table", table);
            o.set_number(c"fontSize", 9.0);
            o.set_flag(c"showTitle", true);
            o.set_number(c"w", 6.0);
        }
        _ => {
            if is_two_point(o.view()) {
                set_span(o, if tiny { v(2.0, 0.0) } else { sub(to, from) });
            } else {
                let size = if cmd == LY_CIRCLE {
                    v(1.0, 1.0)
                } else {
                    v(2.0, 1.25)
                };
                set_box(o, from, if tiny { add(from, size) } else { to });
            }
            if cmd == LY_DIM {
                o.set_number(c"offset", 0.375);
                o.set_number(c"fontSize", 9.0);
                o.set_text(c"measure", c"auto");
            } else {
                o.set_number(c"weight", 0.35);
                let color = if cmd == LY_CLOUD {
                    c"#c62828"
                } else {
                    c"#000000"
                };
                o.set_text(c"color", color);
                if cmd == LY_ARROW {
                    o.set_flag(c"arrowEnd", true);
                }
            }
        }
    }
}

pub(crate) fn add_sheet_shape(
    mut layout: PlanEdit<'_>,
    page: i32,
    cmd: i32,
    from: V,
    to: V,
) -> Option<SheetItem> {
    let kind = match cmd {
        LY_TEXT => c"text",
        LY_CALLOUT => c"callout",
        LY_DIM => c"dim",
        LY_LINE | LY_ARROW => c"line",
        LY_RECT => c"rect",
        LY_CIRCLE => c"circle",
        LY_CLOUD => c"cloud",
        LY_PAGES | LY_REVISIONS => c"table",
        _ => return None,
    };
    let slot = SheetItem::append(layout.reborrow(), page, kind, None)?;
    let sheet = layout.view().field(c"sheets").at(page);
    let number = if page == -1 {
        c"0"
    } else {
        sheet.text(c"number")
    }
    .to_owned();
    start_item(&mut slot.edit(layout.reborrow()), cmd, from, to, &number);
    if matches!(cmd, LY_PAGES | LY_REVISIONS) {
        let id = if page == -1 {
            MASTER
        } else {
            layout.view().field(c"sheets").at(page).id()
        };
        let mut table = build_table(layout.view(), id, cmd == LY_REVISIONS);
        let size = ScheduleMetrics::new(&mut table.edit()).size(slot.view(layout.view()));
        slot.edit(layout).set_number(c"h", size.y);
    }
    Some(slot)
}

/// # Safety
/// The host supplies a writable layout and one of its pages or the
/// master template. Any returned pointer belongs to the layout.
#[no_mangle]
pub unsafe extern "C" fn draw_sheet_item(
    layout: *mut Json,
    s: *mut Json,
    cmd: i32,
    from: V,
    to: V,
) -> *mut Json {
    let mut draft = unsafe { PlanEdit::from_raw(layout) };
    let Some(target) = SheetDestination::from_sheet(draft.view(), unsafe { PlanRef::from_raw(s) })
    else {
        return null_mut();
    };
    let Some(item) = add_sheet_shape(draft.reborrow(), target.page, cmd, from, to) else {
        return null_mut();
    };
    item.edit(draft).as_mut_ptr()
}

/// Handles 0 to 3 are corners, clockwise from the top left. The middles of
/// the edges follow, clockwise from the top.
fn moves_west(handle: i32) -> bool {
    matches!(handle, 0 | 3 | 7)
}

fn resize_item(o: &mut PlanEdit<'_>, original: PlanRef<'_>, handle: i32, mut to: V, aspect: bool) {
    let pos = original.xy();
    let size = span(original);
    let end = add(pos, size);
    if is_two_point(original) {
        if handle == 2 && o.view().is(c"kind", c"dim") {
            o.set_number(c"offset", -dot(sub(to, pos), perp(unit(size))));
        } else if handle == 0 {
            o.set_xy(to);
            set_span(o, sub(end, to));
        } else {
            set_span(o, sub(to, pos));
        }
        return;
    }
    let west = moves_west(handle);
    let north = matches!(handle, 0 | 1 | 4);
    let x = !matches!(handle, 4 | 6);
    let y = !matches!(handle, 5 | 7);
    if kind_is(original, &[c"text", c"table"]) {
        if x {
            let width = fmax(0.25, if west { end.x - to.x } else { to.x - pos.x });
            o.set_number(c"w", width);
            if west {
                o.set_number(c"x", end.x - width);
            }
        }
        return;
    }
    let fixed = v(
        if west { end.x } else { pos.x },
        if north { end.y } else { pos.y },
    );
    if !x {
        to.x = end.x;
    }
    if !y {
        to.y = end.y;
    }
    if x && y && aspect && size.x > 0.0 && size.y > 0.0 {
        let ratio = size.x / size.y;
        let d = sub(to, fixed);
        if fabs(d.x) > fabs(d.y) * ratio {
            to.y = fixed.y + (fabs(d.x) / ratio).copysign(d.y);
        } else {
            to.x = fixed.x + (fabs(d.y) * ratio).copysign(d.x);
        }
    }
    set_box(o, fixed, to);
    // A linked frame stays centered on its saved position.
    if kind_is(o.view(), &[c"plan", c"elevation"]) && !follows_plan(original) {
        let center = add(o.view().xy(), mul(span(o.view()), 0.5));
        let mut shift = mul(sub(center, add(pos, mul(size, 0.5))), divisor_of(original));
        if o.view().is(c"kind", c"elevation") {
            shift.y = -shift.y;
        }
        o.set_number(c"cx", original.num(c"cx") + shift.x);
        o.set_number(c"cy", original.num(c"cy") + shift.y);
    }
}

fn resize_schedule(
    mut item: PlanEdit<'_>,
    old: PlanRef<'_>,
    handle: i32,
    to: V,
    metrics: &ScheduleMetrics<'_>,
) {
    let pos = old.xy();
    let before = metrics.size(old);
    if handle == 6 {
        let wrap = fmax(0.75, to.y - pos.y);
        if wrap >= old.number(c"wrap", before.y - 0.06) + 0.01 {
            item.unset(c"wrap");
        } else {
            item.set_number(c"wrap", wrap);
        }
    } else if handle != 4 {
        let west = moves_west(handle);
        let columns = metrics.columns(old);
        let total = if west {
            pos.x + before.x - to.x
        } else {
            to.x - pos.x
        };
        let width = (total - 0.25 * f64::from(columns - 1)) / f64::from(columns);
        item.set_number(c"w", fmax(0.5, width));
        if west {
            let width = metrics.size(item.view()).x;
            item.set_number(c"x", pos.x + before.x - width);
        }
    }
    let height = metrics.size(item.view()).y;
    item.set_number(c"h", height);
}

/// # Safety
/// Schedule resizing needs the active editor's table cache. Hold
/// its exclusive borrow only for these synchronous measurements.
pub(crate) unsafe fn resize_page_item(
    mut item: PlanEdit<'_>,
    old: PlanRef<'_>,
    handle: i32,
    to: V,
    aspect: bool,
) {
    if item.view().is_null() || old.is_null() || !(0..8).contains(&handle) {
        return;
    }
    if old.is(c"kind", c"schedule") {
        // SAFETY: the source is the private pre-drag copy. No Windows
        // message or second cache lookup occurs during measurement.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        unsafe {
            with_placed_table(drawing, old, |mut table| {
                resize_schedule(item, old, handle, to, &ScheduleMetrics::new(&mut table));
            })
        };
    } else {
        resize_item(&mut item, old, handle, to, aspect);
    }
}

/// # Safety
/// The native item is editable and original is its independent pre-drag
/// copy. Schedule measurements run on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn resize_sheet_item(
    o: *mut Json,
    original: *mut Json,
    handle: i32,
    to: V,
    aspect: bool,
) {
    unsafe {
        resize_page_item(
            PlanEdit::from_raw(o),
            PlanRef::from_raw(original),
            handle,
            to,
            aspect,
        )
    }
}

/// The scale a dimension measures at, or none on paper. By default it follows
/// the nearest scaled view, with the top one first. Full size is a scale, so
/// it still uses the drawing's length format.
fn dimension_scale(items: PlanRef<'_>, o: PlanRef<'_>) -> Option<f64> {
    let measure = o.text(c"measure");
    if !measure.is_empty() && measure != c"auto" {
        return SCALES
            .iter()
            .find(|scale| scale.0 == measure)
            .map(|scale| scale.1);
    }
    let pos = add(o.xy(), mul(span(o), 0.5));
    let mut divisor = None;
    let mut best = 1.000001;
    for i in (0..items.count()).rev() {
        let view = items.at(i);
        if !kind_is(view, &[c"plan", c"elevation"]) {
            continue;
        }
        let start = view.xy();
        let end = add(start, span(view));
        let nearest = v(clamp(pos.x, start.x, end.x), clamp(pos.y, start.y, end.y));
        let d = dist(pos, nearest);
        if d < best {
            best = d;
            divisor = Some(divisor_of(view));
        }
        if d == 0.0 {
            break;
        }
    }
    divisor
}

pub(crate) fn dimension_label(
    items: PlanRef<'_>,
    item: PlanRef<'_>,
    format: LengthFormat,
) -> std::borrow::Cow<'static, str> {
    let len = length(span(item));
    match dimension_scale(items, item) {
        Some(divisor) => format.text(len * divisor),
        None => measurement_text(len, INCHES, 16, -1),
    }
}

/// # Safety
/// The sheet, layout and drawing are live on the editor thread. The host
/// supplies a 64-byte output buffer.
#[no_mangle]
pub unsafe extern "C" fn sheet_dimension(
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    out: *mut i8,
) {
    if out.is_null() {
        return;
    }
    let (layout, page, item, drawing) = unsafe {
        (
            PlanRef::from_raw(layout),
            PlanRef::from_raw(s),
            PlanRef::from_raw(o),
            PlanRef::from_raw(plan()),
        )
    };
    let label = dimension_label(page_items(layout, page), item, LengthFormat::of(drawing));
    let text = CString::new(label.into_owned()).unwrap_or_default();
    unsafe { write_text(out, 64, &text) }
}

fn build_table(layout: PlanRef<'_>, sheet: &CStr, revisions: bool) -> json::Owned {
    let columns: &[(&CStr, &CStr, &CStr)] = if revisions {
        &[
            (c"Rev.", c"number", c"center"),
            (c"Date", c"date", c"left"),
            (c"Description", c"description", c"left"),
            (c"By", c"by", c"center"),
        ]
    } else {
        &[
            (c"Page", c"number", c"center"),
            (c"Title", c"name", c"left"),
            (c"Description", c"description", c"left"),
        ]
    };
    let (title, source) = if revisions {
        (c"Revisions", c"revisions")
    } else {
        (c"Index of Sheets", c"sheets")
    };
    let mut table = json::Owned::empty_object();
    let mut t = table.edit();
    t.default_array(c"columns");
    t.default_array(c"rows");
    t.set_text(c"title", title);
    for &(name, field, align) in columns {
        let mut list = t.field(c"columns");
        let mut column = list.append_object();
        column.set_text(c"label", name);
        column.set_text(c"key", field);
        column.set_text(c"align", align);
    }
    let mut rows = t.field(c"rows");
    for entry in layout.field(source).children() {
        let shown = if revisions {
            entry.text(c"sheetId").is_empty() || entry.is(c"sheetId", sheet)
        } else {
            entry.option(c"inTable", true)
        };
        if shown {
            let mut row = json::Owned::empty_array();
            for &(_, field, _) in columns {
                row.edit()
                    .append_owned(json::Owned::text(entry.text(field)));
            }
            rows.append_owned(row);
        }
    }
    table
}

pub(crate) fn index_table(
    layout: PlanRef<'_>,
    page: PlanRef<'_>,
    item: PlanRef<'_>,
) -> json::Owned {
    build_table(layout, page.id(), item.is(c"table", c"revisions"))
}

/// # Safety
/// The caller lends three readable nodes and owns the returned table.
#[no_mangle]
pub unsafe extern "C" fn layout_table(layout: *mut Json, s: *mut Json, o: *mut Json) -> *mut Json {
    unsafe {
        index_table(
            PlanRef::from_raw(layout),
            PlanRef::from_raw(s),
            PlanRef::from_raw(o),
        )
    }
    .into_raw()
}

fn fill_setup(a: &mut PlanEdit<'_>, metric: bool) {
    if paper_index(a.view()).is_none() {
        a.set_text(c"paper", if metric { c"a3" } else { c"tabloid" });
    }
    if !a.view().is(c"orientation", c"portrait") {
        a.set_text(c"orientation", c"landscape");
    }
    if scale_position(a.view()).is_none() {
        a.set_text(c"scale", if metric { c"1:50" } else { c"1/4" });
    }
    if a.view().field(c"titleBlock").is_null() {
        a.set_flag(c"titleBlock", true);
    }
}

pub(crate) fn drawing_sheet_settings(drawing: PlanRef<'_>) -> json::Owned {
    let stored = drawing.field(c"drawingSheet");
    let mut setup = if stored.kind() == OBJECT {
        stored.duplicate()
    } else {
        None
    }
    .unwrap_or_else(json::Owned::empty_object);
    fill_setup(&mut setup.edit(), plan_units(drawing) >= MM);
    setup
}

/// # Safety
/// The plan is readable for the copy. The caller owns the returned settings.
#[no_mangle]
pub unsafe extern "C" fn drawing_setup(p: *mut Json) -> *mut Json {
    drawing_sheet_settings(unsafe { PlanRef::from_raw(p) }).into_raw()
}

/// The middle of a floor's walls, or of every wall if it has none.
fn outline_center(p: PlanRef<'_>, level: &CStr) -> V {
    let walls = p.field(c"walls");
    let mut b = Bounds::default();
    for every in [false, true] {
        if b.valid {
            break;
        }
        for w in walls.children() {
            if every || w.is(c"levelId", level) {
                grow(&mut b, w.point(c"a"));
                grow(&mut b, w.point(c"b"));
            }
        }
    }
    if b.valid {
        middle(b)
    } else {
        v(0.0, 0.0)
    }
}

/// A detached layout with the paper and title block for a quick print.
fn print_defaults(drawing: PlanRef<'_>, setup: PlanRef<'_>) -> json::Owned {
    let base = drawing.field(c"layout");
    let mut tree = json::Owned::empty_object();
    let mut layout = tree.edit();
    let mut defaults = layout.ensure_object(c"defaults");
    defaults.merge_from(base.field(c"defaults"));
    defaults.set_text(c"paper", setup.text(c"paper"));
    defaults.set_text(c"orientation", setup.text(c"orientation"));
    if setup.flag(c"titleBlock") {
        for name in [c"titleBlock", c"master"] {
            if let Some(value) = base.field(name).duplicate() {
                layout.replace(name, value);
            }
        }
    } else {
        defaults.set_text(c"strip", c"none");
        defaults.set_flag(c"border", false);
    }
    tree
}

/// The paper edge and printable area, in plan coordinates.
fn paper_outline(frame: PaperFrame, center: V, scale: f64) -> (Bounds, Bounds) {
    let half = mul(v(frame.w, frame.h), 0.5 * scale);
    let outside = Bounds {
        lo: sub(center, half),
        hi: add(center, half),
        valid: true,
    };
    let margin = frame.m + frame.pad;
    let far = v(margin + frame.right, margin + frame.bottom);
    let printable = Bounds {
        lo: add(outside.lo, mul(v(margin, margin), scale)),
        hi: sub(outside.hi, mul(far, scale)),
        valid: true,
    };
    (outside, printable)
}

pub(crate) fn sheet_guide(drawing: PlanRef<'_>, level: &CStr) -> Option<(Bounds, Bounds, CString)> {
    if drawing.field(c"levels").find_id(level).is_null() {
        return None;
    }
    let setup = drawing_sheet_settings(drawing);
    let sheet = setup.view();
    let layout = print_defaults(drawing, sheet);
    let center = outline_center(drawing, level);
    let scale = scale_of(sheet);
    let frame = frame_of(layout.view(), sheet);
    let (outside, printable) = paper_outline(frame, center, SCALES[scale].1);
    let suffix: &[u8] = if imperial_scale(scale) {
        b"\" = 1'-0\""
    } else {
        b""
    };
    let text = [
        b"Drawing sheet  ",
        sheet.text(c"paper").to_bytes(),
        b"  ",
        sheet.text(c"orientation").to_bytes(),
        b"  ",
        sheet.text(c"scale").to_bytes(),
        suffix,
    ];
    let mut label = text.concat();
    label.truncate(127);
    Some((outside, printable, c_string(label)))
}

/// # Safety
/// The drawing and floor ID must be readable. The two bounds and the
/// 128-byte label must be writable without overlapping any inputs.
#[no_mangle]
pub unsafe extern "C" fn drawing_outline(
    p: *mut Json,
    level: *mut i8,
    outside: *mut Bounds,
    printable: *mut Bounds,
    label: *mut i8,
) -> bool {
    if level.is_null() || outside.is_null() || printable.is_null() || label.is_null() {
        return false;
    }
    let Some((edge, area, caption)) = sheet_guide(unsafe { PlanRef::from_raw(p) }, unsafe {
        CStr::from_ptr(level)
    }) else {
        return false;
    };
    // SAFETY: the native outputs have the documented capacities.
    unsafe {
        outside.write(edge);
        printable.write(area);
        write_text(label, 128, &caption);
    }
    true
}

/// # Safety
/// The editor owns the drawing for the measurement. Setup is a separate
/// sheet object and must not overlap the drawing's temporary layer field.
pub(crate) unsafe fn print_scale_fits(drawing: PlanRef<'_>, sheet: PlanRef<'_>) -> bool {
    let space = floor_space(frame_of(print_defaults(drawing, sheet).view(), sheet), true);
    let scale = divisor_of(sheet);
    let size = floor_box(unsafe { measured_sheet_extent(sheet) }, scale);
    size.x / scale <= space.x - 0.6 && size.y / scale <= space.y - 0.6
}

/// # Safety
/// Both trees must be live on the editor thread for the measurement.
#[no_mangle]
pub unsafe extern "C" fn scale_fits(p: *mut Json, setup: *mut Json) -> bool {
    unsafe { print_scale_fits(PlanRef::from_raw(p), PlanRef::from_raw(setup)) }
}

/// Floors come before other levels. Those without walls are left out, unless
/// the whole plan has none.
fn printed_levels(p: PlanRef<'_>) -> Vec<PlanRef<'_>> {
    let walls = p.field(c"walls");
    let (mut levels, others): (Vec<_>, Vec<_>) = p
        .field(c"levels")
        .children()
        .partition(|level| level.is(c"kind", c"floor"));
    levels.extend(others);
    let first = levels.first().copied();
    levels.retain(|level| walls.children().any(|w| w.is(c"levelId", level.id())));
    if levels.is_empty() {
        levels.extend(first);
    }
    levels
}

#[derive(Clone, Copy)]
pub(crate) enum PrintSelection {
    Drawing { fit: bool },
    Floors,
}

/// The draft owns its pages and has no borrowing relationship with the
/// drawing. Measuring a floor temporarily swaps layers in the editor.
struct PrintDraft {
    layout: json::Owned,
    scale: Option<usize>,
    fixed: Option<(V, usize)>,
    metric: bool,
}

impl PrintDraft {
    fn prepare(
        drawing: PlanRef<'_>,
        setup: PlanRef<'_>,
        editor: PlanRef<'_>,
        floor: i32,
        select: PrintSelection,
    ) -> Option<Self> {
        let chosen = setup.text(c"levelId");
        let single = matches!(select, PrintSelection::Drawing { .. });
        let levels = if !single && chosen == c"*" {
            printed_levels(drawing)
        } else {
            let level = drawing.field(c"levels").find_id(chosen);
            let level = if level.is_null() && (single || chosen.is_empty()) {
                editor.field(c"levels").at(floor)
            } else {
                level
            };
            once(level).filter(|l| !l.is_null() || single).collect()
        };
        if levels.is_empty() || levels.len() > MAX_SHEETS as usize {
            return None;
        }
        let set = setup.text(c"layerSetId");
        let set = if single {
            if set.is_empty() {
                drawing.text(c"activeLayerSet")
            } else {
                set
            }
        } else if editor.field(c"layerSets").find_id(set).is_null() {
            editor.text(c"activeLayerSet")
        } else {
            set
        };
        let mut layout = print_defaults(drawing, setup);
        let mut fixed = None;
        for level in levels {
            let name = level.text(c"name");
            let title = if single {
                name.to_owned()
            } else {
                floor_title(name)
            };
            let index = append_page(&mut layout.edit(), &title)?;
            let mut sheet = layout.edit().into_field(c"sheets").into_at(index);
            let mut item = sheet.append_entity(c"items", Some(level.id()));
            if item.view().is_null() {
                return None;
            }
            item.set_text(c"kind", c"plan");
            if single {
                item.set_text(c"title", &title);
            } else {
                item.set_text(c"levelId", level.id());
            }
            item.set_text(c"layerSetId", set);
            if !single {
                item.set_text(c"title", &title);
            }
            item.set_flag(c"showTitle", !single);
            if single {
                item.set_flag(c"mono", setup.flag(c"mono"));
            }
            if let PrintSelection::Drawing { fit: false } = select {
                fixed = Some((outline_center(drawing, level.id()), scale_of(setup)));
            }
        }
        Some(Self {
            layout,
            scale: if single { None } else { chosen_scale(setup) },
            fixed,
            metric: plan_units(editor) >= MM,
        })
    }

    fn finish(mut self, mut measure: impl FnMut(PlanRef<'_>) -> Bounds) -> json::Owned {
        for index in 0..self.layout.view().field(c"sheets").count() {
            let page = self.layout.view().field(c"sheets").at(index);
            let frame = frame_of(self.layout.view(), page);
            let drawn = measure(page.field(c"items").at(0));
            let mut item = self
                .layout
                .edit()
                .into_field(c"sheets")
                .into_at(index)
                .into_field(c"items")
                .into_at(0);
            position_plan(&mut item, frame, drawn, self.metric, self.scale);
            if let Some((center, index)) = self.fixed {
                let (name, divisor) = SCALES[index];
                item.set_text(c"scale", name);
                item.set_number(c"cx", center.x - frame.right * divisor * 0.5);
                item.set_number(c"cy", center.y - frame.bottom * divisor * 0.5);
            }
        }
        self.layout
    }
}

/// # Safety
/// Read the drawing and settings on the editor thread. Hold the current
/// document through the measurement of each detached sheet.
pub(crate) unsafe fn quick_layout(
    drawing: PlanRef<'_>,
    setup: PlanRef<'_>,
    select: PrintSelection,
) -> Option<json::Owned> {
    let draft = PrintDraft::prepare(
        drawing,
        setup,
        unsafe { PlanRef::from_raw(plan()) },
        app().level.get(),
        select,
    )?;
    // SAFETY: all inputs were copied before measuring the live views.
    let mut layout = draft.finish(|item| unsafe { measured_sheet_extent(item) });
    // Never saved. The pages show the plan itself and are not layout sheets.
    layout.edit().set_flag(c"_quick", true);
    Some(layout)
}

/// # Safety
/// The native drawing and sheet settings are readable on the editor
/// thread. The caller takes ownership of the result.
#[no_mangle]
pub unsafe extern "C" fn quick_page(p: *mut Json, setup: *mut Json, fit: bool) -> *mut Json {
    unsafe {
        quick_layout(
            PlanRef::from_raw(p),
            PlanRef::from_raw(setup),
            PrintSelection::Drawing { fit },
        )
    }
    .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The same requirements apply as for a single quick page.
#[no_mangle]
pub unsafe extern "C" fn quick_sheets(p: *mut Json, setup: *mut Json) -> *mut Json {
    unsafe {
        quick_layout(
            PlanRef::from_raw(p),
            PlanRef::from_raw(setup),
            PrintSelection::Floors,
        )
    }
    .map_or(null_mut(), json::Owned::into_raw)
}

#[test]
fn print_settings_are_detached_and_do_not_change_title_block_defaults() {
    let original=json::Owned::from_bytes(br#"{"layout":{"defaults":{"margin":0.5625,"strip":"right","border":true},"master":[{"kind":"text"}],"titleBlock":{"notes":"Plan"}},"drawingSheet":{"paper":"letter","orientation":"portrait","titleBlock":false}}"#).unwrap();
    let mut setup = drawing_sheet_settings(original.view());
    let no_title = print_defaults(original.view(), setup.view());
    assert!(no_title.view().field(c"master").is_null());
    assert!(no_title.view().field(c"defaults").is(c"strip", c"none"));
    setup.edit().set_flag(c"titleBlock", true);
    let with_title = print_defaults(original.view(), setup.view());
    std::mem::drop(original);
    let defaults = with_title.view().field(c"defaults");
    assert_eq!(defaults.num(c"margin"), 0.5625);
    assert!(defaults.flag(c"border") && defaults.is(c"strip", c"right"));
    assert!(with_title.view().field(c"titleBlock").is(c"notes", c"Plan"));
    assert_eq!(with_title.view().field(c"master").count(), 1);
}

#[test]
fn a_print_draft_keeps_floor_order_and_layers_after_the_source_is_released() {
    let source=json::Owned::from_bytes(br#"{"levels":[{"id":"b","kind":"basement","name":"Basement"},{"id":"f","kind":"floor","name":"Floor 1"}],"walls":[{"levelId":"f"},{"levelId":"b"}],"activeLayerSet":"selected"}"#).unwrap();
    let mut setup = drawing_sheet_settings(source.view());
    setup.edit().set_text(c"levelId", c"*");
    setup.edit().set_text(c"scale", c"1:100");
    let prepare = || {
        PrintDraft::prepare(
            source.view(),
            setup.view(),
            source.view(),
            1,
            PrintSelection::Floors,
        )
    };
    let draft = prepare().unwrap();
    setup.edit().set_text(c"levelId", c"absent");
    assert!(PrintDraft::prepare(
        source.view(),
        setup.view(),
        source.view(),
        1,
        PrintSelection::Floors
    )
    .is_none());
    std::mem::drop(source);
    std::mem::drop(setup);
    let mut levels = Vec::new();
    let layout = draft.finish(|row| {
        levels.push(row.text(c"levelId").to_owned());
        assert!(row.is(c"layerSetId", c"selected"));
        Bounds {
            valid: true,
            lo: v(0., 0.),
            hi: v(1., 2.),
        }
    });
    assert_eq!(levels, [c"f".to_owned(), c"b".to_owned()]);
    let pages = layout.view().field(c"sheets");
    assert!(pages.at(0).is(c"name", c"First Floor Plan"));
    assert!(pages.at(1).field(c"items").at(0).is(c"scale", c"1:100"));
}

/* Store each distinct image once, even if the same image has been copied
from another page or an undo restored it with a different key. */

fn store_picture(
    store: PlanRef<'_>,
    added: &mut PlanEdit<'_>,
    name: &CStr,
    data: &CStr,
    replacing: Option<&CStr>,
) -> Option<CString> {
    if added.view().kind() != OBJECT || data.is_empty() {
        return None;
    }
    let mut total = data.count_bytes();
    let mut entries = 0;
    for picture in store.children().chain(added.view().children()) {
        let Some(existing) = picture.key() else {
            continue;
        };
        let text = picture.as_text();
        if text == data {
            return Some(existing.to_owned());
        }
        if replacing != Some(existing) {
            total += text.count_bytes();
            entries += 1;
        }
    }
    if total > MAX_PICTURE_BYTES || entries >= MAX_PICTURES {
        return None;
    }
    let mut code = name.to_owned();
    let mut n = 1;
    while !store.field(&code).is_null() || !added.view().field(&code).is_null() {
        let suffix = format!("-{n}");
        code = join_text(&[b"pic-", cut(name, 90), suffix.as_bytes()]);
        n += 1;
    }
    added.set_text(&code, data);
    Some(code)
}

fn picture_name(o: PlanRef<'_>) -> CString {
    join_text(&[b"pic-", cut(o.id(), 100), b"-1"])
}

/// The pictures used by some items, or none if one is missing or they are
/// too large to copy.
pub(crate) fn gather_pictures(
    pending: PlanRef<'_>,
    store: PlanRef<'_>,
    items: PlanRef<'_>,
) -> Option<json::Owned> {
    let mut pictures = json::Owned::empty_object();
    let mut bytes = 0;
    for item in items.children() {
        let name = item.text(c"imageId");
        if name.is_empty() || !pictures.view().field(name).is_null() || !is_picture(item) {
            continue;
        }
        let mut data = pending.field(name);
        if data.is_null() {
            data = store.field(name);
        }
        let data = data.as_text();
        bytes += data.count_bytes();
        if data.is_empty() || bytes > MAX_PICTURE_BYTES || pictures.view().count() >= MAX_PICTURES {
            return None;
        }
        pictures.edit().set_text(name, data);
    }
    Some(pictures)
}

/// # Safety
/// The plan's picture store and the detached source layout must be
/// readable. Return an independently owned set of pictures.
#[no_mangle]
pub unsafe extern "C" fn copy_sheet_pictures(layout: *mut Json, items: *mut Json) -> *mut Json {
    let pending = unsafe { PlanRef::from_raw(layout) }.field(c"_pictures");
    let store = unsafe { PlanRef::from_raw(plan()) }.field(c"layoutImages");
    gather_pictures(pending, store, unsafe { PlanRef::from_raw(items) })
        .map_or(null_mut(), json::Owned::into_raw)
}

/// Check all names and sizes in a detached copy before changing either
/// the destination layout or the image references on the pasted items.
pub(crate) fn transfer_pictures(
    mut layout: PlanEdit<'_>,
    store: PlanRef<'_>,
    mut items: PlanEdit<'_>,
    pictures: PlanRef<'_>,
) -> bool {
    if pictures.count() == 0 {
        return true;
    }
    if layout.view().kind() != OBJECT {
        return false;
    }
    let extra = layout.view().field(c"_pictures");
    let mut added = if extra.is_null() {
        json::Owned::empty_object()
    } else if let Some(copy) = extra.duplicate() {
        copy
    } else {
        return false;
    };
    let mut names = HashMap::new();
    for picture in pictures.children() {
        let key = picture.key().unwrap_or_default();
        let Some(name) = store_picture(store, &mut added.edit(), key, picture.as_text(), None)
        else {
            return false;
        };
        names.insert(key, name);
    }
    for i in 0..items.view().count() {
        let mut row = items.at(i);
        if let Some(name) = names.get(row.view().text(c"imageId")) {
            row.set_text(c"imageId", name)
        }
    }
    if added.view().count() != 0 {
        layout.replace(c"_pictures", added)
    }
    true
}

/// # Safety
/// The destination layout and detached items are separately editable.
/// The pictures and current drawing's image store remain readable.
#[no_mangle]
pub unsafe extern "C" fn paste_sheet_pictures(
    layout: *mut Json,
    items: *mut Json,
    pictures: *mut Json,
) -> bool {
    let (layout, store, items, pictures) = unsafe {
        (
            PlanEdit::from_raw(layout),
            PlanRef::from_raw(plan()).field(c"layoutImages"),
            PlanEdit::from_raw(items),
            PlanRef::from_raw(pictures),
        )
    };
    transfer_pictures(layout, store, items, pictures)
}

/// The picture of an item, if nothing else in the layout uses it.
fn unused_picture(layout: PlanRef<'_>, o: PlanRef<'_>) -> Option<CString> {
    let name = o.text(c"imageId");
    let sheets = layout.field(c"sheets").children();
    let shared = once(layout.field(c"master"))
        .chain(sheets.map(|s| s.field(c"items")))
        .flat_map(|items| items.children())
        .any(|item| !item.same_node(o) && item.is(c"imageId", name));
    (!name.is_empty() && !shared).then(|| name.to_owned())
}

/// Page geometry is copied before adding items. No sheet or array
/// address is held through drawing, picture capture or a resize.
#[derive(Clone, Copy)]
pub(crate) struct SheetDestination {
    page: i32,
    frame: PaperFrame,
    area: Bounds,
}

impl SheetDestination {
    pub(crate) fn at(layout: PlanRef<'_>, page: i32) -> Option<Self> {
        let sheet = layout.field(c"sheets").at(page);
        if sheet.kind() != OBJECT {
            return None;
        }
        Some(Self {
            page,
            frame: frame_of(layout, sheet),
            area: area_of(layout, sheet),
        })
    }
    fn from_sheet(layout: PlanRef<'_>, sheet: PlanRef<'_>) -> Option<Self> {
        if sheet.kind() != OBJECT {
            return None;
        }
        if is_master(sheet) {
            Some(Self {
                page: -1,
                frame: frame_of(layout, sheet),
                area: area_of(layout, sheet),
            })
        } else {
            let index = layout
                .field(c"sheets")
                .children()
                .position(|s| s.same_node(sheet))?;
            Self::at(layout, index as i32)
        }
    }
}

/// Identify an item in the detached sheet draft by checked positions.
/// Page -1 is the separate master list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SheetItem {
    pub(crate) page: i32,
    pub(crate) index: i32,
}

impl SheetItem {
    fn rows(layout: PlanRef<'_>, page: i32) -> PlanRef<'_> {
        if page == -1 {
            layout.field(c"master")
        } else {
            layout.field(c"sheets").at(page).field(c"items")
        }
    }
    fn rows_edit(layout: PlanEdit<'_>, page: i32) -> PlanEdit<'_> {
        if page == -1 {
            layout.into_field(c"master")
        } else {
            layout
                .into_field(c"sheets")
                .into_at(page)
                .into_field(c"items")
        }
    }
    pub(crate) fn find(layout: PlanRef<'_>, item: *const Json) -> Option<Self> {
        if item.is_null() {
            return None;
        }
        (-1..layout.field(c"sheets").count()).find_map(|page| {
            let index = Self::rows(layout, page)
                .children()
                .position(|row| row.as_ptr() == item)?;
            Some(Self {
                page,
                index: index as i32,
            })
        })
    }
    pub(crate) fn view(self, layout: PlanRef<'_>) -> PlanRef<'_> {
        Self::rows(layout, self.page).at(self.index)
    }
    pub(crate) fn edit(self, layout: PlanEdit<'_>) -> PlanEdit<'_> {
        Self::rows_edit(layout, self.page).into_at(self.index)
    }

    /// Finish the picture copy before editing the item. No name borrowed
    /// from the drawing or draft is carried across a property replacement.
    fn embed(
        self,
        mut layout: PlanEdit<'_>,
        store: PlanRef<'_>,
        image: PlanRef<'_>,
        replace: bool,
    ) -> Option<CString> {
        let item = self.view(layout.view());
        if item.kind() != OBJECT {
            return None;
        }
        let name = picture_name(item);
        let previous = if replace {
            unused_picture(layout.view(), item)
        } else {
            None
        };
        let mut added = layout.ensure_object(c"_pictures");
        let stored = store_picture(
            store,
            &mut added,
            &name,
            image.text(c"dataUrl"),
            previous.as_deref(),
        );
        if let (Some(stored), Some(previous)) = (&stored, &previous) {
            if stored != previous {
                added.unset(previous)
            }
        }
        if !added.view().is_null() && added.view().count() == 0 {
            layout.unset(c"_pictures")
        }
        stored
    }

    pub(crate) fn replace_image(
        self,
        mut layout: PlanEdit<'_>,
        store: PlanRef<'_>,
        image: PlanRef<'_>,
    ) -> bool {
        if !self.view(layout.view()).is(c"kind", c"image")
            || !(image.num(c"width") > 0. && image.num(c"height") > 0.)
        {
            return false;
        }
        let Some(name) = self.embed(layout.reborrow(), store, image, true) else {
            return false;
        };
        let mut item = self.edit(layout);
        item.set_text(c"imageId", &name);
        size_picture(&mut item, image);
        item.set_text(c"title", image.text(c"name"));
        true
    }

    fn append(
        mut layout: PlanEdit<'_>,
        page: i32,
        kind: &CStr,
        level: Option<&CStr>,
    ) -> Option<Self> {
        if page != -1 && layout.view().field(c"sheets").at(page).kind() != OBJECT {
            return None;
        }
        let rows = Self::rows(layout.view(), page);
        let index = rows.count();
        if index >= MAX_ITEMS || (!rows.is_null() && rows.kind() != ARRAY) {
            return None;
        }
        let mut row = if page == -1 {
            layout.reborrow().into_new_entity(c"master", level)
        } else {
            layout
                .reborrow()
                .into_field(c"sheets")
                .into_at(page)
                .into_new_entity(c"items", level)
        };
        if row.view().is_null() {
            return None;
        }
        row.set_text(c"kind", kind);
        Some(Self { page, index })
    }

    pub(crate) fn add_image(
        mut layout: PlanEdit<'_>,
        page: i32,
        store: PlanRef<'_>,
        image: PlanRef<'_>,
        position: V,
    ) -> Option<Self> {
        let slot = Self::append(layout.reborrow(), page, c"image", None)?;
        if !slot.replace_image(layout.reborrow(), store, image) {
            Self::rows_edit(layout, page).remove(slot.index);
            return None;
        }
        slot.edit(layout).set_xy(position);
        Some(slot)
    }
}

/// Keep the width of a replaced picture, or fit a new one in four inches.
fn size_picture(o: &mut PlanEdit<'_>, image: PlanRef<'_>) {
    let w = image.num(c"width");
    let h = image.num(c"height");
    let k = if o.view().field(c"w").is_null() {
        4.0 / fmax(w, h)
    } else {
        o.view().num(c"w") / w
    };
    set_span(o, v(w * k, clamp(h * k, 0.05, 5000.0)));
}

/// # Safety
/// The draft and its items must stay live through image decoding. The
/// optional path is terminated. This legacy caller owns the layout.
#[no_mangle]
pub unsafe extern "C" fn replace_layout_picture(
    layout: *mut Json,
    o: *mut Json,
    path: *mut u16,
) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let _busy = EditorGuard::enter();
    let Some((image, _)) = picture_from_file(&path, 2048, false) else {
        return false;
    };
    let Some(slot) = SheetItem::find(unsafe { PlanRef::from_raw(layout) }, o) else {
        return false;
    };
    let store = unsafe { PlanRef::from_raw(plan()) }.field(c"layoutImages");
    slot.replace_image(unsafe { PlanEdit::from_raw(layout) }, store, image.view())
}

/// # Safety
/// The caller lends a live, exclusively editable draft and a sheet
/// belonging to it (or the master template) for the entire import.
#[no_mangle]
pub unsafe extern "C" fn layout_picture(
    layout: *mut Json,
    s: *mut Json,
    path: *mut u16,
    at0: V,
) -> bool {
    if !on_editor_thread() || s.is_null() {
        return false;
    }
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let _busy = EditorGuard::enter();
    let Some((image, _)) = picture_from_file(&path, 2048, false) else {
        return false;
    };
    let Some(destination) =
        (unsafe { SheetDestination::from_sheet(PlanRef::from_raw(layout), PlanRef::from_raw(s)) })
    else {
        return false;
    };
    let page = destination.page;
    let store = unsafe { PlanRef::from_raw(plan()) }.field(c"layoutImages");
    SheetItem::add_image(
        unsafe { PlanEdit::from_raw(layout) },
        page,
        store,
        image.view(),
        at0,
    )
    .is_some()
}

pub(crate) fn side_title(side: &CStr) -> &'static CStr {
    match side.to_bytes() {
        b"back" => c"Rear Elevation",
        b"left" => c"Left Elevation",
        b"right" => c"Right Elevation",
        _ => c"Front Elevation",
    }
}

/// # Safety
/// `side` must be terminated text.
#[no_mangle]
pub unsafe extern "C" fn elevation_title(side: *mut i8) -> *mut i8 {
    key(side_title(CStr::from_ptr(side)))
}

/// Name a plan after its floor, spelling out the first ten numbers.
pub(crate) fn floor_title(name: &CStr) -> CString {
    const ORDINALS: [&str; 10] = [
        "First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth", "Ninth",
        "Tenth",
    ];
    let name = after_space(name.to_bytes());
    if starts_with_ignoring_case(name, b"floor") || starts_with_ignoring_case(name, b"level") {
        if let Some((n, rest)) = leading_number(after_space(&name[5..])) {
            if after_space(rest).is_empty() {
                let ordinal = usize::try_from(n - 1).ok().and_then(|i| ORDINALS.get(i));
                let title = match ordinal {
                    Some(ordinal) => format!("{ordinal} Floor Plan"),
                    None => format!("Floor {n} Plan"),
                };
                return c_string(title.into_bytes());
            }
        }
    }
    let mut n = name
        .iter()
        .rposition(|&b| !is_space(b))
        .map_or(0, |i| i + 1);
    if n > 240 {
        n = 240;
        while n != 0 && name[n] & 192 == 128 {
            n -= 1;
        }
    }
    if n == 0 {
        return c"Floor Plan".to_owned();
    }
    let mut title = name[..n].to_ascii_lowercase();
    let mut start = true;
    for b in &mut title {
        if start {
            b.make_ascii_uppercase();
        }
        start = !b.is_ascii_alphanumeric() && *b != b'_';
    }
    if n < 4 || !title[n - 4..].eq_ignore_ascii_case(b"plan") {
        title.extend_from_slice(b" Plan");
    }
    c_string(title)
}

/// # Safety
/// `buf` must have room for 256 bytes.
#[no_mangle]
pub unsafe extern "C" fn plan_title(l: *mut Json, buf: *mut i8) {
    write_text(buf, 256, &floor_title(PlanRef::from_raw(l).text(c"name")));
}

pub(crate) fn area_of(layout: PlanRef<'_>, s: PlanRef<'_>) -> Bounds {
    let b = frame_of(layout, s);
    let start = b.m + b.pad;
    Bounds {
        lo: v(start, start),
        hi: v(b.w - start - b.right, b.h - start - b.bottom),
        valid: true,
    }
}

fn fit_elevation(o: &mut PlanEdit<'_>, drawn: Bounds, size: V, metric: bool) {
    let (center, ext) = if drawn.valid {
        (middle(drawn), extent(drawn))
    } else {
        (v(0.0, 96.0), v(480.0, 240.0))
    };
    let range = if metric { FIRST_METRIC..=11 } else { 0..=4 };
    let best = last_fit(range, |divisor| {
        ext.x <= (size.x - 0.5) * divisor && ext.y <= (size.y - 0.5) * divisor
    });
    o.set_text(c"scale", SCALES[best].0);
    o.set_number(c"cx", center.x);
    o.set_number(c"cy", center.y);
}

#[no_mangle]
pub unsafe extern "C" fn number_all(a: *mut Json) {
    number_pages(unsafe { PlanEdit::from_raw(a) })
}

pub(crate) fn number_pages(mut sheets: PlanEdit<'_>) {
    let number = sheet_number(sheets.view().at(0).text(c"number"), 1);
    for i in 0..sheets.view().count() {
        let mut sheet = sheets.at(i);
        sheet.unset(c"customNumber");
        sheet.set_text(c"number", &number);
    }
    renumber_sheets(&mut sheets);
}

fn refit_plan(o: &mut PlanEdit<'_>, drawn: Bounds) {
    let linked = follows_plan(o.view());
    let (center, ext) = if linked {
        let center = v(o.view().num(c"cx"), o.view().num(c"cy"));
        (center, extent(extent_about(drawn, center)))
    } else if drawn.valid {
        (middle(drawn), extent(drawn))
    } else {
        (v(0.0, 0.0), v(600.0, 420.0))
    };
    let space = span(o.view());
    let current = scale_of(o.view());
    let metric = !imperial_scale(current);
    let fits = |divisor| {
        let least = least_extent(divisor);
        fmax(least, ext.x) <= (space.x - 0.4) * divisor
            && fmax(least, ext.y) <= (space.y - 0.4) * divisor
    };
    let large = if !is_detail(o.view()) {
        None
    } else if SCALES[current].1 == 1.0 && fits(1.0) {
        // Keep full size once it has been chosen and still fits.
        Some(current)
    } else {
        enlarged_fit(metric, fits)
    };
    let best = large.unwrap_or_else(|| last_fit(standard_scales(metric), fits));
    o.set_text(c"scale", SCALES[best].0);
    o.set_number(c"cx", center.x);
    o.set_number(c"cy", center.y);
}

/// # Safety
/// The editor owns the live drawing. The detached sheet item must be
/// independent of any temporarily selected layers.
pub(crate) unsafe fn refit_sheet_item(mut item: PlanEdit<'_>) {
    if item.view().is(c"kind", c"elevation") {
        let size = span(item.view());
        let drawn = unsafe { sheet_view_extent(item.view()) };
        fit_elevation(&mut item, drawn, size, metric_plan());
    } else if item.view().is(c"kind", c"plan") {
        sync_plan_view(&mut item, unsafe { PlanRef::from_raw(plan()) });
        let drawn = unsafe { measured_sheet_extent(item.view()) };
        refit_plan(&mut item, drawn)
    }
}

/// # Safety
/// Native callers lend an exclusive sheet item on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn refit_box(o: *mut Json) {
    unsafe { refit_sheet_item(PlanEdit::from_raw(o)) }
}

fn label_space(o: PlanRef<'_>) -> f64 {
    if o.flag(c"showTitle") && kind_is(o, &[c"view3d", c"plan", c"elevation"]) {
        0.4
    } else {
        0.0
    }
}

/// A smaller size for an item too large for the paper, or none if it fits.
fn reduced(o: PlanRef<'_>, size: V) -> Option<V> {
    let dim = span(o);
    let h = size.y - label_space(o);
    if is_two_point(o) || !(dim.x > size.x || dim.y > h) {
        return None;
    }
    Some(if is_picture(o) {
        let factor = fmin(size.x / fmax(dim.x, 0.05), h / fmax(dim.y, 0.05));
        mul(dim, factor)
    } else if kind_is(o, &[c"text", c"table", c"schedule"]) {
        v(fmin(size.x, dim.x), dim.y)
    } else {
        v(fmin(size.x, dim.x), fmin(h, dim.y))
    })
}

/// Move bounds inside an area. The top left corner wins if they do not fit.
fn corner_within(area: Bounds, b: Bounds, label: f64) -> V {
    let ext = extent(b);
    v(
        clamp(b.lo.x, area.lo.x, fmax(area.lo.x, area.hi.x - ext.x)),
        clamp(
            b.lo.y,
            area.lo.y,
            fmax(area.lo.y, area.hi.y - ext.y - label),
        ),
    )
}

/// An edit to an ordinary page, the page template, or a separate
/// native draft. Borrow the layout again after each item changes so
/// subsequent labels see the scales already chosen on this page.
pub(crate) enum PaperEdit<'a> {
    Page(PlanEdit<'a>, i32),
    Template(PlanEdit<'a>, PlanRef<'a>),
    Separate(PlanRef<'a>, PlanEdit<'a>),
}

impl PaperEdit<'_> {
    fn view(&self) -> (PlanRef<'_>, PlanRef<'_>) {
        match self {
            Self::Page(layout, i) => (layout.view(), layout.view().field(c"sheets").at(*i)),
            Self::Template(layout, page) => (layout.view(), *page),
            Self::Separate(layout, page) => (*layout, page.view()),
        }
    }
    fn item(&mut self, i: i32) -> PlanEdit<'_> {
        match self {
            Self::Page(layout, index) => SheetItem {
                page: *index,
                index: i,
            }
            .edit(layout.reborrow()),
            Self::Template(layout, _) => layout.field(c"master").into_at(i),
            Self::Separate(_, page) => page.field(c"items").into_at(i),
        }
    }
    /// # Safety
    /// The editor owns the live drawing and measurement caches. No
    /// callbacks can replace the sheet being adjusted.
    pub(crate) unsafe fn adjust(mut self) {
        let (layout, page) = self.view();
        let area = area_of(layout, page);
        let size = extent(area);
        let count = page_items(layout, page).count();
        for index in 0..count {
            let mut row = self.item(index);
            if let Some(dim) = reduced(row.view(), size) {
                set_span(&mut row, dim);
                unsafe { refit_sheet_item(row) };
            }
            let (layout, page) = self.view();
            let item = page_items(layout, page).at(index);
            let b = unsafe { page_item_bounds(layout, page, item) };
            let corner = corner_within(area, b, label_space(item));
            let pos = add(item.xy(), sub(corner, b.lo));
            self.item(index).set_xy(pos);
        }
    }
}

/// # Safety
/// The editor thread lends a writable layout and a member page, a
/// template descriptor or a separately allocated editable page.
#[no_mangle]
pub unsafe extern "C" fn adjust_paper(layout: *mut Json, s: *mut Json) {
    if s.is_null() {
        return;
    }
    let (base, page) = unsafe { (PlanRef::from_raw(layout), PlanRef::from_raw(s)) };
    if is_master(page) {
        if let Some(copy) = page.duplicate() {
            unsafe { PaperEdit::Template(PlanEdit::from_raw(layout), copy.view()).adjust() }
        }
    } else if let Some(i) = base
        .field(c"sheets")
        .children()
        .position(|row| row.same_node(page))
    {
        unsafe { PaperEdit::Page(PlanEdit::from_raw(layout), i as i32).adjust() }
    } else {
        unsafe { PaperEdit::Separate(base, PlanEdit::from_raw(s)).adjust() }
    }
}

/// Find the leftmost free space of a size, then the highest. Test the top
/// and bottom edges of placed items. Sweeping rectangles in left-to-right
/// order avoids a scan of every point on large drawing sheets.
fn vacant_position(area: Bounds, taken: &mut [Bounds], size: V, gap: f64) -> Option<V> {
    crt_sort(taken, |a, b| {
        a.lo.x.partial_cmp(&b.lo.x).unwrap_or(Ordering::Equal)
    });
    let mut best: Option<V> = None;
    for y in once(area.lo.y).chain(taken.iter().map(|r| r.hi.y + gap)) {
        let mut p = v(area.lo.x, y);
        if p.y + size.y > area.hi.y + EPSILON || p.y < area.lo.y {
            continue;
        }
        for r in &*taken {
            if r.lo.x >= p.x + size.x + gap - EPSILON {
                break;
            }
            if r.hi.x > p.x - gap + EPSILON
                && r.lo.y < p.y + size.y + gap - EPSILON
                && r.hi.y > p.y - gap + EPSILON
            {
                p.x = r.hi.x + gap;
            }
        }
        if p.x + size.x > area.hi.x + EPSILON {
            continue;
        }
        let better = best.map_or(true, |best| {
            p.x < best.x - EPSILON || (fabs(p.x - best.x) <= EPSILON && p.y < best.y)
        });
        if better {
            best = Some(p);
        }
        // Nothing can come before the corner itself.
        if best.is_some_and(|p| p.x <= area.lo.x + EPSILON && p.y <= area.lo.y + EPSILON) {
            break;
        }
    }
    best
}

/// Measured once before trying size alternatives. Keep the space for
/// captions separate from the drawing bounds used by wrapped tables.
#[derive(Default)]
pub(crate) struct PageSpace {
    occupied: Vec<(Bounds, f64)>,
}

impl PageSpace {
    /// # Safety
    /// Computing text and schedule sizes uses the current drawing and
    /// schedule cache on the editor thread. No sheet item is edited.
    pub(crate) unsafe fn measure(
        layout: PlanRef<'_>,
        sheet: PlanRef<'_>,
        skip: *const Json,
    ) -> Self {
        let mut occupied = Vec::new();
        for row in page_items(layout, sheet).children() {
            if row.as_ptr() == skip || is_hidden(layout, row) {
                continue;
            }
            let bounds = unsafe { page_item_bounds(layout, sheet, row) };
            occupied.push((bounds, label_space(row)));
        }
        Self { occupied }
    }

    pub(crate) fn occupy(&mut self, bounds: Bounds) {
        self.occupied.push((bounds, 0.));
    }

    pub(crate) fn position(&self, area: Bounds, size: V, gap: f64) -> Option<V> {
        let most = extent(area);
        if size.x > most.x + EPSILON || size.y > most.y + EPSILON {
            return None;
        }
        let mut taken = self
            .occupied
            .iter()
            .map(|&(mut bounds, height)| {
                bounds.hi.y += height;
                bounds
            })
            .collect::<Vec<_>>();
        vacant_position(area, &mut taken, size, gap)
    }

    pub(crate) fn right_edge(&self, x: f64, area: Bounds, gap: f64) -> f64 {
        let mut right = area.hi.x;
        for &(rect, _) in &self.occupied {
            if rect.lo.x > x && rect.hi.y > area.lo.y && rect.lo.y < area.hi.y {
                right = fmin(right, rect.lo.x - gap);
            }
        }
        right
    }
}

/// # Safety
/// The layout, page and current drawing must remain readable. The
/// optional skip pointer is only compared. The output slot is writable.
#[no_mangle]
pub unsafe extern "C" fn sheet_space(
    layout: *mut Json,
    s: *mut Json,
    skip: *mut Json,
    size: V,
    gap: f64,
    pos: *mut V,
) -> bool {
    if pos.is_null() {
        return false;
    }
    let (layout, page) = unsafe { (PlanRef::from_raw(layout), PlanRef::from_raw(s)) };
    let area = area_of(layout, page);
    let most = extent(area);
    if size.x > most.x + EPSILON || size.y > most.y + EPSILON {
        return false;
    }
    let space = unsafe { PageSpace::measure(layout, page, skip) };
    let Some(origin) = space.position(area, size, gap) else {
        return false;
    };
    unsafe { pos.write(origin) };
    true
}

pub(crate) fn free_placement(space: &PageSpace, area: Bounds, item: PlanRef<'_>) -> Option<(V, V)> {
    let full = span(item);
    let label = v(0., label_space(item));
    let factors: &[f64] = if is_picture(item) {
        &[1., 0.75, 0.55, 0.4]
    } else {
        &[1.]
    };
    factors.iter().find_map(|&factor| {
        let dim = mul(full, factor);
        space
            .position(area, add(dim, label), 0.12)
            .map(|pos| (pos, dim))
    })
}

/// # Safety
/// The layout and page are readable and the indicated item is editable.
/// Reading the other items uses the editor's current drawing.
#[no_mangle]
pub unsafe extern "C" fn free_position(layout: *mut Json, s: *mut Json, o: *mut Json) {
    let (layout, sheet) = unsafe { (PlanRef::from_raw(layout), PlanRef::from_raw(s)) };
    if o.is_null() || page_items(layout, sheet).count() < 2 {
        return;
    }
    let space = unsafe { PageSpace::measure(layout, sheet, o) };
    if let Some((pos, dim)) = free_placement(&space, area_of(layout, sheet), unsafe {
        PlanRef::from_raw(o)
    }) {
        let mut item = unsafe { PlanEdit::from_raw(o) };
        item.set_xy(pos);
        set_span(&mut item, dim);
    }
}

/// The ends of a line, with the offset grip third.
fn line_grips(o: PlanRef<'_>) -> [V; 3] {
    let a = o.xy();
    let b = add(a, span(o));
    [a, b, add(mul(add(a, b), 0.5), dimension_shift(o))]
}

/// Corners clockwise from the top left, then the middle of each edge.
fn box_grips(b: Bounds) -> [V; 8] {
    let corners = [b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)];
    std::array::from_fn(|i| {
        if i < 4 {
            corners[i]
        } else {
            mul(add(corners[i - 4], corners[(i - 3) % 4]), 0.5)
        }
    })
}

/// The native line format writes the offset point for both lines and
/// dimensions. Only dimensions expose that third point for picking.
pub(crate) enum SheetGrips {
    None,
    Line { points: [V; 3], dimension: bool },
    Box([V; 8]),
}

impl SheetGrips {
    fn stored(&self) -> &[V] {
        match self {
            Self::None => &[],
            Self::Line { points, .. } => points,
            Self::Box(points) => points,
        }
    }
    pub(crate) fn visible(&self) -> &[V] {
        match self {
            Self::Line {
                points,
                dimension: false,
            } => &points[..2],
            _ => self.stored(),
        }
    }
}

/// # Safety
/// The editor's schedule cache is available for measuring this page.
pub(crate) unsafe fn page_grips(
    layout: PlanRef<'_>,
    page: PlanRef<'_>,
    item: PlanRef<'_>,
) -> SheetGrips {
    if item.is_null() || is_hidden(layout, item) {
        return SheetGrips::None;
    }
    if is_two_point(item) {
        return SheetGrips::Line {
            points: line_grips(item),
            dimension: item.is(c"kind", c"dim"),
        };
    }
    SheetGrips::Box(box_grips(unsafe { page_item_bounds(layout, page, item) }))
}

/// # Safety
/// The native layout, page and item are readable on the editor thread.
/// A non-null output must hold eight independent writable points.
#[no_mangle]
pub unsafe extern "C" fn sheet_grips(
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    out: *mut V,
) -> i32 {
    if out.is_null() {
        return 0;
    }
    let grips = unsafe {
        page_grips(
            PlanRef::from_raw(layout),
            PlanRef::from_raw(s),
            PlanRef::from_raw(o),
        )
    };
    let points = grips.stored();
    // SAFETY: the temporary contains at most eight points, separate
    // from the caller's buffer. Leave any unused elements untouched.
    unsafe { std::ptr::copy_nonoverlapping(points.as_ptr(), out, points.len()) };
    grips.visible().len() as i32
}

#[test]
fn line_grips_preserve_the_native_offset_but_hide_it_from_hit_testing() {
    let line =
        json::Owned::from_bytes(br#"{"kind":"line","x":1,"y":2,"w":3,"h":5,"offset":0}"#).unwrap();
    let mut points = [v(-10., -10.); 8];
    // SAFETY: no schedule or editor state for a line. The fixed buffer
    // has room for every kind of item.
    let count = unsafe {
        sheet_grips(
            null_mut(),
            null_mut(),
            line.as_ptr().cast_mut(),
            points.as_mut_ptr(),
        )
    };
    assert_eq!(count, 2);
    assert_eq!(points[1].x, 4.);
    assert_eq!(points[1].y, 7.);
    assert_eq!(points[2].x, 2.5);
    assert_eq!(points[2].y, 4.5);
    assert_eq!(points[3].x, -10.);
}

/* Store a compact fallback with the link. The camera still owns its
notes, image assets and render settings. */

/// # Safety
/// The item must be editable and the camera must be readable for this
/// call. A native camera may come from the item's previous pose.
#[no_mangle]
pub unsafe extern "C" fn link_sheet_camera(o: *mut Json, source: *mut Json) {
    let camera = unsafe { PlanRef::from_raw(source) }.duplicate();
    let source = camera
        .as_ref()
        .map_or_else(PlanRef::empty, json::Owned::view);
    link_sheet_source(unsafe { PlanEdit::from_raw(o) }, source)
}

pub(crate) fn link_sheet_source(mut item: PlanEdit<'_>, camera: PlanRef<'_>) {
    const KEYS: [&CStr; 9] = [
        c"kind",
        c"view",
        c"position",
        c"target",
        c"fov",
        c"clip",
        c"section",
        c"levelId",
        c"showCeilings",
    ];
    item.set_text(c"cameraId", camera.id());
    if camera.field(c"position").is_null() || camera.field(c"target").is_null() {
        return;
    }
    let mut pose = json::Owned::empty_object();
    for name in KEYS {
        if let Some(value) = camera.field(name).duplicate() {
            pose.edit().replace(name, value);
        }
    }
    item.replace(c"pose", pose);
}

/// The width to height ratio of the 3D window, within sensible limits.
fn view_ratio(width: i32, height: i32) -> f64 {
    let ratio = f64::from(width) / fmax(1.0, f64::from(height));
    if ratio < 0.5 || ratio > 3.0 {
        1.5
    } else {
        ratio
    }
}

/// Reduce an item about its middle.
fn shrink_item(o: &mut PlanEdit<'_>, size: V) {
    let pos = add(o.view().xy(), mul(sub(span(o.view()), size), 0.5));
    o.set_xy(pos);
    set_span(o, size);
}

/// # Safety
/// Read floor, camera and plot settings on the editor thread. The draft
/// must be independent of the live drawing and view state.
unsafe fn add_sheet_view(
    mut layout: PlanEdit<'_>,
    destination: SheetDestination,
    cmd: i32,
    camera: PlanRef<'_>,
    side: &CStr,
) -> Option<SheetItem> {
    let kind = match cmd {
        LY_PLAN => c"plan",
        LY_ELEVATION => c"elevation",
        _ => c"view3d",
    };
    let slot = SheetItem::append(layout.reborrow(), destination.page, kind, None)?;
    let mut size = extent(destination.area);
    size.y -= 0.4;
    let mut item = slot.edit(layout);
    item.set_flag(c"generatedTitle", true);
    item.set_flag(c"showTitle", true);
    item.set_xy(destination.area.lo);
    set_span(&mut item, size);
    if cmd == LY_PLAN {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let level = if camera.is_null() {
            drawing.field(c"levels").at(app().level.get())
        } else {
            camera
        };
        unsafe {
            floor_view(
                item,
                destination.frame,
                level,
                drawing.text(c"activeLayerSet"),
                None,
            )
        };
    } else if cmd == LY_ELEVATION {
        if camera.is_null() {
            item.set_text(c"side", side);
            item.set_text(c"title", side_title(side));
        } else {
            link_sheet_source(item.reborrow(), camera);
            item.set_text(c"title", camera.text(c"name"));
        }
        let drawn = unsafe { sheet_view_extent(item.view()) };
        fit_elevation(&mut item, drawn, size, metric_plan());
    } else {
        item.set_text(c"style", c"image");
        item.set_flag(c"border", true);
        if camera.is_null() {
            item.set_text(c"title", c"3D View");
            item.replace(c"pose", unsafe { captured_camera() });
        } else {
            item.set_text(c"title", camera.text(c"name"));
            if camera.id().is_empty() {
                item.replace(c"pose", camera.duplicate()?);
            } else {
                link_sheet_source(item.reborrow(), camera);
            }
        }
        let ratio = view_ratio(app().width.get(), app().height.get());
        let dim = v(fmin(size.x, size.y * ratio), fmin(size.y, size.x / ratio));
        shrink_item(&mut item, dim);
    }
    Some(slot)
}

/// # Safety
/// The sheet belongs to this editor-thread draft or is its master
/// template. The optional camera or floor and terminated side name
/// are outside the layout. The returned row belongs to the draft.
#[no_mangle]
pub unsafe extern "C" fn sheet_view(
    layout: *mut Json,
    s: *mut Json,
    cmd: i32,
    source: *mut Json,
    side: *mut i8,
) -> *mut Json {
    let mut layout = unsafe { PlanEdit::from_raw(layout) };
    let Some(page) = SheetDestination::from_sheet(layout.view(), unsafe { PlanRef::from_raw(s) })
    else {
        return null_mut();
    };
    let side = if side.is_null() {
        c"front"
    } else {
        unsafe { CStr::from_ptr(side) }
    };
    let Some(item) = (unsafe {
        add_sheet_view(
            layout.reborrow(),
            page,
            cmd,
            PlanRef::from_raw(source),
            side,
        )
    }) else {
        return null_mut();
    };
    item.edit(layout).as_mut_ptr()
}

/// # Safety
/// The page, layout and item are readable for this calculation.
#[no_mangle]
pub unsafe extern "C" fn sheet_placement(
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    center: V,
    snap: bool,
) -> V {
    let area = unsafe { area_of(PlanRef::from_raw(layout), PlanRef::from_raw(s)) };
    placed_position(area, unsafe { PlanRef::from_raw(o) }, center, snap)
}

pub(crate) fn placed_position(area: Bounds, item: PlanRef<'_>, center: V, snap: bool) -> V {
    let dim = span(item);
    let pos = sheet_point(sub(center, mul(dim, 0.5)), snap);
    let mut last = sub(area.hi, dim);
    last.y -= label_space(item);
    v(
        clamp(pos.x, area.lo.x, fmax(area.lo.x, last.x)),
        clamp(pos.y, area.lo.y, fmax(area.lo.y, last.y)),
    )
}

/// Pixels for a picture of this size on paper.
fn picture_pixels(dim: V) -> (i32, i32) {
    let factor = fmin(160.0, 3000.0 / fmax(dim.x, dim.y));
    let pixels = |inches: f64| fmax(1.0, round(inches * factor)) as i32;
    (pixels(dim.x), pixels(dim.y))
}

/// # Safety
/// Picture capture requires the active editor's rendering context.
/// The drawing and layout are independent. Only the owned request
/// and checked destination survive a render.
unsafe fn static_picture(
    mut layout: PlanEdit<'_>,
    slot: SheetItem,
    request: CameraRequest,
) -> bool {
    let (w, h) = picture_pixels(span(slot.view(layout.view())));
    let mut image = json::Owned::empty_object();
    if !unsafe { encode_camera(image.edit(), request, w, h) } {
        return false;
    }
    let store = unsafe { PlanRef::from_raw(plan()) }.field(c"layoutImages");
    let Some(name) = slot.embed(layout.reborrow(), store, image.view(), false) else {
        return false;
    };
    let mut item = slot.edit(layout);
    item.set_text(c"kind", c"image");
    item.set_text(c"imageId", &name);
    for field in [c"style", c"pose", c"cameraId", c"showTitle"] {
        item.unset(field);
    }
    true
}

/// # Safety
/// Measure a disconnected sheet under the current editor's plot settings.
unsafe fn size_elevation(mut item: PlanEdit<'_>, camera: PlanRef<'_>, scale: Option<usize>) {
    if let Some(&(name, _)) = scale.and_then(|i| SCALES.get(i)) {
        item.set_text(c"scale", name);
    }
    let dim = span(item.view());
    let factor = 1.0 / divisor_of(item.view());
    let mut size = dim;
    if camera.is_null() {
        let drawn = unsafe { sheet_view_extent(item.view()) };
        if drawn.valid {
            size = add(mul(extent(drawn), factor), v(0.6, 0.6));
        }
    } else {
        let h = clamp(camera.number(c"fov", 240.0), 24., 100000.);
        let t = camera_plan_point(camera, c"target");
        let forward = sub(t, camera_plan_point(camera, c"position"));
        if length(forward) > EPSILON {
            item.set_number(c"cx", dot(perp(unit(forward)), t));
            item.set_number(c"cy", camera.field(c"target").num(c"y"));
        }
        size = mul(v(h * 1.6, h), factor);
    }
    let size = v(fmin(dim.x, size.x), fmin(dim.y, size.y));
    shrink_item(&mut item, size);
}

/// # Safety
/// Read the current scene and render only on the editor thread. The
/// layout and source must stay independent of the live rendering state.
unsafe fn send_3d(
    mut layout: PlanEdit<'_>,
    page: SheetDestination,
    source: PlanRef<'_>,
    options: PlanRef<'_>,
) -> Option<SheetItem> {
    let automatic = if source.is_null() && one_of(options, c"view", &[c"front", c"rear"]) {
        let rear = options.is(c"view", c"rear");
        let bounds = unsafe {
            drawing_extent(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
                None,
            )
        };
        let mut pose = overview_pose(bounds, rear);
        pose.edit().set_text(c"name", perspective_title(rear));
        Some(pose)
    } else {
        None
    };
    let camera = automatic.as_ref().map_or(source, json::Owned::view);
    let slot = unsafe { add_sheet_view(layout.reborrow(), page, LY_3D, camera, c"front")? };
    let mut item = slot.edit(layout.reborrow());
    let dim = span(item.view());
    let factor = fmin(1., fmax(4. / fmax(dim.x, 0.05), 0.55));
    shrink_item(&mut item, mul(dim, factor));
    if options.is(c"style", c"picture") {
        let source = if camera.is_null() {
            item.view().field(c"pose")
        } else {
            camera
        };
        let request = CameraRequest::capture(source);
        if !request
            .is_some_and(|request| unsafe { static_picture(layout.reborrow(), slot, request) })
        {
            SheetItem::rows_edit(layout, slot.page).remove(slot.index);
            return None;
        }
    } else if options.is(c"style", c"lines") {
        item.set_text(c"style", c"lines");
    } else if options.is(c"style", c"always") {
        item.set_flag(c"always", true);
    }
    Some(slot)
}

/// # Safety
/// The detached draft belongs to this editor-thread operation. Source
/// and options must not overlap live fields changed by view rendering.
pub(crate) unsafe fn place_sheet_view(
    mut layout: PlanEdit<'_>,
    page: SheetDestination,
    cmd: i32,
    source: PlanRef<'_>,
    options: PlanRef<'_>,
) -> Option<SheetItem> {
    let scale = if options.has(c"scale") {
        chosen_scale(options)
    } else {
        None
    };
    match cmd {
        LY_PLAN if !source.is_null() => {
            let detail = options.text(c"detailId");
            let def = unsafe { PlanRef::from_raw(plan()) }
                .field(c"cadBlockDefs")
                .find_id(detail);
            if !detail.is_empty() && def.is_null() {
                return None;
            }
            let slot = SheetItem::append(layout.reborrow(), page.page, c"plan", None)?;
            if !def.is_null() {
                let mut item = slot.edit(layout);
                item.set_text(c"detailId", detail);
                item.set_text(
                    c"detailNumber",
                    &detail_number(options.text(c"detailNumber")),
                );
                unsafe {
                    floor_view(
                        item.reborrow(),
                        page.frame,
                        source,
                        options.text(c"layerSetId"),
                        scale,
                    )
                };
                item.set_text(c"title", detail_name(def));
                return Some(slot);
            }
            let mut item = slot.edit(layout.reborrow());
            if options.flag(c"followView") {
                item.set_flag(c"followView", true);
            }
            unsafe { floor_view(item, page.frame, source, options.text(c"layerSetId"), scale) };
            Some(slot)
        }
        LY_ELEVATION => {
            let slot = unsafe {
                add_sheet_view(
                    layout.reborrow(),
                    page,
                    LY_ELEVATION,
                    source,
                    options.text(c"view"),
                )?
            };
            unsafe { size_elevation(slot.edit(layout), source, scale) };
            Some(slot)
        }
        LY_3D => unsafe { send_3d(layout, page, source, options) },
        _ => None,
    }
}

/// # Safety
/// Use on the editor thread with an exclusively owned draft and its
/// page or master. Source and options are independent readable trees.
/// The returned item is owned by the layout.
#[no_mangle]
pub unsafe extern "C" fn send_sheet_view(
    layout: *mut Json,
    s: *mut Json,
    cmd: i32,
    source: *mut Json,
    options: *mut Json,
) -> *mut Json {
    let mut layout = unsafe { PlanEdit::from_raw(layout) };
    let Some(page) = SheetDestination::from_sheet(layout.view(), unsafe { PlanRef::from_raw(s) })
    else {
        return null_mut();
    };
    let Some(slot) = (unsafe {
        place_sheet_view(
            layout.reborrow(),
            page,
            cmd,
            PlanRef::from_raw(source),
            PlanRef::from_raw(options),
        )
    }) else {
        return null_mut();
    };
    slot.edit(layout).as_mut_ptr()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LevelPlan {
    Empty,
    Floor,
    Foundation,
}

/// Choose the plan to draw for a level. One with only foundation walls gets
/// a foundation plan.
pub(crate) fn level_plan(p: PlanRef<'_>, level: &CStr) -> LevelPlan {
    let on_level = |o: &PlanRef<'_>| o.is(c"levelId", level);
    let mut walls = p.field(c"walls").children().filter(on_level).peekable();
    if walls.peek().is_some() {
        return if walls.all(|w| w.is(c"kind", c"foundation")) {
            LevelPlan::Foundation
        } else {
            LevelPlan::Floor
        };
    }
    let groups = [
        c"objects",
        c"cadShapes",
        c"slabs",
        c"stairs",
        c"dimensions",
        c"annotations",
        c"decks",
        c"piers",
        c"roofPlanes",
    ];
    if groups
        .iter()
        .any(|group| p.field(group).children().any(|o| on_level(&o)))
    {
        LevelPlan::Floor
    } else {
        LevelPlan::Empty
    }
}

fn named_page(layout: &mut PlanEdit<'_>, label: &CStr) -> Option<SheetDestination> {
    if layout.view().field(c"sheets").count() >= MAX_SHEETS {
        return None;
    }
    let page = append_page(layout, label)?;
    SheetDestination::at(layout.view(), page)
}

/// # Safety
/// The drawing and selected floor must remain live on the editor thread.
/// The draft being filled is independent of that drawing.
unsafe fn default_plan_page(
    mut layout: PlanEdit<'_>,
    level: PlanRef<'_>,
    name: Option<&CStr>,
    layer: &CStr,
) -> bool {
    let Some(dest) = named_page(&mut layout, c"Sheet") else {
        return false;
    };
    let Some(slot) = SheetItem::append(layout.reborrow(), dest.page, c"plan", None) else {
        return false;
    };
    let mut item = slot.edit(layout.reborrow());
    unsafe { floor_view(item.reborrow(), dest.frame, level, layer, None) };
    if let Some(title) = name {
        item.set_text(c"title", title);
    }
    let title = item.view().text(c"title").to_owned();
    layout
        .field(c"sheets")
        .at(dest.page)
        .set_text(c"name", &title);
    true
}

/// Center one of four elevations in its quarter of the page, resting on the
/// bottom edge. The extent includes a margin around the drawing.
fn elevation_place(area: Bounds, size: V, drawn: Bounds, scale: f64, index: usize) -> (V, V) {
    let mut ext = add(mul(extent(drawn), 1.0 / scale), v(0.5, 0.5));
    ext.x = fmin(ext.x, size.x);
    ext.y = fmin(ext.y, size.y);
    let column = (index % 2) as f64;
    let row = (index / 2) as f64;
    let offset = v(
        column * (size.x + 0.5) + (size.x - ext.x) * 0.5,
        row * (size.y + 0.9) + size.y - ext.y,
    );
    (add(area.lo, offset), ext)
}

/// # Safety
/// Each plot uses the current editor's scene. The page belongs to this
/// private draft, separate from the live drawing.
pub(crate) unsafe fn place_elevations(
    mut layout: PlanEdit<'_>,
    page: SheetDestination,
    scale: Option<usize>,
) -> bool {
    let items = SheetItem::rows(layout.view(), page.page);
    let before = items.count();
    if items.kind() != ARRAY || before > MAX_ITEMS - 4 || scale.is_some_and(|i| i >= SCALES.len()) {
        return false;
    }
    let size = mul(sub(extent(page.area), v(0.5, 1.3)), 0.5);
    let mut views = Vec::with_capacity(4);
    let mut most = v(0., 0.);
    for side in [c"front", c"back", c"left", c"right"] {
        let Some(slot) = (unsafe {
            add_sheet_view(
                layout.reborrow(),
                page,
                LY_ELEVATION,
                PlanRef::empty(),
                side,
            )
        }) else {
            break;
        };
        let drawn = unsafe { sheet_view_extent(slot.view(layout.view())) };
        if !drawn.valid {
            break;
        }
        let ext = extent(drawn);
        most = v(fmax(most.x, ext.x), fmax(most.y, ext.y));
        views.push((slot, drawn));
    }
    if views.len() != 4 {
        let mut rows = SheetItem::rows_edit(layout, page.page);
        for i in (before..rows.view().count()).rev() {
            rows.remove(i);
        }
        return false;
    }
    let half = mul(most, 0.5);
    let metric = metric_plan();
    for (i, (slot, drawn)) in views.into_iter().enumerate() {
        let center = middle(drawn);
        let shared = Bounds {
            lo: sub(center, half),
            hi: add(center, half),
            valid: true,
        };
        let mut item = slot.edit(layout.reborrow());
        fit_elevation(&mut item, shared, size, metric);
        if let Some(index) = scale {
            item.set_text(c"scale", SCALES[index].0);
        }
        let (pos, ext) = elevation_place(page.area, size, drawn, divisor_of(item.view()), i);
        item.set_xy(pos);
        set_span(&mut item, ext);
    }
    true
}

/// # Safety
/// This editor-thread call borrows the draft exclusively. The sheet must
/// belong to it or be the separate master template.
#[no_mangle]
pub unsafe extern "C" fn sheet_elevations(
    layout: *mut Json,
    s: *mut Json,
    scale_index0: i32,
) -> bool {
    let layout = unsafe { PlanEdit::from_raw(layout) };
    let Some(page) = SheetDestination::from_sheet(layout.view(), unsafe { PlanRef::from_raw(s) })
    else {
        return false;
    };
    unsafe { place_elevations(layout, page, usize::try_from(scale_index0).ok()) }
}

pub(crate) fn perspective_title(rear: bool) -> &'static CStr {
    if rear {
        c"Rear Perspective"
    } else {
        c"Front Perspective"
    }
}

/// A camera that shows the whole plan from the front or rear.
pub(crate) fn overview_pose(b: Bounds, rear: bool) -> json::Owned {
    let center = middle(b);
    let d = fmax(300.0, dist(b.lo, b.hi) * 1.1);
    let offset = mul(v(-0.5, 0.86), if rear { -d } else { d });
    let mut pose = json::Owned::empty_object();
    let mut camera = pose.edit();
    camera.set_text(c"kind", c"perspective");
    camera.set_text(c"view", c"overview");
    camera.set_number(c"fov", 49.0);
    set_camera_point(
        &mut camera,
        c"position",
        add(center, offset),
        72.0 + 0.5 * d,
    );
    set_camera_point(&mut camera, c"target", center, 72.0);
    pose
}

/// Equal picture cells in one or two columns, centered on the page.
pub(crate) fn picture_cells(area: Bounds, n: usize) -> (Vec<V>, V) {
    let cols = if n == 1 { 1 } else { 2 };
    let rows = n.div_ceil(cols);
    let (columns, lines) = (cols as f64, rows as f64);
    let avail = extent(area);
    let max_w = (avail.x - 0.5 * (columns - 1.0)) / columns;
    let max_h = (avail.y - 0.5 * (lines - 1.0)) / lines - 0.4;
    let cell = v(fmin(max_w, max_h * 1.5), fmin(max_h, max_w / 1.5));
    let used = v(
        cell.x * columns + 0.5 * (columns - 1.0),
        (cell.y + 0.4) * lines + 0.5 * (lines - 1.0),
    );
    let start = add(area.lo, mul(sub(avail, used), 0.5));
    let corners = (0..n)
        .map(|i| {
            let offset = v(
                (i % cols) as f64 * (cell.x + 0.5),
                (i / cols) as f64 * (cell.y + 0.9),
            );
            add(start, offset)
        })
        .collect();
    (corners, cell)
}

/// # Safety
/// Render using the editor thread's current drawing and library. The
/// sheet session and saved cameras must not share editable nodes.
unsafe fn default_3d(mut layout: PlanEdit<'_>, drawing: PlanRef<'_>, library: PlanRef<'_>) -> bool {
    let Some(dest) = named_page(&mut layout, c"3D Views") else {
        return false;
    };
    let saved: Vec<_> = drawing
        .field(c"cameras")
        .children()
        .filter(|cam| cam.is(c"kind", c"perspective"))
        .take(4)
        .collect();
    let n = if saved.is_empty() { 2 } else { saved.len() };
    let (corners, cell) = picture_cells(dest.area, n);
    for (i, pos) in corners.into_iter().enumerate() {
        let rear = i == 1;
        let pose;
        let camera = if let Some(&cam) = saved.get(i) {
            cam
        } else {
            pose = overview_pose(drawing_extent(library, drawing, None), rear);
            pose.view()
        };
        let Some(slot) =
            (unsafe { add_sheet_view(layout.reborrow(), dest, LY_3D, camera, c"front") })
        else {
            return false;
        };
        let mut item = slot.edit(layout.reborrow());
        if saved.is_empty() {
            item.set_text(c"title", perspective_title(rear));
        }
        item.set_xy(pos);
        set_span(&mut item, cell);
    }
    true
}

/// Whether a floor has catalog items in any of these category groups.
pub(crate) fn has_category(
    drawing: PlanRef<'_>,
    library: PlanRef<'_>,
    level: &CStr,
    groups: &[&[u8]],
) -> bool {
    drawing
        .field(c"objects")
        .children()
        .filter(|o| o.is(c"levelId", level))
        .any(|o| {
            let category = catalog_definition(library, o).text(c"category").to_bytes();
            groups
                .iter()
                .any(|group| starts_with_ignoring_case(category, group))
        })
}

/// # Safety
/// The layout must be detached from the plan, with no views in use.
unsafe fn build_pages(mut layout: PlanEdit<'_>) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let levels: Vec<_> = drawing.field(c"levels").children().collect();
    let plans: Vec<_> = levels.iter().map(|l| level_plan(drawing, l.id())).collect();
    let of_kind = |kind: LevelPlan| {
        let pairs = levels.iter().zip(&plans);
        pairs
            .filter(move |pair| *pair.1 == kind)
            .map(|pair| *pair.0)
    };
    let has_walls = drawing.field(c"walls").count() != 0;

    for level in of_kind(LevelPlan::Floor) {
        if !unsafe { default_plan_page(layout.reborrow(), level, None, c"floor-plan") } {
            return false;
        }
    }
    if !has_walls && !plans.contains(&LevelPlan::Floor) {
        let level = drawing.field(c"levels").at(app().level.get());
        if !unsafe { default_plan_page(layout.reborrow(), level, None, c"floor-plan") } {
            return false;
        }
    }
    if has_walls {
        let Some(dest) = named_page(&mut layout, c"Exterior Elevations") else {
            return false;
        };
        if !unsafe { place_elevations(layout.reborrow(), dest, None) } {
            return false;
        }
    }
    for level in of_kind(LevelPlan::Foundation) {
        let name = Some(c"Foundation Plan");
        if !unsafe { default_plan_page(layout.reborrow(), level, name, c"foundation-plan") } {
            return false;
        }
    }
    let roofs = drawing.field(c"roofPlanes");
    let top = levels
        .iter()
        .rev()
        .find(|level| roofs.children().any(|r| r.is(c"levelId", level.id())));
    if let Some(&level) = top {
        if !unsafe { default_plan_page(layout.reborrow(), level, Some(c"Roof Plan"), c"roof-plan") }
        {
            return false;
        }
    }
    for &level in &levels {
        if has_category(drawing, library, level.id(), &[b"Electrical", b"Lighting"]) {
            let title = join_text(&[cut(level.text(c"name"), 460), b" Electrical Plan"]);
            if !unsafe {
                default_plan_page(layout.reborrow(), level, Some(&title), c"electrical-plan")
            } {
                return false;
            }
        }
    }
    unsafe {
        default_3d(layout.reborrow(), drawing, library)
            && default_schedules(layout, drawing, library)
    }
}

/// # Safety
/// Consult the editor's schedule cache only on its owning thread, while
/// drawing and library remain live. Each data call returns a new tree.
unsafe fn default_schedules(
    mut layout: PlanEdit<'_>,
    drawing: PlanRef<'_>,
    library: PlanRef<'_>,
) -> bool {
    let mut page = -1;
    for schedule in library.field(c"schedules").children() {
        let id = schedule.id();
        if matches!(
            id.to_bytes(),
            b"framing" | b"wall-schedule" | b"room-schedule"
        ) || crate::construction::part_schedule(id)
        {
            continue;
        }
        let finishes = id == c"room-finish-schedule";
        if !finishes {
            let rows = unsafe {
                json::Owned::take_root(schedule_data(
                    drawing.as_ptr().cast_mut(),
                    key(id),
                    null_mut(),
                ))
            };
            if rows.as_ref().is_none_or(|v| v.view().count() == 0) {
                continue;
            }
        }
        if !unsafe { add_sheet_schedule(layout.reborrow(), page, id, !finishes) } {
            return false;
        }
        let mut sheets = layout.field(c"sheets");
        page = sheets.view().count() - 1;
        sheets.at(page).set_text(c"name", c"Schedules");
    }
    true
}

/// # Safety
/// This is a detached layout under the editor's drawing and schedule
/// context. Publish only the completed pages and retain the old draft
/// unchanged on failure.
pub(crate) unsafe fn populate_sheets(mut layout: PlanEdit<'_>, replace: bool) -> bool {
    let Some(mut draft) = layout.view().duplicate() else {
        return false;
    };
    if replace {
        draft.edit().replace(c"sheets", json::Owned::empty_array());
        draft
            .edit()
            .replace(c"revisions", json::Owned::empty_array());
    }
    if !unsafe { build_pages(draft.edit()) } {
        return false;
    }
    let Some(sheets) = draft.view().field(c"sheets").duplicate() else {
        return false;
    };
    layout.replace(c"sheets", sheets);
    if replace {
        layout.replace(c"revisions", json::Owned::empty_array());
    }
    layout.set_flag(c"_printLayers", true);
    true
}

/// # Safety
/// The editor thread lends an exclusive layout draft for this call.
#[no_mangle]
pub unsafe extern "C" fn default_pages(layout: *mut Json, replace: bool) -> bool {
    unsafe { populate_sheets(PlanEdit::from_raw(layout), replace) }
}

/// Hide roofs in service plans which do not mention them.
fn hide_service_roofs(sets: &mut PlanEdit<'_>) {
    let services = [c"electrical-plan", c"plumbing-plan", c"hvac-plan"];
    for i in 0..sets.view().count() {
        let mut set = sets.at(i);
        let service = one_of(set.view(), c"id", &services);
        let mut overrides = set.field(c"overrides");
        if service && !overrides.view().is_null() && overrides.view().field(c"roof").is_null() {
            overrides.set_flag(c"roof", false);
            overrides.set_flag(c"roof-trim", false);
        }
    }
}

/// Add the stock layer sets with these IDs that a drawing does not have yet.
pub(crate) fn add_stock_sets(drawing: &mut PlanEdit<'_>, library: PlanRef<'_>, ids: &[&CStr]) {
    let mut sets = drawing.ensure_array(c"layerSets");
    let stock = library
        .field(c"templates")
        .find_id(c"blank")
        .property(c"plan.layerSets");
    for row in stock.children() {
        if ids.contains(&row.id()) && sets.view().find_id(row.id()).is_null() {
            if let Some(set) = row.duplicate() {
                sets.append_owned(set);
            }
        }
    }
}

/// Add the layer sets used by printed plans.
fn print_layers(drawing: &mut PlanEdit<'_>, library: PlanRef<'_>) {
    add_stock_sets(
        drawing,
        library,
        &[c"floor-plan", c"foundation-plan", c"roof-plan"],
    );
    hide_service_roofs(&mut drawing.field(c"layerSets"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(source: &str) -> json::Owned {
        json::Owned::from_bytes(source.as_bytes()).unwrap()
    }

    fn near(a: V, b: V) {
        assert!(dist(a, b) < 1e-9, "({}, {}) ({}, {})", a.x, a.y, b.x, b.y);
    }

    fn area(x: f64, y: f64, w: f64, h: f64) -> Bounds {
        Bounds {
            lo: v(x, y),
            hi: v(x + w, y + h),
            valid: true,
        }
    }

    #[test]
    fn drawing_destinations_reject_unrelated_sheets_and_missing_arrays() {
        let mut layout =
            tree(r#"{"master":[],"sheets":[{"id":"a","items":[]},{"id":"b","items":"bad"}]}"#);
        let foreign = layout.view().field(c"sheets").at(0).duplicate().unwrap();
        assert!(SheetDestination::from_sheet(layout.view(), foreign.view()).is_none());
        assert!(SheetDestination::at(layout.view(), -1).is_none());
        assert!(SheetDestination::at(layout.view(), 2).is_none());
        let original = layout.view().duplicate().unwrap();
        for page in [-2, 1, 2, i32::MAX] {
            assert!(SheetItem::append(layout.edit(), page, c"plan", None).is_none());
        }
        assert!(layout.view().same_value(original.view()));
    }

    #[test]
    fn checked_view_positions_survive_item_array_growth_and_refuse_overflow() {
        let mut layout = tree(r#"{"sheets":[{"id":"s","items":[]}]}"#);
        let first = SheetItem::append(layout.edit(), 0, c"view3d", None).unwrap();
        let id = first.view(layout.view()).id().to_owned();
        let mut rows = SheetItem::rows_edit(layout.edit(), 0);
        for _ in 1..MAX_ITEMS {
            assert!(rows.append_owned(json::Owned::empty_object()));
        }
        assert!(SheetItem::append(layout.edit(), 0, c"plan", None).is_none());
        let mut row = first.edit(layout.edit());
        row.set_text(c"title", c"Current");
        assert_eq!(row.view().id(), id.as_c_str());
        assert_eq!(first.view(layout.view()).text(c"title"), c"Current");
    }

    #[test]
    fn sheet_shapes_use_the_destination_number_and_do_not_mutate_other_pages() {
        let mut layout = tree(r#"{"master":[],"sheets":[{"number":"A-8","items":[]}]}"#);
        for (page, label) in [(-1, c"0"), (0, c"A-8")] {
            let item =
                add_sheet_shape(layout.edit(), page, LY_CALLOUT, v(2., 3.), v(0., 0.)).unwrap();
            assert_eq!(item.view(layout.view()).text(c"sub"), label);
        }
        let before = layout.view().duplicate().unwrap();
        assert!(add_sheet_shape(layout.edit(), 1, LY_LINE, v(1., 2.), v(0., 0.)).is_none());
        assert!(add_sheet_shape(layout.edit(), 0, LY_SEND, v(0., 0.), v(0., 0.)).is_none());
        assert!(before.view().same_value(layout.view()));
    }

    #[test]
    fn page_ranges() {
        let pages = |text: &str, n| parse_pages(text.as_bytes(), n);
        assert_eq!(pages("2, 5-3, 2, 7 to 8", 10).unwrap(), [1, 2, 3, 4, 6, 7]);
        assert_eq!(pages("3\u{2013}4;1", 4).unwrap(), [2, 3, 0]);
        assert_eq!(pages("0-99999999999999999999", 128).unwrap().len(), 128);
        assert_eq!(pages(" \x0b", 4).unwrap(), []);
        assert_eq!(pages("5-8", 3).unwrap(), []);
        for bad in ["1-,2", "a", "1 2", "1t2", "-1", "2to"] {
            assert!(pages(bad, 9).is_none(), "{bad}");
        }
        assert!(pages("1", 0).is_none() && pages("1", 129).is_none());

        let mut out = [-1; 128];
        // SAFETY: the buffer holds every page.
        let n = unsafe { page_range(key(c"1-200"), 128, out.as_mut_ptr()) };
        assert_eq!((n, out[0], out[127]), (128, 0, 127));
    }

    #[test]
    fn output_choices() {
        let sheets = tree(r#"[{"items":[{}]},{"items":[]},{"items":[{}]}]"#);
        let pages = |choice: &str| chosen_pages(sheets.view(), 1, tree(choice).view());
        assert_eq!(pages("{}"), [0, 2]);
        assert_eq!(pages(r#"{"mode":"page"}"#), [1]);
        assert_eq!(pages(r#"{"range":"3,1"}"#), [2, 0]);
        assert_eq!(pages(r#"{"mode":"all","range":"3"}"#), [0, 2]);
        assert!(pages(r#"{"mode":"range"}"#).is_empty());
    }

    #[test]
    fn sheet_numbers() {
        for (old, new) in [
            (c" ad - 7", c"AD-12"),
            (c"e9", c"E-12"),
            (c"E", c"A-12"),
            (c"4", c"A-12"),
            (c"", c"A-12"),
            (
                c"abcdefghijklmnopqrstuvwxyz-1",
                c"ABCDEFGHIJKLMNOPQRSTUVWX-12",
            ),
        ] {
            assert_eq!(sheet_number(old, 12).as_c_str(), new);
        }
        for number in [c"A-1", c" ab - 20 "] {
            assert!(standard_number(number));
        }
        for number in [c"", c"A1", c"-1", c"A-", c"A-1b"] {
            assert!(!standard_number(number), "{number:?}");
        }
    }

    #[test]
    fn floor_titles() {
        for (name, title) in [
            (c" floor 2 ", c"Second Floor Plan"),
            (c"LEVEL 11", c"Floor 11 Plan"),
            (c"Floor 0", c"Floor 0 Plan"),
            (c"floor 2b", c"Floor 2b Plan"),
            (c"main LEVEL", c"Main Level Plan"),
            (c"site_map plan", c"Site_map Plan"),
            (c"  ", c"Floor Plan"),
        ] {
            assert_eq!(floor_title(name).as_c_str(), title);
        }
        // A long name is cut between characters.
        let long = c_string("\u{e9}".repeat(200).replacen('\u{e9}', "x", 1).into_bytes());
        let title = floor_title(&long);
        let text = title.to_str().unwrap();
        assert!(text.ends_with(" Plan") && text.len() == 244);
    }

    #[test]
    fn labels_drop_partial_characters() {
        let name = c"abc\u{e9}";
        assert_eq!(
            join_text(&[cut(name, 4), b" (copy)"]).as_c_str(),
            c"abc (copy)"
        );
        assert_eq!(join_text(&[cut(name, 5), b"-1"]), c"abc\u{e9}-1".to_owned());
    }

    #[test]
    fn exported_tables_match() {
        for (scale, &(name, divisor)) in scales.iter().zip(SCALES.iter()) {
            assert_eq!(scale.name.text(), name);
            assert_eq!(scale.divisor, divisor);
        }
        let names = SCALES.map(|scale| scale.0);
        assert_eq!(
            names[..13],
            [
                c"1/16", c"3/32", c"1/8", c"3/16", c"1/4", c"3/8", c"1/2", c"3/4", c"1", c"1:200",
                c"1:100", c"1:50", c"1:20"
            ]
        );
        for (i, (name, divisor)) in SCALES.into_iter().enumerate() {
            let text = name.to_str().unwrap();
            assert_eq!(imperial_scale(i), !text.contains(':'));
            if let Some(ratio) = text.strip_prefix("1:") {
                assert_eq!(ratio.parse::<f64>().unwrap(), divisor);
            }
            let mut item = tree("{}");
            item.edit().set_text(c"scale", name);
            assert_eq!(scale_of(item.view()), i);
        }
        for (name, divisor) in [(c"1-1/2", 8.), (c"3", 4.), (c"6", 2.), (c"12", 1.)] {
            assert!(SCALES[LARGE_IMPERIAL].contains(&(name, divisor)));
        }
        for unknown in ["{}", r#"{"scale":"9"}"#] {
            assert_eq!(scale_of(tree(unknown).view()), DEFAULT_SCALE);
        }
        for (size, &(id, w, h)) in paper.iter().zip(PAPERS.iter()) {
            assert_eq!(size.id.text(), id);
            assert_eq!((size.w, size.h), (w, h));
        }
    }

    #[test]
    fn frames() {
        let layout = tree(r#"{"defaults":{"margin":9}}"#);
        let frame = |sheet: &str| frame_of(layout.view(), tree(sheet).view());
        let b = frame("{}");
        assert_eq!((b.w, b.h, b.m, b.pad), (36.0, 24.0, 4.0, 0.3));
        assert_eq!((b.right, b.bottom), (36.0 * 0.09, 0.0));
        let b = frame(r#"{"paper":"letter","orientation":"portrait"}"#);
        assert_eq!((b.w, b.h, b.pad), (8.5, 11.0, 0.2));
        assert_eq!((b.right, b.bottom), (0.0, 11.0 * 0.115));
    }

    #[test]
    fn plans_take_the_largest_scale_that_fits() {
        let frame = frame_of(tree("{}").view(), tree("{}").view());
        let mut item = tree(r#"{"showTitle":true}"#);
        let drawn = area(0.0, 0.0, 480.0, 360.0);
        position_plan(&mut item.edit(), frame, drawn, false, None);
        assert!(item.view().is(c"scale", c"1/4"));
        near(span(item.view()), v(10.6, 8.1));
        position_plan(&mut item.edit(), frame, drawn, true, None);
        assert!(item.view().is(c"scale", c"1:50"));
        position_plan(
            &mut item.edit(),
            frame,
            area(0.0, 0.0, 9e5, 9.0),
            false,
            None,
        );
        assert!(item.view().is(c"scale", c"1/16"));
        position_plan(&mut item.edit(), frame, drawn, false, Some(8));
        assert!(item.view().is(c"scale", c"1"));
        near(
            v(item.view().num(c"cx"), item.view().num(c"cy")),
            v(240.0, 180.0),
        );
    }

    #[test]
    fn linked_plans_copy_the_saved_view_and_survive_its_removal() {
        let mut drawing = tree(
            r#"{"levels":[{"id":"a"},{"id":"b"}],"layerSets":[
                {"id":"s","planPosition":{"levelId":"b","cx":30,"cy":-8,"zoom":2}},
                {"id":"lost","planPosition":{"levelId":"gone","cx":1,"cy":2}},
                {"id":"part","planPosition":{"levelId":"a","cx":1}},{"id":"none"}]}"#,
        );
        for set in [c"", c"lost", c"part", c"none", c"unknown"] {
            assert!(SavedPlanView::read(drawing.view(), set).is_none());
        }
        let mut item = tree(
            r#"{"kind":"plan","followView":true,"layerSetId":"s","levelId":"a","scale":"1/8"}"#,
        );
        assert!(sync_plan_view(&mut item.edit(), drawing.view()));
        let view = item.view();
        assert!(view.is(c"levelId", c"b") && view.is(c"scale", c"1/8"));
        near(v(view.num(c"cx"), view.num(c"cy")), v(30., -8.));
        drawing.edit().unset(c"layerSets");
        assert!(!sync_plan_view(&mut item.edit(), drawing.view()));
        unlink_plan_view(&mut item.edit(), drawing.view());
        assert!(!item.view().has(c"followView") && item.view().is(c"levelId", c"b"));
        near(
            v(item.view().num(c"cx"), item.view().num(c"cy")),
            v(30., -8.),
        );
        let mut plain = tree(r#"{"kind":"plan","layerSetId":"s","levelId":"a"}"#);
        assert!(!sync_plan_view(&mut plain.edit(), drawing.view()));
        assert!(plain.view().is(c"levelId", c"a"));
    }

    #[test]
    fn linked_frames_keep_their_center_when_placed_resized_or_fitted() {
        let frame = frame_of(tree("{}").view(), tree("{}").view());
        let drawn = area(0.0, 0.0, 480.0, 360.0);
        let mut item =
            tree(r#"{"kind":"plan","followView":true,"showTitle":true,"cx":100,"cy":180}"#);
        let center = |o: &json::Owned| v(o.view().num(c"cx"), o.view().num(c"cy"));
        place_measured(&mut item.edit(), frame, drawn, false, Some(2));
        near(center(&item), v(100., 180.));
        near(span(item.view()), v(760. / 96. + 0.6, 360. / 96. + 0.6));
        assert!(item.view().is(c"scale", c"1/8"));
        let old = item.view().duplicate().unwrap();
        resize_item(&mut item.edit(), old.view(), 2, v(9., 9.), false);
        near(center(&item), v(100., 180.));
        set_span(&mut item.edit(), v(17., 9.));
        refit_plan(&mut item.edit(), drawn);
        near(center(&item), v(100., 180.));
        assert!(item.view().is(c"scale", c"1/4"));
    }

    #[test]
    fn details_fit_beyond_floor_scales_and_center_on_the_block() {
        let frame = frame_of(tree("{}").view(), tree("{}").view());
        let drawn = area(-20.0, 4.0, 40.0, 30.0);
        for (metric, scale) in [(false, c"1-1/2"), (true, c"1:5")] {
            let mut item = tree(r#"{"kind":"plan","detailId":"d","showTitle":true}"#);
            place_measured(&mut item.edit(), frame, drawn, metric, None);
            assert!(item.view().is(c"scale", scale));
            near(
                v(item.view().num(c"cx"), item.view().num(c"cy")),
                v(0., 19.),
            );
        }
        assert_eq!(detail_number(c"  A-1  ").as_c_str(), c"A-1");
        assert_eq!(detail_number(c"12345678901234").as_c_str(), c"123456789012");
        let layout = tree(
            r#"{"master":[{"kind":"plan","detailNumber":"90"}],"sheets":[{"items":[
                {"kind":"plan","detailId":"a","detailNumber":"4"},
                {"kind":"plan","detailId":"b","detailNumber":"A7"}]}]}"#,
        );
        assert_eq!(next_detail_number(layout.view()).as_c_str(), c"5");
        assert_eq!(next_detail_number(PlanRef::empty()).as_c_str(), c"1");
    }

    #[test]
    fn detail_scales_leave_room_to_stack_and_full_size_is_manual() {
        let large = frame_of(tree("{}").view(), tree("{}").view());
        let small = tree(r#"{"paper":"letter"}"#);
        let small = frame_of(tree("{}").view(), small.view());
        let source = r#"{"kind":"plan","detailId":"d","showTitle":true}"#;
        let placed = |frame, w, h, metric, scale| {
            let mut item = tree(source);
            place_measured(&mut item.edit(), frame, area(0., 0., w, h), metric, scale);
            item
        };
        for (frame, w, h, inches, ratio) in [
            (large, 3., 5., c"6", c"1:2"),
            (large, 26., 12., c"3", c"1:5"),
            (large, 60., 26., c"1-1/2", c"1:10"),
            (large, 120., 96., c"1", c"1:20"),
            (large, 480., 360., c"1/2", c"1:20"),
            (small, 60., 26., c"1", c"1:20"),
        ] {
            assert!(placed(frame, w, h, false, None).view().is(c"scale", inches));
            assert!(placed(frame, w, h, true, None).view().is(c"scale", ratio));
        }
        near(span(placed(large, 3., 5., false, None).view()), v(2.1, 3.1));
        for full in [16, 20] {
            let mut item = placed(large, 3., 5., false, Some(full));
            assert_eq!(divisor_of(item.view()), 1.);
            near(span(item.view()), v(3.6, 5.6));
            refit_plan(&mut item.edit(), area(0., 0., 3., 5.));
            assert_eq!(scale_of(item.view()), full);
            refit_plan(&mut item.edit(), area(0., 0., 6., 10.));
            assert_eq!(scale_of(item.view()), full - 1);
        }
        // Ordinary plans stay within the scales they had before.
        for (scale, standard) in [(c"3", c"1"), (c"1/4", c"1"), (c"1:5", c"1:20")] {
            let mut item = tree(r#"{"kind":"plan","w":9,"h":9}"#);
            item.edit().set_text(c"scale", scale);
            refit_plan(&mut item.edit(), area(0., 0., 3., 5.));
            assert!(item.view().is(c"scale", standard));
        }
    }

    #[test]
    fn details_move_to_the_first_floor_when_theirs_is_deleted() {
        let mut drawing = tree(
            r#"{"levels":[{"id":"a"},{"id":"b"}],"layout":{"master":[],"sheets":[{"id":"s","items":[
                {"id":"1","kind":"plan","detailId":"d","levelId":"gone"},
                {"id":"2","kind":"plan","detailId":"d","levelId":"b"},
                {"id":"3","kind":"plan","levelId":"gone"}]}]}}"#,
        );
        clean_drawing_sheets(&mut drawing.edit(), None);
        let layout = drawing.view().field(c"layout");
        let items = layout.field(c"sheets").at(0).field(c"items");
        let floors: Vec<_> = items.children().map(|o| o.text(c"levelId")).collect();
        assert_eq!(floors, [c"a", c"b", c"gone"]);
    }

    #[test]
    fn free_space_is_leftmost_then_highest() {
        let page = area(0.0, 0.0, 10.0, 10.0);
        let find = |taken: &[Bounds], size| {
            vacant_position(page, &mut taken.to_vec(), size, 0.5).map(|p| (p.x, p.y))
        };
        assert_eq!(find(&[], v(10.0, 10.0)), Some((0.0, 0.0)));
        let item = area(0.0, 0.0, 4.0, 4.0);
        assert_eq!(find(&[item], v(3.0, 3.0)), Some((0.0, 4.5)));
        assert_eq!(find(&[item], v(3.0, 6.0)), Some((4.5, 0.0)));
        let right = area(5.0, 0.0, 5.0, 4.0);
        assert_eq!(find(&[right, item], v(3.0, 6.0)), None);
        assert_eq!(find(&[right, item], v(9.0, 5.0)), Some((0.0, 4.5)));
    }

    #[test]
    fn hits_follow_the_drawn_shape() {
        let hit = |source: &str, x, y| {
            let o = tree(source);
            let b = outline(o.view(), span(o.view()));
            hits(o.view(), b, v(x, y), 0.05)
        };
        let circle = r#"{"kind":"circle","x":0,"y":0,"w":4,"h":2}"#;
        assert!(hit(circle, 4.0, 1.0) && !hit(circle, 2.0, 1.0) && !hit(circle, 0.1, 0.1));
        let solid = r##"{"kind":"rect","x":0,"y":0,"w":4,"h":2,"fill":"#fff"}"##;
        assert!(hit(solid, 2.0, 1.0));
        let hollow = r#"{"kind":"cloud","x":0,"y":0,"w":4,"h":2}"#;
        assert!(hit(hollow, 0.0, 1.0) && !hit(hollow, 2.0, 1.0));
        let dim = r#"{"kind":"dim","x":0,"y":5,"w":4,"h":0,"offset":1,"fontSize":36}"#;
        assert!(hit(dim, 2.0, 4.04) && hit(dim, 0.0, 4.5) && !hit(dim, 2.0, 4.9));
        assert!(!hit(r#"{"kind":"image","w":1,"h":1}"#, 2.0, 0.5));
    }

    #[test]
    fn grips() {
        let points = box_grips(area(1.0, 2.0, 4.0, 2.0));
        near(points[2], v(5.0, 4.0));
        near(points[4], v(3.0, 2.0));
        near(points[7], v(1.0, 3.0));
        let dim = tree(r#"{"kind":"dim","x":8,"y":9,"w":2,"h":0}"#);
        near(line_grips(dim.view())[2], v(9.0, 8.625));
    }

    #[test]
    fn resizing() {
        let source = r#"{"kind":"rect","x":4,"y":4,"w":4,"h":2}"#;
        let resize = |source: &str, handle, to, aspect| {
            let old = tree(source);
            let mut o = tree(source);
            resize_item(&mut o.edit(), old.view(), handle, to, aspect);
            o
        };
        let o = resize(source, 0, v(0.0, 2.0), true);
        near(o.view().xy(), v(0.0, 2.0));
        near(span(o.view()), v(8.0, 4.0));
        let o = resize(source, 5, v(7.0, 8.0), false);
        near(span(o.view()), v(3.0, 2.0));
        // The opposite edge of a view keeps showing the same place.
        let view = r#"{"kind":"elevation","scale":"1/4","x":0,"y":0,"w":4,"h":4,"cx":10,"cy":10}"#;
        let o = resize(view, 2, v(6.0, 8.0), false);
        near(
            v(o.view().num(c"cx"), o.view().num(c"cy")),
            v(10.0 + 48.0, 10.0 - 96.0),
        );
        let dim = r#"{"kind":"dim","x":0,"y":0,"w":4,"h":0}"#;
        let o = resize(dim, 2, v(1.0, -2.0), false);
        assert!(fabs(o.view().num(c"offset") - 2.0) < 1e-9);
        let o = resize(r#"{"kind":"text","x":1,"w":2}"#, 7, v(9.0, 0.0), false);
        assert_eq!((o.view().num(c"w"), o.view().num(c"x")), (0.25, 2.75));
    }

    #[test]
    fn dimensions_use_the_nearest_view() {
        let items = tree(
            r#"[{"kind":"plan","scale":"1/4","x":0,"y":0,"w":5,"h":5},
                {"kind":"elevation","scale":"1:20","x":4,"y":0,"w":5,"h":5},{"kind":"text"}]"#,
        );
        let scale = |source: &str| dimension_scale(items.view(), tree(source).view());
        assert_eq!(scale(r#"{"x":1,"y":1,"w":1}"#), Some(48.0));
        assert_eq!(scale(r#"{"x":4,"y":1,"w":1,"measure":"auto"}"#), Some(20.0));
        assert_eq!(scale(r#"{"x":20,"y":20}"#), None);
        assert_eq!(scale(r#"{"x":1,"y":1,"measure":"page"}"#), None);
        assert_eq!(scale(r#"{"measure":"1/8"}"#), Some(96.0));
        for full in [r#"{"measure":"12"}"#, r#"{"measure":"1:1"}"#] {
            assert_eq!(scale(full), Some(1.0));
        }
    }

    #[test]
    fn cleaning_repairs_items_and_keeps_used_pictures() {
        let mut layout = tree(
            r#"{"defaults":{"paper":"a4","strip":"odd"},"sheets":[
                {"id":"s","number":"X","items":[
                    {"id":"a","kind":"image","imageId":"used"},
                    {"id":"a","kind":"plan","x":9000},
                    {"id":"b","kind":"view3d"},
                    {"id":"c","kind":"unknown","imageId":"lost"},4]},
                7,{"id":"t","paper":"a3"}],
                "revisions":[{"id":"r","sheetId":"gone"},{"id":"q","sheetId":"t"}]}"#,
        );
        let facts = PlanFacts {
            first_level: c"ground".to_owned(),
            layer_set: c"all".to_owned(),
            overview: area(0.0, 0.0, 300.0, 400.0),
        };
        let used = clean_layout(&mut layout.edit(), Some(&facts));
        assert_eq!(used, HashSet::from([c"used".to_owned()]));

        let layout = layout.view();
        assert!(layout.field(c"defaults").is(c"strip", c"auto"));
        assert_eq!(layout.field(c"sheets").count(), 2);
        let first = layout.field(c"sheets").at(0);
        let second = layout.field(c"sheets").at(1);
        assert!(first.flag(c"customNumber") && first.is(c"number", c"X"));
        assert!(first.is(c"paper", c"a4") && second.is(c"paper", c"a3"));
        assert!(second.is(c"number", c"A-2") && second.is(c"name", c"Sheet"));
        let items = first.field(c"items");
        assert_eq!(items.count(), 3);
        // The last of two equal IDs keeps it.
        assert!(!items.at(0).is(c"id", c"a") && items.at(1).is(c"id", c"a"));
        let floor = items.at(1);
        assert!(floor.is(c"levelId", c"ground") && floor.is(c"layerSetId", c"all"));
        assert!(floor.is(c"scale", c"1/4") && floor.num(c"x") == 5000.0);
        let pose = items.at(2).field(c"pose");
        assert_eq!(pose.field(c"target").num(c"z"), 200.0);
        assert!(fabs(pose.field(c"position").num(c"y") - 347.0) < 1e-9);
        let revisions = layout.field(c"revisions");
        assert!(revisions.count() == 1 && revisions.at(0).is(c"id", c"q"));

        let mut images = tree(r#"{"used":"data","other":"data","bad":1}"#);
        remove_unused_pictures(&mut images.edit(), &used);
        assert_eq!(images.view().count(), 1);
    }

    #[test]
    fn page_insert_copies_only_the_requested_fields_before_the_array_grows() {
        let mut layout = tree(
            r#"{"sheets":[{"id":"original","number":"A-1","name":"Site","description":"North","customNumber":true,"paper":"a3","orientation":"portrait","items":[{"id":"source","text":"gate"}]}]}"#,
        );
        let capture = |layout: &json::Owned, copy| {
            PageSeed::capture(layout.view(), layout.view().field(c"sheets").at(0), copy).unwrap()
        };
        let duplicate = capture(&layout, true);
        let blank = capture(&layout, false);
        assert!(!capture(&layout, false).insert(&mut layout.edit(), 2));
        assert!(blank.insert(&mut layout.edit(), 1));
        assert!(duplicate.insert(&mut layout.edit(), 0));
        let rows = layout.view().field(c"sheets");
        assert!(rows.at(0).is(c"name", c"Site (copy)"));
        assert!(rows.at(0).is(c"description", c"North"));
        assert!(rows.at(1).is(c"id", c"original"));
        let item = rows.at(0).field(c"items").at(0);
        assert_ne!(item.id(), c"source");
        assert_eq!(item.text(c"text"), c"gate");
        assert!(rows.at(2).is(c"orientation", c"portrait"));
        assert_eq!(rows.at(2).field(c"items").count(), 0);
        assert!(!rows.at(2).has(c"description"));
        assert!(PageSeed::capture(layout.view(), PlanRef::empty(), true).is_none());
    }

    #[test]
    fn section_numbers_follow_copied_frames_and_flag_a_deleted_source() {
        let mut items = tree(r#"[{"kind":"callout","linkFrame":"a","text":"7"},
            {"id":"a","kind":"plan","detailId":"sill","detailNumber":"7"}]"#);
        rekey_sheet_items(items.edit(), b'i');
        let label = |rows: PlanRef<'_>| section_label(rows, rows.at(0));
        assert_ne!(items.view().at(1).id(), c"a");
        assert_eq!(label(items.view()).as_c_str(), c"7");
        items.edit().at(1).set_text(c"detailNumber", c"A5");
        assert_eq!(label(items.view()).as_c_str(), c"A5");
        items.edit().remove(1);
        assert_eq!(label(items.view()).as_c_str(), c"?");
    }

    #[test]
    fn sheets_move_and_renumber() {
        let mut order =
            tree(r#"{"sheets":[{"id":"a"},{"id":"b"},{"id":"c"},{"id":"d"},{"id":"e"}]}"#);
        let ids = |order: &json::Owned| {
            order
                .view()
                .field(c"sheets")
                .children()
                .map(|row| row.id().to_bytes()[0])
                .collect::<Vec<_>>()
        };
        assert!(move_sheet(order.edit(), 1, 3));
        assert_eq!(ids(&order), b"acdbe");
        assert!(move_sheet(order.edit(), 3, 1));
        for (a, b) in [(-1, 2), (0, 5), (i32::MAX, 0), (2, 2)] {
            assert!(!move_sheet(order.edit(), a, b))
        }
        assert_eq!(ids(&order), b"abcde");

        let mut layout = tree(
            r#"{"sheets":[{"id":"a","number":"A-1"},{"id":"b","number":"A-2"},{"id":"c","number":"S-3"}],
                "revisions":[{"sheetId":"a"},{"sheetId":"b"},{}]}"#,
        );
        // SAFETY: the layout is owned here, and no view is in use.
        assert!(unsafe { exchange_sheet(layout.as_mut_ptr(), 2, 0) });
        assert!(layout.view().field(c"sheets").at(0).is(c"number", c"S-1"));
        assert!(remove_sheet(&mut layout.edit(), 1) && !remove_sheet(&mut layout.edit(), 2));
        let sheets = layout.view().field(c"sheets");
        assert!(sheets.count() == 2 && sheets.at(1).is(c"id", c"b"));
        assert!(sheets.at(1).is(c"number", c"A-2"));
        assert_eq!(layout.view().field(c"revisions").count(), 2);
    }

    #[test]
    fn layout_drafts_keep_ownership_until_they_are_accepted() {
        let mut drawing = tree(r#"{"layout":{"sheets":[]},"layoutImages":"broken"}"#);
        let library = tree(
            r#"{"templates":[{"id":"blank","plan":{"layerSets":[{"id":"floor-plan"},{"id":"other"}]}}]}"#,
        );
        let mut draft = draft_layout(library.view(), drawing.view()).unwrap();
        let template = page_template(draft.view());
        assert!(template.view().is(c"number", c"0"));
        draft.edit().set_flag(c"_printLayers", true);
        assert!(drawing.view().field(c"layerSets").is_null());
        assert!(install_layout(drawing.edit(), library.view(), draft));
        assert_eq!(drawing.view().field(c"layerSets").count(), 1);
        assert!(!drawing.view().field(c"layout").has(c"_printLayers"));
        let stamp = drawing.view().stamp(0);
        let mut large = json::Owned::empty_object();
        for _ in 0..=MAX_SHEETS {
            large.edit().ensure_array(c"sheets").append_object();
        }
        assert!(!install_layout(drawing.edit(), library.view(), large));
        assert!(!install_layout(
            drawing.edit(),
            library.view(),
            json::Owned::empty_array()
        ));
        assert_eq!(drawing.view().stamp(0), stamp);
    }

    #[test]
    fn checked_sheet_images_keep_shared_data_and_preserve_display_width() {
        let mut layout = tree(r#"{"master":[],"sheets":[{"items":[]}]}"#);
        let mut image = tree(r#"{"width":40,"height":20,"dataUrl":"one","name":"drawing"}"#);
        let store = PlanRef::empty();
        let pos = v(2., 3.);
        let one = SheetItem::add_image(layout.edit(), 0, store, image.view(), pos).unwrap();
        let two = SheetItem::add_image(layout.edit(), -1, store, image.view(), pos).unwrap();
        assert_eq!(layout.view().field(c"_pictures").count(), 1);
        assert_eq!(
            SheetItem::find(layout.view(), two.view(layout.view()).as_ptr()),
            Some(two)
        );
        image.edit().set_text(c"dataUrl", c"two");
        image.edit().set_number(c"height", 80.);
        assert!(one.replace_image(layout.edit(), store, image.view()));
        let replaced = one.view(layout.view());
        assert_eq!(replaced.num(c"w"), 4.);
        assert_eq!(replaced.num(c"h"), 8.);
        assert_eq!(two.view(layout.view()).num(c"h"), 2.);
        assert_eq!(layout.view().field(c"_pictures").count(), 2);
        let stamp = layout.view().stamp(0);
        assert!(SheetItem::add_image(layout.edit(), 5, store, image.view(), pos).is_none());
        assert!(!SheetItem { page: 0, index: 99 }.replace_image(
            layout.edit(),
            store,
            image.view()
        ));
        image.edit().set_number(c"height", 0.);
        assert!(!one.replace_image(layout.edit(), store, image.view()));
        assert_eq!(layout.view().stamp(0), stamp);
    }

    #[test]
    fn pictures_are_stored_once() {
        let store = tree(r#"{"one":"AAA"}"#);
        let mut added = tree(r#"{"two":"BBB"}"#);
        let mut keep = |name, data, replacing| {
            store_picture(store.view(), &mut added.edit(), name, data, replacing)
        };
        assert_eq!(keep(c"new", c"AAA", None), Some(c"one".to_owned()));
        assert_eq!(keep(c"one", c"CCC", None), Some(c"pic-one-1".to_owned()));
        assert_eq!(keep(c"one", c"DDD", None), Some(c"pic-one-2".to_owned()));
        assert_eq!(keep(c"one", c"", None), None);
        assert_eq!(added.view().count(), 3);

        let items = tree(
            r#"[{"kind":"image","imageId":"one"},{"kind":"view3d","imageId":"two"},
                {"kind":"text","imageId":"missing"}]"#,
        );
        let copied = gather_pictures(added.view(), store.view(), items.view()).unwrap();
        assert!(copied.view().is(c"one", c"AAA") && copied.view().is(c"two", c"BBB"));
        let missing = tree(r#"[{"kind":"image","imageId":"missing"}]"#);
        assert!(gather_pictures(added.view(), store.view(), missing.view()).is_none());
    }

    #[test]
    fn unused_pictures_ignore_their_own_item() {
        let layout = tree(
            r#"{"master":[{"imageId":"a"}],"sheets":[{"items":[{"imageId":"a"},{"imageId":"b"}]}]}"#,
        );
        let item = |i| layout.view().field(c"sheets").at(0).field(c"items").at(i);
        assert_eq!(unused_picture(layout.view(), item(0)), None);
        assert_eq!(
            unused_picture(layout.view(), item(1)),
            Some(c"b".to_owned())
        );
    }

    #[test]
    fn tables_list_shown_pages_and_revisions() {
        let layout = tree(
            r#"{"sheets":[{"number":"A-1","name":"Plan"},{"number":"A-2","inTable":false}],
                "revisions":[{"number":"1","by":"J"},{"number":"2","sheetId":"s"},
                {"number":"3","sheetId":"t"}]}"#,
        );
        let table = build_table(layout.view(), c"s", false);
        let rows = table.view().field(c"rows");
        assert_eq!((rows.count(), rows.at(0).count()), (1, 3));
        assert_eq!(rows.at(0).at(1).as_text(), c"Plan");
        let table = build_table(layout.view(), c"s", true);
        let rows = table.view().field(c"rows");
        assert_eq!((rows.count(), rows.at(0).count()), (2, 4));
        assert_eq!(rows.at(0).at(3).as_text(), c"J");
        let columns = table.view().field(c"columns");
        assert!(columns.at(3).is(c"align", c"center") && columns.at(1).is(c"align", c"left"));
        assert_eq!(table.view().at(2).key(), Some(c"title"));
    }

    #[test]
    fn printed_floors_come_first() {
        let plan = tree(
            r#"{"levels":[{"id":"f","kind":"foundation"},{"id":"1","kind":"floor"},
                {"id":"2","kind":"floor"}],
                "walls":[{"levelId":"f","kind":"foundation"},{"levelId":"2"}],
                "slabs":[{"levelId":"1"}]}"#,
        );
        let ids = |plan: &json::Owned| -> Vec<CString> {
            let levels = printed_levels(plan.view());
            levels.iter().map(|l| l.id().to_owned()).collect()
        };
        assert_eq!(ids(&plan), [c"2".to_owned(), c"f".to_owned()]);
        let bare = tree(r#"{"levels":[{"id":"r"},{"id":"g","kind":"floor"}]}"#);
        assert_eq!(ids(&bare), [c"g".to_owned()]);
        let kind = |id| level_plan(plan.view(), id);
        assert_eq!(kind(c"f"), LevelPlan::Foundation);
        assert_eq!(kind(c"1"), LevelPlan::Floor);
        assert_eq!(kind(c"2"), LevelPlan::Floor);
        assert_eq!(kind(c"3"), LevelPlan::Empty);
    }

    #[test]
    fn picture_cells_stay_on_the_page() {
        let page = area(1.0, 1.0, 20.0, 12.0);
        for n in 1..=4 {
            let (corners, cell) = picture_cells(page, n);
            assert_eq!(corners.len(), n);
            assert!(fabs(cell.x - cell.y * 1.5) < 1e-9);
            for p in corners {
                let end = add(p, cell);
                assert!(p.x >= 1.0 - 1e-9 && p.y >= 1.0 - 1e-9);
                assert!(end.x <= 21.0 + 1e-9 && end.y <= 13.0 + 1e-9);
            }
        }
    }
}
