//! Rows behind every schedule. Builders read the plan through borrowed views
//! and write to an owned list, so a partial row can never outlive its source.
//!
//! Raw nodes remain only where other native modules need them. `PlanItem`
//! keeps a node beside its view, `ScheduleTree` owns a result, and `Source`
//! wraps each native lookup with the reason it is sound.

use crate::*;
use std::cmp::Ordering;
use std::ffi::{CStr, CString};
use std::ops::Deref;

const ROW_LIMIT: i32 = 8192;
const TEXT_LIMIT: usize = 4096;
const LABEL_LIMIT: usize = 2048;

/// A plan node with its original pointer, for native helpers that take one.
#[derive(Clone, Copy)]
pub(crate) struct PlanItem<'a> {
    raw: *mut Json,
    view: PlanRef<'a>,
}

impl<'a> PlanItem<'a> {
    /// # Safety
    /// As for `PlanRef::from_raw`: null, or a live tree left unchanged for `'a`.
    pub(crate) unsafe fn from_raw(raw: *mut Json) -> Self {
        Self {
            raw,
            view: unsafe { PlanRef::from_raw(raw) },
        }
    }

    /// A missing node, with no fields or children.
    pub(crate) fn none() -> Self {
        // SAFETY: an empty view borrows nothing.
        unsafe { Self::from_raw(null_mut()) }
    }

    pub(crate) fn raw(self) -> *mut Json {
        self.raw
    }

    pub(crate) fn view(self) -> PlanRef<'a> {
        self.view
    }

    pub(crate) fn item(self, name: &CStr) -> Self {
        // SAFETY: a field belongs to this borrowed tree.
        unsafe { Self::from_raw(get(self.raw, name.as_ptr().cast_mut())) }
    }

    pub(crate) fn child(self, index: i32) -> Self {
        // SAFETY: `at` checks the index, and a child belongs to this tree.
        unsafe { Self::from_raw(at(self.raw, index)) }
    }

    pub(crate) fn items(self) -> impl Iterator<Item = Self> {
        (0..self.view.count()).map(move |i| self.child(i))
    }

    /// The stored number of any node. Text and lists hold zero.
    pub(crate) fn stored_number(self) -> f64 {
        // SAFETY: the pointer is null or a live node, as promised on creation.
        unsafe { self.raw.as_ref() }.map_or(0.0, |j| j.number)
    }

    pub(crate) fn duplicate(self) -> ScheduleTree {
        // SAFETY: copying only reads the source and returns a separate tree.
        unsafe { ScheduleTree::from_raw(copy(self.raw)) }
    }

    pub(crate) fn stamp(self, seed: u64) -> u64 {
        // SAFETY: hashing only reads this live tree, or accepts null.
        unsafe { json_stamp(seed, self.raw) }
    }
}

impl<'a> Deref for PlanItem<'a> {
    type Target = PlanRef<'a>;

    fn deref(&self) -> &PlanRef<'a> {
        &self.view
    }
}

/// The only owner of a tree being built, released on every early return.
pub(crate) struct ScheduleTree(*mut Json);

impl ScheduleTree {
    pub(crate) fn new(kind: i32) -> Self {
        Self(node(kind))
    }

    /// # Safety
    /// The caller gives up its only reference to this tree, or passes null.
    pub(crate) unsafe fn from_raw(raw: *mut Json) -> Self {
        Self(raw)
    }

    pub(crate) fn into_raw(self) -> *mut Json {
        std::mem::ManuallyDrop::new(self).0
    }

    pub(crate) fn item(&self) -> PlanItem<'_> {
        // SAFETY: this borrow prevents edits until the view is finished.
        unsafe { PlanItem::from_raw(self.0) }
    }

    pub(crate) fn edit(&mut self) -> PlanEdit<'_> {
        // SAFETY: we are the sole owner and are borrowed exclusively.
        unsafe { PlanEdit::from_raw(self.0) }
    }
}

impl Deref for ScheduleTree {
    type Target = PlanRef<'static>;

    fn deref(&self) -> &Self::Target {
        unreachable!("use item() for a view with the right lifetime")
    }
}

impl Drop for ScheduleTree {
    fn drop(&mut self) {
        // SAFETY: we are the sole owner, and null is accepted.
        unsafe { crate::drop(self.0) }
    }
}

/// A terminated stack buffer for native formatters.
pub(crate) struct TextBuf<const N: usize>([u8; N]);

impl<const N: usize> TextBuf<N> {
    /// # Safety
    /// `write` may store at most `N` bytes at the pointer, and not keep it.
    pub(crate) unsafe fn fill(write: impl FnOnce(*mut i8)) -> Self {
        let mut bytes = [0; N];
        write(bytes.as_mut_ptr().cast());
        Self(bytes)
    }

    pub(crate) fn text(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.0).unwrap_or_default()
    }
}

/// Join text as `snprintf` would into a buffer of `capacity` bytes.
pub(crate) fn joined_text(capacity: usize, parts: &[&CStr]) -> CString {
    let mut out = Vec::new();
    for part in parts {
        let room = capacity.saturating_sub(out.len() + 1);
        let bytes = part.to_bytes();
        out.extend_from_slice(&bytes[..bytes.len().min(room)]);
    }
    CString::new(out).unwrap_or_default()
}

pub(crate) fn set_string(row: &mut PlanEdit<'_>, key: &CStr, value: String) {
    row.set_text(key, &CString::new(value).unwrap_or_default());
}

/// Add an independent tree to a list, and borrow it there.
pub(crate) fn push_tree<'a>(list: &'a mut PlanEdit<'_>, tree: ScheduleTree) -> PlanEdit<'a> {
    // SAFETY: push takes ownership, even when it refuses the tree. The result
    // is null or a child that borrows the list.
    unsafe { PlanEdit::from_raw(push(list.as_mut_ptr(), tree.into_raw())) }
}

pub(crate) fn push_text(list: &mut PlanEdit<'_>, value: &CStr) {
    // SAFETY: string_value copies the text into a new, independent node.
    let text = unsafe { ScheduleTree::from_raw(string_value(value.as_ptr().cast_mut())) };
    push_tree(list, text);
}

/// Order the entries added to a list since `start`, in the same way as
/// `PlanEdit::sort_rows` orders a whole list.
fn sort_tail(
    rows: &mut PlanEdit<'_>,
    start: i32,
    compare: impl Fn(PlanRef<'_>, PlanRef<'_>) -> Ordering,
) {
    if rows.view().kind() == ARRAY {
        rows.sort_rows_from(start, compare);
    }
}

/// The sign of a difference. NaN counts as equal, as in the original callbacks.
pub(crate) fn number_sign(d: f64) -> Ordering {
    d.partial_cmp(&0.0).unwrap_or(Ordering::Equal)
}

fn contains_text(text: &CStr, part: &[u8]) -> bool {
    text.to_bytes().windows(part.len()).any(|w| w == part)
}

fn text_or<'a>(o: PlanRef<'a>, key: &CStr, fallback: &'a CStr) -> &'a CStr {
    let s = o.text(key);
    if s.is_empty() {
        fallback
    } else {
        s
    }
}

/// # Safety
/// `s` is null or terminated text that stays unchanged for `'a`.
unsafe fn borrowed<'a>(s: *mut i8) -> &'a CStr {
    if s.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(s) }
    }
}

/// Library preference for one row per group of identical openings.
pub(crate) fn sum_openings(prefs: PlanRef<'_>) -> bool {
    prefs.field(c"doorWindowLibrary").option(
        c"sumSimilar",
        prefs.option(c"doorWindowLibrary.sumSimilar", true),
    )
}

/// The plan and catalog behind one schedule. The builders never edit either,
/// and native lookups return nodes and text owned by one of them.
#[derive(Clone, Copy)]
struct Source<'a> {
    lib: Library,
    plan: PlanItem<'a>,
    catalog: PlanRef<'a>,
}

// Every lookup below relies on `Source::new`, which promised a live plan and
// catalog. A `PlanItem` is always a live node or null, and a `CStr` is always
// terminated.
impl<'a> Source<'a> {
    /// # Safety
    /// `p` is null or a live plan. It and the catalog stay unchanged for `'a`.
    unsafe fn new(p: *mut Json) -> Self {
        Self {
            lib: scene_library(),
            plan: unsafe { PlanItem::from_raw(p) },
            catalog: unsafe { PlanRef::from_raw(scene_library().data) },
        }
    }

    fn definition(self, o: PlanItem<'_>) -> PlanItem<'a> {
        // SAFETY: a definition belongs to the catalog or plan.
        unsafe { PlanItem::from_raw(definition(self.lib, o.raw())) }
    }

    fn metric(self) -> bool {
        self.units() >= MM
    }

    fn units(self) -> i32 {
        plan_units(self.plan.view())
    }

    fn length(self, x: f64) -> TextBuf<64> {
        // SAFETY: plan_length writes at most its documented 64 bytes.
        unsafe { TextBuf::fill(|out| plan_length(out, x, self.plan.raw())) }
    }

    fn plant_size(self, x: f64) -> TextBuf<64> {
        // SAFETY: format_plant_size writes at most 64 bytes.
        unsafe { TextBuf::fill(|out| format_plant_size(out, x, self.units())) }
    }

    fn room_name(self, tag: PlanItem<'a>) -> &'a CStr {
        // SAFETY: the name is static or belongs to the plan or catalog.
        unsafe { borrowed(room_name(self.lib, self.plan.raw(), tag.raw())) }
    }

    fn surface(self, owner: PlanItem<'a>, slot: &CStr) -> &'a CStr {
        let slot = slot.as_ptr().cast_mut();
        // SAFETY: the material ID is static or belongs to the plan.
        unsafe { borrowed(surface_override(self.plan.raw(), owner.raw(), slot)) }
    }

    fn default_surface(self, owner: PlanItem<'a>, slot: &CStr) -> &'a CStr {
        let (p, slot) = (self.plan.raw(), slot.as_ptr().cast_mut());
        // SAFETY: the material ID is static or belongs to the plan or catalog.
        unsafe { borrowed(surface_default(self.lib, p, owner.raw(), slot)) }
    }

    fn material_name(self, material: &'a CStr) -> &'a CStr {
        let (p, key) = (self.plan.raw(), material.as_ptr().cast_mut());
        // SAFETY: the material belongs to the plan or catalog.
        let def = unsafe { PlanRef::from_raw(material_def(self.lib, p, key)) };
        text_or(def, c"name", material)
    }

    fn finish(self, o: PlanItem<'a>, key: &CStr, fallback: &'a CStr) -> &'a CStr {
        let chosen = self.surface(o, key);
        self.material_name(if chosen.is_empty() { fallback } else { chosen })
    }

    fn faces(self, level: PlanRef<'_>) -> DetectedFaces {
        // SAFETY: detection only reads the live plan and this ID.
        unsafe { DetectedFaces::new(self.plan.raw(), level.id().as_ptr().cast_mut()) }
    }

    fn face_tag(self, faces: &DetectedFaces, index: usize) -> PlanItem<'a> {
        let tag = faces.rooms().get(index).map_or(null_mut(), |r| r.tag);
        // SAFETY: faces come from this plan, so a tag is one of its nodes.
        unsafe { PlanItem::from_raw(tag) }
    }

    fn room_at_label(self, faces: &DetectedFaces, pos: V) -> &'a CStr {
        faces
            .room_at(pos)
            .map_or(c"", |i| self.room_name(self.face_tag(faces, i)))
    }

    fn level_position(self, key: &CStr) -> i32 {
        self.plan
            .field(c"levels")
            .children()
            .position(|l| l.is(c"id", key))
            .map_or(-1, |i| i as i32)
    }

    fn level_name(self, index: i32) -> &'a CStr {
        self.plan.field(c"levels").at(index).text(c"name")
    }
}

#[no_mangle]
pub unsafe extern "C" fn schedule_definition(key: *mut i8) -> *mut Json {
    find_id(
        get(scene_library().data, c"schedules".as_ptr().cast_mut()),
        key,
    )
}

/// Add a value to a joined field unless the row already lists it. The hidden
/// list keeps names that contain the separator distinct.
fn append_unique(r: &mut PlanEdit<'_>, key: &CStr, s: &CStr, sep: &CStr) {
    if s.is_empty() {
        return;
    }
    let list = joined_text(80, &[c"_values_", key]);
    r.default_array(&list);
    if r.view().field(&list).children().any(|v| v.as_text() == s) {
        return;
    }
    let previous = r.view().text(key);
    if previous.count_bytes() + s.count_bytes() + sep.count_bytes() >= TEXT_LIMIT {
        return;
    }
    let sep = if previous.is_empty() { c"" } else { sep };
    let joined = joined_text(TEXT_LIMIT, &[previous, sep, s]);
    push_text(&mut r.field(&list), s);
    r.set_text(key, &joined);
}

fn dash_if_missing(r: &mut PlanEdit<'_>, key: &CStr) {
    if r.view().field(key).is_null() {
        r.set_text(key, c"-");
    }
}

fn dimension_text(src: Source<'_>, row: &mut PlanEdit<'_>, key: &CStr, x: f64) {
    row.set_text(key, src.length(x).text());
}

/// Width, depth and, when present, height.
fn size_text(src: Source<'_>, r: &mut PlanEdit<'_>, o: PlanRef<'_>) {
    let w = src.length(o.num(c"width"));
    let d = src.length(o.num(c"depth"));
    let by = c" \xc3\x97 ";
    let size = if o.num(c"height") > 0.0 {
        let h = src.length(o.num(c"height"));
        joined_text(208, &[w.text(), by, d.text(), by, h.text()])
    } else {
        joined_text(208, &[w.text(), by, d.text()])
    };
    r.set_text(c"size", &size);
}

/// Reading order: down the plan, then across rooms on the same line.
fn location_order(a: V, b: V) -> Ordering {
    let down = a.y - b.y;
    number_sign(if down.abs() < 0.0001 { a.x - b.x } else { down })
}

/// The finish seen from one room on a wall edge.
fn wall_finish<'a>(
    src: Source<'a>,
    faces: &mut DetectedFaces,
    e: Stretch,
    room: usize,
) -> &'a CStr {
    // SAFETY: a detected wall is a node of the unchanged source plan.
    let wall = unsafe { PlanItem::from_raw(e.wall) };
    let left = e.left == room as i32;
    let side = if left { c"left" } else { c"right" };
    let mut material = src.surface(wall, side);
    if material.is_empty() {
        material = src.default_surface(wall, side);
    }
    if material.is_empty() {
        material = c"paint-white";
    }
    let mut found = false;
    // SAFETY: the faces and wall are live. face_slot writes at most 128 bytes.
    let slot = unsafe {
        TextBuf::<128>::fill(|out| {
            found = face_slot(faces.as_ptr_for_read(), e.wall, left, room as i32, out);
        })
    };
    if found {
        let shared = src.surface(wall, slot.text());
        if !shared.is_empty() {
            material = shared;
        }
    }
    src.material_name(material)
}

fn room_rows(
    src: Source<'_>,
    l: PlanRef<'_>,
    faces: &mut DetectedFaces,
    floor: i32,
    rows: &mut PlanEdit<'_>,
) {
    let mut ordered: Vec<usize> = (0..faces.rooms().len())
        .filter(|&i| faces.rooms()[i].area >= 144.0)
        .collect();
    crt_sort(&mut ordered, |&a, &b| {
        location_order(faces.rooms()[a].label, faces.rooms()[b].label)
    });
    for (i, &index) in ordered.iter().enumerate() {
        if rows.view().count() >= ROW_LIMIT {
            break;
        }
        let mut row = rows.append_object();
        set_string(&mut row, c"no", format!("{floor}{:02}", i + 1));
        room_row(src, l, faces, index, &mut row);
    }
}

fn room_row(
    src: Source<'_>,
    l: PlanRef<'_>,
    faces: &mut DetectedFaces,
    index: usize,
    r: &mut PlanEdit<'_>,
) {
    let area = faces.rooms()[index].area;
    let tag = src.face_tag(faces, index);
    // SAFETY: the tag belongs to the plan, and the kind is static or its text.
    let kind = unsafe { borrowed(room_kind(src.lib, src.plan.raw(), tag.raw())) };
    let type_ = tag.text(c"type");
    let exterior = kind == c"exterior";
    let open = kind == c"open-below";
    r.set_text(c"name", src.room_name(tag));
    r.set_text(c"floor", l.text(c"name"));
    if type_ != c"unspecified" {
        let label = src.catalog.field(c"rooms").find_id(type_).text(c"label");
        let edit = src.plan.field(c"roomTypeEdits").field(type_);
        r.set_text(c"type", text_or(edit, c"label", label));
    }
    r.set_number(c"area", area);
    let mut perimeter = 0.0;
    for j in 0..faces.corners(index).len() {
        let corners = faces.corners(index);
        perimeter += dist(corners[j], corners[(j + 1) % corners.len()]);
        if !exterior {
            let e = faces.edges()[faces.boundary(index)[j] as usize / 2];
            let finish = wall_finish(src, faces, e, index);
            append_unique(r, c"wallFinish", finish, c", ");
        }
    }
    r.set_number(c"perimeter", perimeter);
    let applied = text_or(tag.field(c"typeApplied"), c"floor", c"floor-oak");
    let finish = if open {
        c"-"
    } else {
        src.finish(tag, c"floor", applied)
    };
    r.set_text(c"finish", finish);
    if !exterior && kind != c"attic" {
        let wall_height = l.num(c"height");
        // SAFETY: the index is one of these live faces.
        let h = unsafe { ceiling_base(faces.as_ptr_for_read(), index as i32, wall_height) };
        r.set_number(c"ceiling", h);
        let volume = if src.metric() {
            (area * h / 6102.374409473228).round() / 10.0
        } else {
            (area * h / 1728.0).round()
        };
        r.set_number(c"volume", volume);
        if !open {
            let finish = src.finish(tag, c"ceiling", c"paint-ceiling");
            r.set_text(c"ceilingFinish", finish);
        }
    }
    // SAFETY: the lookup reads live nodes and gives us the new list.
    let moldings =
        unsafe { ScheduleTree::from_raw(room_moldings(src.lib, src.plan.raw(), tag.raw())) };
    for m in moldings.item().children() {
        let key = m.text(c"type");
        if key == c"base" || key == c"crown" {
            let profile = m.text(c"profile");
            let profiles = src.catalog.field(c"trim").field(c"profiles");
            let label = text_or(profiles.find_id(profile), c"label", profile);
            append_unique(r, key, label, c", ");
        }
    }
    for key in [
        c"base",
        c"crown",
        c"ceiling",
        c"ceilingFinish",
        c"wallFinish",
        c"volume",
    ] {
        dash_if_missing(r, key);
    }
}

/// By type, thickest first, then in plan order.
fn wall_order(a: PlanRef<'_>, b: PlanRef<'_>) -> Ordering {
    compare_names(a.text(c"type"), b.text(c"type")).then_with(|| {
        let mut d = b.num(c"_thick") - a.num(c"_thick");
        if d == 0.0 {
            d = a.num(c"_index") - b.num(c"_index");
        }
        number_sign(d)
    })
}

/// Number the rows added since `start` as W01, W02 and so on.
fn number_rows(rows: &mut PlanEdit<'_>, start: i32, prefix: char) {
    for i in start..rows.view().count() {
        set_string(&mut rows.at(i), c"no", format!("{prefix}{:02}", i + 1));
    }
}

fn exterior_wall(w: PlanItem<'_>, faces: &DetectedFaces) -> bool {
    !w.text(c"extSide").is_empty()
        || faces.edges().iter().any(|&e| {
            // SAFETY: the edge wall is this live wall when it is inspected.
            e.wall == w.raw()
                && (unsafe { dim_exterior(e) } != 0
                    || (w.is(c"kind", c"deck-railing") && (e.left >= 0) != (e.right >= 0)))
        })
}

fn wall_rows(src: Source<'_>, l: PlanRef<'_>, faces: &DetectedFaces, rows: &mut PlanEdit<'_>) {
    let start = rows.view().count();
    for (i, w) in src.plan.item(c"walls").items().enumerate() {
        if !w.is(c"levelId", l.id()) {
            continue;
        }
        if rows.view().count() >= ROW_LIMIT {
            break;
        }
        let mut row = rows.append_object();
        let r = &mut row;
        let type_ = src.plan.field(c"wallTypes").find_id(w.text(c"typeId"));
        let plain = if w.is(c"kind", c"half") {
            c"Half Wall"
        } else {
            c"Wall"
        };
        let kind = text_or(src.catalog.field(c"wallKinds"), w.text(c"kind"), plain);
        r.set_text(c"kind", kind);
        r.set_text(c"type", text_or(type_, c"name", kind));
        r.set_text(c"floor", l.text(c"name"));
        r.set_number(c"_index", i as f64);
        r.set_number(c"_thick", w.num(c"thickness"));
        dimension_text(src, r, c"thickness", w.num(c"thickness"));
        dimension_text(src, r, c"height", w.num(c"height"));
        let len = length(w.direction());
        r.set_number(c"length", len);
        // SAFETY: the wall is a live node of the source plan.
        let heights = unsafe { wall_top(w.raw(), 0.0) + wall_top(w.raw(), len) };
        r.set_number(c"area", len * heights * 0.5);
        let location = if exterior_wall(w, faces) {
            c"Exterior"
        } else {
            c"Interior"
        };
        r.set_text(c"location", location);
    }
    sort_tail(rows, start, wall_order);
    number_rows(rows, start, 'W');
}

/// The part of a category after its first slash, or all of it.
fn subcategory(category: &CStr) -> &CStr {
    let bytes = category.to_bytes_with_nul();
    let start = bytes.iter().position(|&b| b == b'/').map_or(0, |i| i + 1);
    CStr::from_bytes_until_nul(&bytes[start..]).unwrap_or_default()
}

fn furniture_rows(src: Source<'_>, l: PlanRef<'_>, faces: &DetectedFaces, rows: &mut PlanEdit<'_>) {
    let start = rows.view().count();
    for o in src.plan.item(c"objects").items() {
        if !o.is(c"levelId", l.id()) {
            continue;
        }
        let item = src.definition(o);
        let category = item.text(c"category");
        let bytes = category.to_bytes();
        if !bytes.starts_with(b"Furniture") && !bytes.starts_with(b"Decor") {
            continue;
        }
        if rows.view().count() >= ROW_LIMIT {
            break;
        }
        let mut row = rows.append_object();
        let r = &mut row;
        r.set_text(c"name", text_or(o.view(), c"label", item.text(c"name")));
        r.set_text(c"category", subcategory(category));
        size_text(src, r, o.view());
        r.set_text(c"floor", l.text(c"name"));
        r.set_text(c"room", src.room_at_label(faces, o.xy()));
    }
    sort_tail(rows, start, |a, b| {
        compare_names(a.text(c"name"), b.text(c"name"))
    });
    number_rows(rows, start, 'F');
}

/// Expand macros and put the whole note on one line.
fn note_line(src: Source<'_>, level: &CStr, text: &CStr) -> CString {
    let (level, text) = (level.as_ptr().cast_mut(), text.as_ptr().cast_mut());
    // SAFETY: the inputs outlive the call. The result is new terminated text
    // which we copy once and release with the matching allocator.
    let mut bytes = unsafe {
        let s = expand_text(src.plan.raw(), level, text);
        let bytes = borrowed(s).to_bytes().to_vec();
        free(s.cast());
        bytes
    };
    for b in &mut bytes {
        if matches!(b, b'\n' | b'\r') {
            *b = b' ';
        }
    }
    CString::new(bytes).unwrap_or_default()
}

fn notes_for_level(
    src: Source<'_>,
    l: PlanRef<'_>,
    faces: &DetectedFaces,
    rows: &mut PlanEdit<'_>,
    numbers: PlanRef<'_>,
) {
    let kind = if numbers.count() != 0 {
        c"note"
    } else {
        c"callout"
    };
    for o in src.plan.field(c"annotations").children() {
        if !o.is(c"levelId", l.id()) || !o.is(c"kind", kind) || o.field(c"at").is_null() {
            continue;
        }
        if rows.view().count() >= ROW_LIMIT {
            break;
        }
        let next = f64::from(rows.view().count() + 1);
        let mut r = rows.append_object();
        r.set_number(c"no", numbers.number(o.id(), next));
        r.set_text(c"note", &note_line(src, l.id(), o.text(c"text")));
        r.set_text(c"floor", l.text(c"name"));
        r.set_text(c"room", src.room_at_label(faces, o.point(c"at")));
    }
}

pub(crate) fn opening_size_text(o: PlanRef<'_>, unit: i32) -> CString {
    let (w, h) = (o.num(c"width"), o.num(c"height"));
    let mut text = if unit >= MM {
        format!("{:.0}x{:.0}", (w * 25.4).round(), (h * 25.4).round())
    } else {
        let [a, b] = [w, h].map(|x| clamp(x.round(), 0., 10000000.) as i32);
        format!("{}{}{}{}", a / 12, a % 12, b / 12, b % 12)
    };
    text.truncate(79);
    CString::new(text).unwrap_or_default()
}

/// # Safety
/// Supply 80 writable bytes at size. Both nodes are live or null.
#[no_mangle]
pub unsafe extern "C" fn opening_size(p: *mut Json, o: *mut Json, size: *mut i8) {
    if size.is_null() {
        return;
    }
    let text = unsafe { opening_size_text(PlanRef::from_raw(o), plan_units(PlanRef::from_raw(p))) };
    let bytes = text.as_bytes_with_nul();
    // SAFETY: the owned size code is at most 79 bytes plus its terminator.
    unsafe {
        size.copy_from_nonoverlapping(bytes.as_ptr().cast(), bytes.len());
    }
}

/// The separate window units of a bay, or null when it is listed as one.
#[no_mangle]
pub unsafe extern "C" fn bay_components(o: *mut Json) -> *mut Json {
    let spec = PlanRef::from_raw(definition(scene_library(), o));
    let bay = [c"bow", c"bay", c"box"];
    if !bay.iter().any(|family| spec.is(c"family", family)) {
        return null_mut();
    }
    let details = ScheduleTree::from_raw(opening_details(o));
    if details.item().is(c"bayLabel", c"single") {
        return null_mut();
    }
    // A bow has at most 12 sections, so every station fits.
    let mut points = [V::default(); 13];
    let n = bay_profile(o, details.item().raw(), points.as_mut_ptr());
    let styles: Vec<&CStr> = (0..n)
        .map(|i| borrowed(bay_style(details.item().raw(), i, n)))
        .collect();
    let mut parts = ScheduleTree::new(ARRAY);
    bay_parts(
        PlanRef::from_raw(o),
        details.item().view(),
        spec.text(c"label"),
        &points,
        &styles,
        &mut parts.edit(),
    );
    parts.into_raw()
}

/// Add one window for each style, between consecutive stations.
fn bay_parts(
    o: PlanRef<'_>,
    details: PlanRef<'_>,
    label: &CStr,
    points: &[V],
    styles: &[&CStr],
    parts: &mut PlanEdit<'_>,
) {
    let n = styles.len();
    for (i, (ends, style)) in points.windows(2).zip(styles).enumerate() {
        // Leave the corner posts and end trim out of each unit.
        let width = dist(ends[0], ends[1])
            - if i != 0 { 1.75 } else { 0.5 }
            - if i + 1 == n { 0.5 } else { 1.75 };
        if width < 6.0 {
            continue;
        }
        let mut part = parts.append_object();
        let suffix = CString::new(format!("#{i}")).unwrap_or_default();
        part.set_text(c"id", &joined_text(640, &[o.id(), &suffix]));
        part.set_text(c"wallId", o.text(c"wallId"));
        part.set_text(c"kind", c"window");
        part.set_text(c"style", style);
        part.set_text(c"partOf", label);
        part.set_number(c"width", width.round());
        for key in [c"height", c"sill", c"offset"] {
            part.set_number(key, o.num(key));
        }
        for key in [c"glass", c"lites"] {
            part.set_text(key, text_or(o, key, details.text(key)));
        }
        part.set_point(c"a", ends[0]);
        part.set_point(c"b", ends[1]);
    }
}

fn handing(o: PlanRef<'_>, r: PlanRef<'_>, spec: PlanRef<'_>) -> &'static CStr {
    let right = o.flag(c"hingeAtB");
    let pair = r.flag(c"pair");
    let n = spec.number(c"panels", 1.0) as i32;
    let pick = |yes: bool, a: &'static CStr, b: &'static CStr| if yes { a } else { b };
    match r.text(c"family").to_bytes() {
        b"hinged" | b"entry" | b"shower" | b"pocket" if pair => c"Pair",
        b"hinged" | b"entry" | b"shower" => pick(right == o.flag(c"swingRight"), c"RH", c"LH"),
        b"double" => c"Pair",
        b"sliding" if n == 3 => c"OXO",
        b"sliding" => pick(right, c"OX", c"XO"),
        b"bypass" => c"Bypass",
        b"pocket" => pick(right, c"Pocket right", c"Pocket left"),
        b"bifold" if r.num(c"bifoldPanels") == 4.0 => c"Pair",
        b"bifold" => pick(right, c"RH", c"LH"),
        b"barn" => pick(right, c"Slides right", c"Slides left"),
        b"garage" => c"Overhead",
        b"casement" if n == 1 => pick(right, c"RH", c"LH"),
        b"casement" => pick(n == 2, c"LH/RH", c"LH/F/RH"),
        b"win-sliding" => pick(n == 3, c"XOX", c"XO"),
        b"awning" => c"Top hinged",
        b"hopper" => c"Bottom hinged",
        b"single-hung" | b"double-hung" => c"Hung",
        _ => c"-",
    }
}

/// List the units of a mulled opening while they fit in a whole label.
fn mulled_name<'a>(names: impl Iterator<Item = &'a CStr>) -> CString {
    let mut label = b"Mulled Unit (".to_vec();
    for (i, name) in names.enumerate() {
        if label.len() + name.count_bytes() + 6 >= LABEL_LIMIT {
            break;
        }
        if i != 0 {
            label.extend_from_slice(b" + ");
        }
        label.extend_from_slice(name.to_bytes());
    }
    label.push(b')');
    CString::new(label).unwrap_or_default()
}

fn single_name(o: PlanRef<'_>, r: PlanRef<'_>, spec: PlanRef<'_>) -> CString {
    let title = spec.text(c"label");
    let part_of = o.text(c"partOf");
    if !part_of.is_empty() {
        return joined_text(LABEL_LIMIT, &[title, c" (", part_of, c" component)"]);
    }
    let pair = (r.flag(c"pair") && (r.is(c"family", c"hinged") || r.is(c"family", c"pocket")))
        || (r.num(c"bifoldPanels") == 4.0 && !contains_text(title, b"Double"));
    let arch = r.num(c"rise") > 0.0
        && ![&b"Arch"[..], b"Round", b"Eyebrow"]
            .iter()
            .any(|word| contains_text(title, word));
    let double = if pair { c"Double " } else { c"" };
    if arch {
        let parts = [double, title, c" (", r.text(c"arch"), c" top)"];
        joined_text(LABEL_LIMIT, &parts)
    } else {
        joined_text(LABEL_LIMIT, &[double, title])
    }
}

fn opening_name(src: Source<'_>, o: PlanItem<'_>, r: PlanRef<'_>, spec: PlanRef<'_>) -> CString {
    // SAFETY: the opening is live. We own the returned list, which may be null.
    let parts = unsafe { ScheduleTree::from_raw(opening_parts(o.raw())) };
    let parts = parts.item();
    if parts.is_null() {
        return single_name(o.view(), r, spec);
    }
    mulled_name(
        parts
            .items()
            .map(|part| src.definition(part).text(c"label")),
    )
}

fn glass_text(r: PlanRef<'_>, glazed: bool) -> CString {
    if !glazed {
        return c"-".to_owned();
    }
    let glass = match r.text(c"glass").to_bytes() {
        b"frosted" => c"Frosted",
        b"tinted" => c"Tinted",
        _ => c"Clear",
    };
    let lites = r.text(c"lites");
    if lites.is_empty() || lites == c"none" {
        glass.to_owned()
    } else {
        joined_text(128, &[glass, c", ", lites, c" lites"])
    }
}

/// Whether an existing row has every field of a new one, with equal values.
fn same_opening(new: PlanRef<'_>, old: PlanRef<'_>) -> bool {
    new.children().all(|field| {
        let key = field.key().unwrap_or_default();
        !old.field(key).is_null()
            && old.num(key) == new.num(key)
            && old.text(key) == field.as_text()
    })
}

/// Openings on one floor. `sum` gives identical ones a single row.
struct OpeningLevel<'a> {
    src: Source<'a>,
    level: PlanRef<'a>,
    floor: i32,
    sum: bool,
}

impl OpeningLevel<'_> {
    fn row(
        &self,
        w: PlanItem<'_>,
        o: PlanItem<'_>,
        faces: &mut DetectedFaces,
        rows: &mut PlanEdit<'_>,
    ) {
        if rows.view().count() >= ROW_LIMIT {
            return;
        }
        let src = self.src;
        let mut sides = [0; 2];
        // SAFETY: all nodes and faces are live. The lookup fills two sides.
        let exterior = unsafe {
            let faces = faces.as_ptr_for_read();
            opening_rooms(faces, w.raw(), o.raw(), sides.as_mut_ptr())
        };
        let mut new = ScheduleTree::new(OBJECT);
        self.describe(o, exterior, &mut new.edit());
        let same = if self.sum {
            let new = new.item().view();
            rows.view().children().position(|b| same_opening(new, b))
        } else {
            None
        };
        let index = f64::from(rows.view().count() + 1);
        let mut a = if let Some(same) = same {
            rows.at(same as i32)
        } else {
            let mut a = push_tree(rows, new);
            a.set_number(c"_floor", f64::from(self.floor));
            a.set_flag(c"_door", o.is(c"kind", c"door"));
            a.set_number(c"_index", index);
            a
        };
        let quantity = a.view().num(c"qty") + 1.0;
        a.set_number(c"qty", quantity);
        append_unique(&mut a, c"level", self.level.text(c"name"), c", ");
        for side in sides {
            if let Ok(side) = usize::try_from(side) {
                let name = src.room_name(src.face_tag(faces, side));
                append_unique(&mut a, c"room", name, c" / ");
            }
        }
        a.default_array(c"refs");
        push_text(&mut a.field(c"refs"), o.id());
    }

    /// Every field that must match before openings share one row.
    fn describe(&self, o: PlanItem<'_>, exterior: bool, a: &mut PlanEdit<'_>) {
        let src = self.src;
        // SAFETY: the opening is live, and we own its new detail object.
        let details = unsafe { ScheduleTree::from_raw(opening_details(o.raw())) };
        let r = details.item().view();
        let spec = src.definition(o).view();
        let window = o.is(c"kind", c"window");
        let size = opening_size_text(o.view(), src.units());
        a.set_text(c"size", text_or(o.view(), c"labelText", &size));
        dimension_text(src, a, c"width", o.num(c"width"));
        dimension_text(src, a, c"height", o.num(c"height"));
        a.set_text(c"style", &opening_name(src, o, r, spec));
        a.set_text(c"swing", handing(o.view(), r, spec));
        let glazed =
            spec.flag(c"glazed") || (r.is(c"family", c"garage") && r.flag(c"garageWindows"));
        a.set_text(c"glass", &glass_text(r, glazed));
        if r.flag(c"tempered") && (glazed || window) {
            append_unique(a, c"notes", c"Tempered", c", ");
        }
        if window && r.flag(c"egress") {
            append_unique(a, c"notes", c"Egress", c", ");
        }
        if !window && r.flag(c"fireDoor") {
            append_unique(a, c"notes", c"Fire door", c", ");
        }
        dash_if_missing(a, c"notes");
        if window {
            dimension_text(src, a, c"sill", o.num(c"sill"));
            dimension_text(src, a, c"top", o.num(c"height") + o.num(c"sill"));
            if r.field(c"uFactor").kind() == NUMBER {
                // SAFETY: snprintf is given the size of this buffer.
                let u = unsafe {
                    TextBuf::<32>::fill(|out| {
                        snprintf(out, 32, c"%.2f".as_ptr().cast_mut(), r.num(c"uFactor"));
                    })
                };
                a.set_text(c"ufactor", u.text());
            } else {
                a.set_text(c"ufactor", c"-");
            }
        }
        let location = if exterior { c"Exterior" } else { c"Interior" };
        a.set_text(c"location", location);
        a.set_number(c"_width", o.num(c"width"));
        a.set_number(c"_height", o.num(c"height"));
    }
}

/// By floor, doors before windows, widest first, then in plan order.
fn opening_order(a: PlanRef<'_>, b: PlanRef<'_>) -> Ordering {
    let difference = [
        a.num(c"_floor") - b.num(c"_floor"),
        f64::from(b.flag(c"_door")) - f64::from(a.flag(c"_door")),
        b.num(c"_width") - a.num(c"_width"),
        a.num(c"_index") - b.num(c"_index"),
    ]
    .into_iter()
    .find(|&d| d != 0.0);
    number_sign(difference.unwrap_or(0.0))
}

fn mark_openings(p: PlanRef<'_>, window: bool, rows: &mut PlanEdit<'_>) {
    let labels =
        p.settings()
            .field(c"scheduleLabels")
            .field(if window { c"window" } else { c"door" });
    let prefix = if !labels.field(c"prefix").is_null() {
        labels.text(c"prefix")
    } else if window {
        c"W"
    } else {
        c"D"
    };
    let first = clamp(labels.number(c"start", 1.0).round(), 0.0, 10000000.0);
    for i in 0..rows.view().count() {
        let number = first + f64::from(i);
        // SAFETY: the formatter is given the size of this buffer, and the
        // prefix stays live. It also repairs a character split by the limit.
        let mark = unsafe {
            TextBuf::<96>::fill(|out| {
                let format = c"%.64s%.0f".as_ptr().cast_mut();
                format_utf8!(out, 96usize, format, prefix.as_ptr(), number);
            })
        };
        let mut r = rows.at(i);
        r.set_text(c"mark", mark.text());
        dash_if_missing(&mut r, c"room");
    }
}

fn opening_rows(src: Source<'_>, window: bool, sum: bool, limited: &mut bool) -> ScheduleTree {
    let mut tree = ScheduleTree::new(ARRAY);
    let mut rows = tree.edit();
    for (k, level) in src.plan.field(c"levels").children().enumerate() {
        let group = OpeningLevel {
            src,
            level,
            floor: k as i32,
            sum,
        };
        let mut faces = None;
        for o in src.plan.item(c"openings").items() {
            // SAFETY: both nodes are live, and the host wall belongs to the plan.
            let w = unsafe { PlanItem::from_raw(host(src.plan.raw(), o.raw())) };
            if o.is(c"kind", c"window") != window || !w.is(c"levelId", level.id()) {
                continue;
            }
            let faces = faces.get_or_insert_with(|| src.faces(level));
            // SAFETY: the opening is live. We own the parts, which may be null.
            let parts = unsafe { ScheduleTree::from_raw(bay_components(o.raw())) };
            if parts.item().count() == 0 {
                group.row(w, o, faces, &mut rows);
            }
            for part in parts.item().items() {
                group.row(w, part, faces, &mut rows);
            }
        }
        if faces.is_some_and(|f| f.limited()) || rows.view().count() >= ROW_LIMIT {
            *limited = true;
        }
    }
    rows.sort_rows(opening_order);
    mark_openings(src.plan.view(), window, &mut rows);
    tree
}

/// Marks by opening ID, including the separate units of a bay.
#[no_mangle]
pub unsafe extern "C" fn opening_marks(p: *mut Json) -> *mut Json {
    let src = Source::new(p);
    let sum = sum_openings(PlanRef::from_raw(app().prefs.get()));
    let mut marks = ScheduleTree::new(OBJECT);
    let mut edit = marks.edit();
    for window in [false, true] {
        let rows = opening_rows(src, window, sum, &mut false);
        for r in rows.item().children() {
            for id in r.field(c"refs").children() {
                edit.set_text(id.as_text(), r.text(c"mark"));
            }
        }
    }
    marks.into_raw()
}

/// Owns the timbers and notes of one generated frame.
struct FrameParts(HouseFrame);

impl FrameParts {
    fn timbers(&self) -> &[Timber] {
        if self.0.items.is_null() || self.0.n <= 0 {
            return &[];
        }
        // SAFETY: the frame owns `n` initialized timbers until it is dropped.
        unsafe { std::slice::from_raw_parts(self.0.items, self.0.n as usize) }
    }
}

impl Drop for FrameParts {
    fn drop(&mut self) {
        // SAFETY: one owner, with no remaining references to the arrays.
        unsafe { free_frame(&raw mut self.0) }
    }
}

#[derive(Clone, Copy)]
struct Cut<'a> {
    floor: i32,
    order: usize,
    role: &'a CStr,
    member: &'a CStr,
    size: &'a CStr,
    length: f64,
}

fn cut_order(a: &Cut<'_>, b: &Cut<'_>) -> Ordering {
    a.floor
        .cmp(&b.floor)
        .then(a.order.cmp(&b.order))
        .then_with(|| a.role.cmp(b.role))
        .then_with(|| a.size.cmp(b.size))
        .then_with(|| a.length.partial_cmp(&b.length).unwrap_or(Ordering::Equal))
}

/// Take the leading cuts that share one row.
fn take_cuts<'a, 'b>(rest: &mut &'b [Cut<'a>]) -> Option<(Cut<'a>, usize)> {
    let first = *rest.first()?;
    let n = rest
        .iter()
        .position(|c| cut_order(&first, c).is_ne())
        .unwrap_or(rest.len());
    *rest = &rest[n..];
    Some((first, n))
}

/// The cut list entry for one timber, to the nearest eighth of an inch.
fn timber_cut<'a>(src: Source<'a>, m: &'a Timber) -> Cut<'a> {
    let roles = src.catalog.field(c"timberRoles");
    // SAFETY: a timber names its role and stock with terminated text, and its
    // level is a node of the unchanged plan. Stock entries are permanent.
    let (role, size, level, len) = unsafe {
        let name = borrowed(m.size);
        let stock = lumber(m.size);
        let size = if borrowed((*stock).size) == name {
            borrowed(stock_label(stock))
        } else {
            name
        };
        let len = timber_length((&raw const *m).cast_mut());
        (borrowed(m.role), size, PlanRef::from_raw(m.level), len)
    };
    Cut {
        floor: src.level_position(level.id()),
        order: roles
            .children()
            .position(|r| r.key() == Some(role))
            .unwrap_or(roles.count().max(0) as usize),
        role,
        member: text_or(roles, role, role),
        size,
        length: (len * 8.0 + 1e-8).round() / 8.0,
    }
}

fn frame_rows(src: Source<'_>, limited: &mut bool) -> ScheduleTree {
    let mut tree = ScheduleTree::new(ARRAY);
    let mut rows = tree.edit();
    let every = FRAME_EVERY as u32;
    // SAFETY: the plan is live, and the guard takes over the new frame.
    let frame = unsafe { FrameParts(build_frame(src.plan.raw(), every, false, null_mut())) };
    let mut cuts: Vec<Cut> = frame.timbers().iter().map(|m| timber_cut(src, m)).collect();
    crt_sort(&mut cuts, cut_order);
    let mut rest = &cuts[..];
    while let Some((cut, n)) = take_cuts(&mut rest) {
        if rows.view().count() >= ROW_LIMIT {
            *limited = true;
            break;
        }
        let mut r = rows.append_object();
        r.set_text(c"floor", src.level_name(cut.floor));
        r.set_text(c"member", cut.member);
        r.set_text(c"size", cut.size);
        dimension_text(src, &mut r, c"length", cut.length);
        r.set_number(c"count", n as f64);
    }
    *limited |= frame.0.limited;
    tree
}

/// One rating with its unit, or nothing when a number is expected but missing.
fn rating_text(key: &CStr, suffix: &CStr, fields: PlanRef<'_>) -> Option<CString> {
    if key == c"fuel" || key == c"face" {
        return Some(match fields.text(key).to_bytes() {
            b"gas" => c"Gas".to_owned(),
            b"electric" => c"Electric".to_owned(),
            _ => joined_text(128, &[fields.text(key)]),
        });
    }
    if fields.field(key).kind() != NUMBER {
        return None;
    }
    let x = fields.num(key);
    if key == c"btu" && (1000.0..1e9).contains(&x) && x.floor() == x {
        let n = x as i32;
        let grouped = if n < 1000000 {
            format!("{},{:03} BTU/h", n / 1000, n % 1000)
        } else {
            let (millions, thousands) = (n / 1000000, n / 1000 % 1000);
            format!("{millions},{thousands:03},{:03} BTU/h", n % 1000)
        };
        return CString::new(grouped).ok();
    }
    // SAFETY: snprintf is given the size of this buffer and terminated text.
    let text = unsafe {
        TextBuf::<128>::fill(|out| {
            let format = c"%.8g%s".as_ptr().cast_mut();
            snprintf(out, 128, format, x, suffix.as_ptr());
        })
    };
    Some(text.text().to_owned())
}

/// List the ratings set on an object, or else those of its catalog item.
fn add_capacity(r: &mut PlanEdit<'_>, o: PlanRef<'_>, it: PlanRef<'_>) {
    const RATINGS: [(&CStr, &CStr); 10] = [
        (c"gallons", c" gal"),
        (c"fuel", c""),
        (c"btu", c" BTU/h"),
        (c"afue", c"% AFUE"),
        (c"tons", c" ton"),
        (c"seer", c" SEER2"),
        (c"watts", c" W"),
        (c"cfm", c" CFM"),
        (c"face", c""),
        (c"pints", c" pints/day"),
    ];
    for (key, suffix) in RATINGS {
        let fields = [o.field(c"props"), it.field(c"defaultProps")]
            .into_iter()
            .find(|fields| !fields.field(key).is_null());
        if let Some(text) = fields.and_then(|fields| rating_text(key, suffix, fields)) {
            append_unique(r, c"rating", &text, c", ");
        }
    }
    dash_if_missing(r, c"rating");
}

#[no_mangle]
pub unsafe extern "C" fn mep_capacity(r: *mut Json, o: *mut Json, it: *mut Json) {
    let (o, it) = (PlanRef::from_raw(o), PlanRef::from_raw(it));
    add_capacity(&mut PlanEdit::from_raw(r), o, it);
}

fn equipment_order(a: PlanRef<'_>, b: PlanRef<'_>) -> Ordering {
    let difference = [
        a.num(c"_rank") - b.num(c"_rank"),
        a.num(c"_level") - b.num(c"_level"),
        a.num(c"_kind") - b.num(c"_kind"),
        b.num(c"_width") - a.num(c"_width"),
    ]
    .into_iter()
    .find(|&d| d != 0.0);
    if let Some(d) = difference {
        // NaN sorts low here, unlike in the other schedules.
        return if d > 0.0 {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    }
    compare_names(a.text(c"category"), b.text(c"category"))
        .then_with(|| compare_names(a.text(c"name"), b.text(c"name")))
        .then_with(|| ((a.num(c"_order") - b.num(c"_order")) as i32).cmp(&0))
}

fn connection_text(r: &mut PlanEdit<'_>, ports: PlanItem<'_>) {
    const KINDS: [(&CStr, &CStr, &CStr); 4] = [
        (c"hot", c"HW ", c"water"),
        (c"cold", c"CW ", c"water"),
        (c"drain", c"DR ", c"water"),
        (c"gas", c"G ", c"gas"),
    ];
    if ports.children().any(|port| port.is(c"type", c"wh-cold")) {
        append_unique(r, c"connections", c"CW in, HW out", c", ");
    }
    let mut parts = ScheduleTree::new(OBJECT);
    for (kind, label, group) in KINDS {
        for port in ports.items().filter(|port| port.is(c"type", kind)) {
            // SAFETY: the port is live, and the buffer has the required 80 bytes.
            let size = unsafe { TextBuf::<80>::fill(|out| run_size(port.raw(), false, out)) };
            let text = joined_text(96, &[label, size.text()]);
            append_unique(&mut parts.edit(), group, &text, c", ");
        }
    }
    let drain = |port: &PlanRef<'_>| port.is(c"type", c"drain");
    let drains = ports.children().filter(drain).count();
    let parts = parts.item();
    let mut water = parts.text(c"water").to_owned();
    if drains > 1 {
        let times = CString::new(format!("{drains} \u{d7} (")).unwrap_or_default();
        water = joined_text(512, &[&times, &water, c")"]);
    }
    append_unique(r, c"connections", &water, c", ");
    append_unique(r, c"connections", parts.text(c"gas"), c", ");
    dash_if_missing(r, c"connections");
}

fn same_equipment(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    let shown = [
        c"_catalog",
        c"size",
        c"description",
        c"mounting",
        c"connections",
        c"rating",
    ];
    a.num(c"_level") == b.num(c"_level") && shown.iter().all(|key| a.is(key, b.text(key)))
}

/// Count a unit on its existing row, or start a new one.
fn add_equipment(rows: &mut PlanEdit<'_>, mut new: ScheduleTree) {
    let r = new.item().view();
    let found = rows.view().children().position(|z| same_equipment(z, r));
    if let Some(index) = found {
        let mut row = rows.at(index as i32);
        let quantity = row.view().num(c"qty") + 1.0;
        row.set_number(c"qty", quantity);
        if !r.field(c"_length").is_null() {
            let total = row.view().num(c"_length") + r.num(c"_length");
            row.set_number(c"_length", total);
        }
    } else {
        let mut edit = new.edit();
        edit.set_number(c"qty", 1.0);
        edit.set_number(c"_order", f64::from(rows.view().count()));
        push_tree(rows, new);
    }
}

fn duct_row(src: Source<'_>, rows: &mut PlanEdit<'_>, o: PlanItem<'_>, info: PlanRef<'_>) {
    let flex = o.is(c"kind", c"flex-duct");
    let (kind, type_) = if flex {
        (2.0, c"Flex duct")
    } else if o.is(c"kind", c"supply-duct") {
        (0.0, c"Supply duct")
    } else {
        (1.0, c"Return duct")
    };
    let shape = if flex {
        c"flex"
    } else if o.is(c"shape", c"rect") {
        c"rectangular"
    } else {
        c"round"
    };
    // SAFETY: the run is a live node of the plan, and the buffer has 80 bytes.
    let (width, run, size) = unsafe {
        (
            run_width(o.raw()),
            run_length(src.plan.raw(), o.raw()),
            TextBuf::<80>::fill(|out| run_size(o.raw(), src.metric(), out)),
        )
    };
    let height = src.length(o.num(c"z"));
    let mounting = match o.text(c"elevation").to_bytes() {
        b"ceiling" => c"In ceiling".to_owned(),
        b"joists" => c"In floor joists".to_owned(),
        _ => joined_text(240, &[height.text(), c" AFF"]),
    };
    let description = joined_text(240, &[info.text(c"title"), c", ", shape]);
    let level = src.level_position(o.text(c"levelId"));
    let mut tree = ScheduleTree::new(OBJECT);
    let mut r = tree.edit();
    r.set_number(c"_rank", 4.0);
    r.set_number(c"_kind", kind);
    r.set_number(c"_level", f64::from(level));
    r.set_text(c"floor", src.level_name(level));
    r.set_text(c"_catalog", o.text(c"kind"));
    r.set_number(c"_width", width);
    r.set_number(c"_length", run);
    r.set_text(c"description", &description);
    r.set_text(c"type", type_);
    r.set_text(c"size", size.text());
    r.set_text(c"mounting", &mounting);
    add_equipment(rows, tree);
}

/// Name the sink in a cabinet, since the cabinet itself is not the fixture.
fn equipment_name(src: Source<'_>, o: PlanItem<'_>, name: &CStr, hvac: bool) -> CString {
    let name = text_or(o.view(), c"label", name);
    // SAFETY: the plan and object are live. A cabinet has at most two basins.
    let sink = unsafe {
        if hvac || cabinet_type(o.raw()).is_null() {
            return name.to_owned();
        }
        let c = cabinet(src.plan.raw(), o.raw());
        let mut basins = [Basin::default(); 2];
        let n = cabinet_basins(c, basins.as_mut_ptr());
        match (c.vanity, n > 1) {
            (true, true) => c"2 lavatories",
            (true, false) => c"lavatory",
            _ => c"kitchen sink",
        }
    };
    joined_text(1024, &[name, c" - ", sink])
}

fn mounting_text(src: Source<'_>, o: PlanRef<'_>, it: PlanRef<'_>) -> CString {
    let elevation = o.num(c"elevation");
    let prefix = match it.text(c"mount").to_bytes() {
        b"ceiling" => return c"Ceiling".to_owned(),
        b"wall" => c"Wall, ",
        _ if elevation > 0.0 => c"",
        _ => return c"Floor".to_owned(),
    };
    joined_text(96, &[prefix, src.length(elevation).text(), c" AFF"])
}

fn equipment_rows(src: Source<'_>, hvac: bool, limited: &mut bool) -> ScheduleTree {
    let mut tree = ScheduleTree::new(ARRAY);
    let mut rows = tree.edit();
    for o in src.plan.item(c"objects").items() {
        let it = src.definition(o);
        let category = it.text(c"category");
        let mechanical = category
            .to_bytes()
            .get(..15)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"Mechanical/HVAC"));
        if it.is_null() || mechanical != hvac {
            continue;
        }
        let role = it.field(c"mep").text(c"role").to_bytes();
        // SAFETY: the plan and object are live, and we own the new port list.
        let ports = unsafe {
            ScheduleTree::from_raw(if hvac {
                null_mut()
            } else {
                mep_ports(src.plan.raw(), o.raw())
            })
        };
        let plumbing = matches!(
            role,
            b"water-heater" | b"plumbing-equipment" | b"plumbing-fixture"
        );
        if !hvac && !plumbing && ports.item().count() == 0 {
            continue;
        }
        if rows.view().count() >= ROW_LIMIT {
            *limited = true;
            break;
        }
        let (rank, type_) = match role {
            b"supply-register" => (2.0, c"Supply"),
            b"return-grille" => (3.0, c"Return"),
            b"terminal" => (1.0, c"Heating terminal"),
            _ => (0.0, c"Equipment"),
        };
        let level = src.level_position(o.text(c"levelId"));
        let mut new = ScheduleTree::new(OBJECT);
        let mut r = new.edit();
        r.set_number(c"_rank", rank);
        r.set_number(c"_level", f64::from(level));
        r.set_text(c"_catalog", it.id());
        r.set_text(c"floor", src.level_name(level));
        r.set_text(c"category", category);
        r.set_text(c"name", it.text(c"name"));
        let name = equipment_name(src, o, it.text(c"name"), hvac);
        r.set_text(c"description", &name);
        size_text(src, &mut r, o.view());
        add_capacity(&mut r, o.view(), it.view());
        if hvac {
            r.set_text(c"type", type_);
            r.set_text(c"mounting", &mounting_text(src, o.view(), it.view()));
        } else {
            connection_text(&mut r, ports.item());
        }
        add_equipment(&mut rows, new);
    }
    if hvac {
        for o in src.plan.item(c"mepRuns").items() {
            // SAFETY: the run is live, and its type belongs to the catalog.
            let info = unsafe { PlanRef::from_raw(run_info(o.raw())) };
            if !info.is(c"family", c"duct") {
                continue;
            }
            if rows.view().count() >= ROW_LIMIT {
                *limited = true;
                break;
            }
            duct_row(src, &mut rows, o, info);
        }
    }
    rows.sort_rows(equipment_order);
    mark_equipment(src, hvac, &mut rows);
    tree
}

/// Number equipment, grilles and ducts separately. Ducts also show a total.
fn mark_equipment(src: Source<'_>, hvac: bool, rows: &mut PlanEdit<'_>) {
    let mut used = [0; 3];
    for i in 0..rows.view().count() {
        let mut r = rows.at(i);
        let rank = r.view().num(c"_rank") as i32;
        let group = usize::from(rank >= 2) + usize::from(rank >= 4);
        let code = if hvac { ['M', 'G', 'D'][group] } else { 'P' };
        used[group] += 1;
        set_string(&mut r, c"mark", format!("{code}{}", used[group]));
        if group == 2 {
            let total = src.length(r.view().num(c"_length"));
            r.set_text(c"rating", &joined_text(96, &[total.text(), c" total"]));
        }
    }
}

fn plant_dimensions(src: Source<'_>, r: &mut PlanEdit<'_>, key: &CStr, plant: PlanRef<'_>) {
    let h = src.plant_size(plant.num(c"height"));
    let w = src.plant_size(plant.num(c"spread"));
    r.set_text(key, &joined_text(144, &[h.text(), c" \xc3\x97 ", w.text()]));
}

fn plant_row(src: Source<'_>, r: &mut PlanEdit<'_>, group: PlanRef<'_>, species: PlanItem<'_>) {
    r.set_number(c"qty", group.num(c"qty"));
    r.set_text(c"name", species.text(c"name"));
    r.set_text(c"botanical", species.text(c"botanical"));
    let type_ = species.text(c"type");
    r.set_text(c"type", src.catalog.field(c"plantTypes").text(type_));
    plant_dimensions(src, r, c"size", group);
    plant_dimensions(src, r, c"mature", species.view());
    let zones = species.item(c"zones");
    if zones.count() == 2 {
        let [low, high] = [0, 1].map(|i| zones.child(i).stored_number());
        // SAFETY: snprintf is given the size of this buffer.
        let text = unsafe {
            TextBuf::<512>::fill(|out| {
                let format = c"%g\xe2\x80\x93%g".as_ptr().cast_mut();
                snprintf(out, 512, format, low, high);
            })
        };
        r.set_text(c"zones", text.text());
    }
    for sun in species.field(c"sun").children() {
        let label = match sun.as_text().to_bytes() {
            b"full" => c"Full sun",
            b"part" => c"Part shade",
            _ => c"Shade",
        };
        append_unique(r, c"_sun", label, c", ");
    }
    let water = match species.text(c"water").to_bytes() {
        b"medium" => c"Medium",
        b"low" => c"Low",
        _ => c"High",
    };
    let needs = joined_text(512, &[r.view().text(c"_sun"), c" / ", water]);
    r.set_text(c"needs", &needs);
}

/// Plant groups in catalog order.
fn plant_rows(src: Source<'_>, limited: &mut bool) -> ScheduleTree {
    let mut tree = ScheduleTree::new(ARRAY);
    let mut rows = tree.edit();
    // SAFETY: the plan and catalog are live, and we own the new list.
    let (groups, catalog) = unsafe {
        let groups = plant_schedule(src.plan.raw(), null_mut(), false);
        (
            ScheduleTree::from_raw(groups),
            PlanItem::from_raw(src.lib.data),
        )
    };
    for it in catalog.item(c"items").items() {
        let species = it.item(c"plant");
        if species.is_null() {
            continue;
        }
        let groups = groups.item();
        for group in groups.children().filter(|g| g.is(c"id", it.id())) {
            if rows.view().count() >= ROW_LIMIT {
                *limited = true;
                return tree;
            }
            plant_row(src, &mut rows.append_object(), group, species);
        }
    }
    tree
}

fn cabinet_rows(src: Source<'_>) -> ScheduleTree {
    // SAFETY: the plan is live, and we own the new list.
    let mut tree = unsafe { ScheduleTree::from_raw(cabinet_schedule(src.plan.raw(), null_mut())) };
    let mut rows = tree.edit();
    for i in 0..rows.view().count() {
        let mut r = rows.at(i);
        let code = r.view().text(c"code").to_owned();
        r.set_text(c"label", &code);
    }
    tree
}

fn fixture_rows(src: Source<'_>) -> ScheduleTree {
    // SAFETY: the plan is live, and we own the new list.
    let mut tree = unsafe { ScheduleTree::from_raw(fixture_schedule(src.plan.raw(), null_mut())) };
    let mut rows = tree.edit();
    let objects = src.plan.field(c"objects");
    for i in 0..rows.view().count() {
        let mut r = rows.at(i);
        let o = objects.find_id(r.view().id());
        let item = text_or(o, c"label", r.view().text(c"name")).to_owned();
        let rank = match r.view().text(c"kind").to_bytes() {
            b"Appliance" => 0.0,
            b"Plumbing" => 1.0,
            _ => 2.0,
        };
        r.set_text(c"item", &item);
        r.set_number(c"_rank", rank);
        r.set_number(c"_order", f64::from(i));
    }
    rows.sort_rows(equipment_order);
    for i in 0..rows.view().count() {
        rows.at(i).set_number(c"no", f64::from(i + 1));
    }
    tree
}

/// Copy the count on each floor to its own field, named by the level ID.
fn spread_levels(tree: &mut ScheduleTree) {
    for i in 0..tree.item().count() {
        let counts: Vec<(CString, f64)> = tree
            .item()
            .child(i)
            .item(c"levels")
            .items()
            .map(|field| {
                let path = [c"level:", field.key().unwrap_or_default()];
                (joined_text(320, &path), field.stored_number())
            })
            .collect();
        let mut rows = tree.edit();
        let mut r = rows.at(i);
        for (path, n) in &counts {
            r.set_number(path, *n);
        }
    }
}

fn electrical_rows(src: Source<'_>) -> ScheduleTree {
    // SAFETY: the plan is live, and we own the new list.
    let mut tree =
        unsafe { ScheduleTree::from_raw(electrical_schedule(src.plan.raw(), null_mut())) };
    spread_levels(&mut tree);
    tree
}

/// Rooms, walls, furniture and notes, floor by floor.
fn level_rows(src: Source<'_>, key: &CStr, limited: &mut bool) -> ScheduleTree {
    let mut tree = ScheduleTree::new(ARRAY);
    if src.catalog.field(c"schedules").find_id(key).is_null() {
        return tree;
    }
    let notes = key == c"note-schedule";
    // SAFETY: the plan is live, and we own the new numbers.
    let numbers = unsafe {
        ScheduleTree::from_raw(if notes {
            note_numbers(src.plan.raw())
        } else {
            null_mut()
        })
    };
    let mut rows = tree.edit();
    let mut floors = 0;
    for l in src.plan.field(c"levels").children() {
        let floor = if l.is(c"kind", c"floor") {
            floors += 1;
            floors
        } else {
            0
        };
        let mut faces = src.faces(l);
        match key.to_bytes() {
            b"note-schedule" => {
                notes_for_level(src, l, &faces, &mut rows, numbers.item().view());
            }
            b"furniture-schedule" => furniture_rows(src, l, &faces, &mut rows),
            b"wall-schedule" => wall_rows(src, l, &faces, &mut rows),
            _ => room_rows(src, l, &mut faces, floor, &mut rows),
        }
        *limited |= faces.limited();
        if rows.view().count() >= ROW_LIMIT {
            *limited = true;
            break;
        }
    }
    if notes {
        rows.sort_rows(|a, b| number_sign(a.num(c"no") - b.num(c"no")));
    }
    tree
}

fn build_rows(src: Source<'_>, key: &CStr, sum: bool, limited: &mut bool) -> ScheduleTree {
    let mut tree = match key.to_bytes() {
        b"window-schedule" => opening_rows(src, true, sum, limited),
        b"door-schedule" => opening_rows(src, false, sum, limited),
        b"plants" => plant_rows(src, limited),
        b"framing" => frame_rows(src, limited),
        b"hvac-schedule" => equipment_rows(src, true, limited),
        b"plumbing-fixture-schedule" => equipment_rows(src, false, limited),
        b"cabinet-schedule" => cabinet_rows(src),
        b"fixtures" => fixture_rows(src),
        b"electrical-schedule" => electrical_rows(src),
        _ => level_rows(src, key, limited),
    };
    let mut rows = tree.edit();
    for i in (ROW_LIMIT..rows.view().count()).rev() {
        *limited = true;
        rows.remove(i);
    }
    tree
}

/// # Safety
/// `p` is a live plan, `key` is terminated text and `limited` is null or
/// writable. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn schedule_data(
    p: *mut Json,
    key: *mut i8,
    limited: *mut bool,
) -> *mut Json {
    let mut capped = false;
    let sum = sum_openings(PlanRef::from_raw(app().prefs.get()));
    let rows = build_rows(Source::new(p), borrowed(key), sum, &mut capped);
    if !limited.is_null() {
        limited.write(capped);
    }
    rows.into_raw()
}

#[cfg(test)]
pub(crate) fn test_tree(source: &str) -> ScheduleTree {
    // SAFETY: the parser only reads this text and returns an independent tree.
    let tree =
        unsafe { ScheduleTree::from_raw(parse(source.as_ptr().cast_mut().cast(), source.len())) };
    assert!(!tree.item().is_null(), "invalid test tree");
    tree
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(rows: &ScheduleTree) -> Vec<String> {
        rows.item()
            .children()
            .map(|r| r.id().to_str().unwrap().to_owned())
            .collect()
    }

    /// A source without a catalog, for rows that need no native lookups.
    fn bare(p: &ScheduleTree) -> Source<'_> {
        Source {
            lib: Library {
                data: null_mut(),
                models: null_mut(),
                bytes: 0,
                stock: null_mut(),
                stock_bytes: 0,
            },
            plan: p.item(),
            catalog: PlanItem::none().view(),
        }
    }

    #[test]
    fn joined_text_stops_where_a_c_buffer_would() {
        assert_eq!(joined_text(6, &[c"abc", c"def"]).as_c_str(), c"abcde");
        assert_eq!(joined_text(7, &[c"abc", c"def"]).as_c_str(), c"abcdef");
        assert_eq!(joined_text(1, &[c"abc"]).as_c_str(), c"");
        assert_eq!(joined_text(3, &[c"abc", c"def"]).as_c_str(), c"ab");
    }

    #[test]
    fn values_are_listed_once_and_stay_under_the_limit() {
        let mut row = ScheduleTree::new(OBJECT);
        let mut r = row.edit();
        for name in [c"Den", c"Den, Hall", c"", c"Den", c"Hall"] {
            append_unique(&mut r, c"room", name, c", ");
        }
        assert_eq!(r.view().text(c"room"), c"Den, Den, Hall, Hall");
        assert_eq!(r.view().field(c"_values_room").count(), 3);
        let long = CString::new("x".repeat(TEXT_LIMIT)).unwrap();
        append_unique(&mut r, c"room", &long, c", ");
        assert_eq!(r.view().text(c"room"), c"Den, Den, Hall, Hall");
        dash_if_missing(&mut r, c"room");
        dash_if_missing(&mut r, c"notes");
        assert_eq!(r.view().text(c"notes"), c"-");
        assert_eq!(r.view().text(c"room"), c"Den, Den, Hall, Hall");
    }

    #[test]
    fn room_labels_read_down_then_across() {
        let mut rooms = [v(50., 10.), v(0., 30.), v(20., 10.00005), v(f64::NAN, 10.)];
        assert_eq!(location_order(rooms[0], rooms[2]), Ordering::Greater);
        assert_eq!(location_order(rooms[0], rooms[1]), Ordering::Less);
        assert_eq!(location_order(rooms[0], rooms[3]), Ordering::Equal);
        crt_sort(&mut rooms[..3], |&a, &b| location_order(a, b));
        assert_eq!(rooms.map(|r| r.x)[..3], [20., 50., 0.]);
    }

    #[test]
    fn walls_sort_by_type_then_thickness_after_earlier_floors() {
        let mut rows = test_tree(
            r#"[{"id":"z","type":"Z"},
                {"id":"a","type":"stud","_thick":4,"_index":3},
                {"id":"b","type":"Brick","_thick":4,"_index":2},
                {"id":"c","type":"STUD","_thick":6,"_index":1},
                {"id":"d","type":"Stud","_thick":4,"_index":0}]"#,
        );
        sort_tail(&mut rows.edit(), 1, wall_order);
        number_rows(&mut rows.edit(), 1, 'W');
        assert_eq!(ids(&rows), ["z", "b", "c", "d", "a"]);
        assert!(rows.item().at(0).field(c"no").is_null());
        assert_eq!(rows.item().at(1).text(c"no"), c"W02");
        assert_eq!(rows.item().at(4).text(c"no"), c"W05");
        sort_tail(&mut rows.edit(), 5, wall_order);
        assert_eq!(ids(&rows), ["z", "b", "c", "d", "a"]);
    }

    #[test]
    fn equal_names_keep_the_windows_tie_order() {
        // The original sorter moves the largest name last, so ties reverse
        // only where its short selection pass swaps them.
        let names = [c"b", c"A", c"a", c"B", c"c"];
        let mut tagged: Vec<(usize, &CStr)> = names.into_iter().enumerate().collect();
        crt_sort(&mut tagged, |a, b| compare_names(a.1, b.1));
        let mut rows = ScheduleTree::new(ARRAY);
        for (i, name) in names.iter().enumerate() {
            let mut edit = rows.edit();
            let mut r = edit.append_object();
            r.set_text(c"name", name);
            r.set_number(c"i", i as f64);
        }
        sort_tail(&mut rows.edit(), 0, |a, b| {
            compare_names(a.text(c"name"), b.text(c"name"))
        });
        let order: Vec<usize> = rows
            .item()
            .children()
            .map(|r| r.num(c"i") as usize)
            .collect();
        assert_eq!(order, tagged.iter().map(|t| t.0).collect::<Vec<_>>());
    }

    #[test]
    fn openings_list_doors_first_then_the_widest() {
        let mut rows = test_tree(
            r#"[{"id":"a","_floor":1,"_door":true,"_width":90,"_index":1},
                {"id":"b","_floor":0,"_door":false,"_width":60,"_index":2},
                {"id":"c","_floor":0,"_door":true,"_width":30,"_index":3},
                {"id":"d","_floor":0,"_door":true,"_width":36,"_index":5},
                {"id":"e","_floor":0,"_door":true,"_width":36,"_index":4}]"#,
        );
        rows.edit().sort_rows(opening_order);
        assert_eq!(ids(&rows), ["e", "d", "c", "b", "a"]);
    }

    #[test]
    fn opening_marks_use_the_plan_prefix_and_start() {
        let p = test_tree(r#"{"settings":{"scheduleLabels":{"door":{"prefix":"DR","start":17}}}}"#);
        let mut rows = test_tree(r#"[{"room":"Den"},{}]"#);
        mark_openings(p.item().view(), false, &mut rows.edit());
        assert_eq!(rows.item().at(0).text(c"mark"), c"DR17");
        assert_eq!(rows.item().at(1).text(c"mark"), c"DR18");
        assert_eq!(rows.item().at(0).text(c"room"), c"Den");
        assert_eq!(rows.item().at(1).text(c"room"), c"-");
        mark_openings(p.item().view(), true, &mut rows.edit());
        assert_eq!(rows.item().at(0).text(c"mark"), c"W1");
    }

    #[test]
    fn identical_openings_match_on_every_listed_field() {
        let rows = test_tree(
            r#"[{"size":"3068","_width":36,"room":"Den","qty":2},
                {"size":"3068","_width":30},{"size":"3068"}]"#,
        );
        let new = test_tree(r#"{"size":"3068","_width":36}"#);
        let matches: Vec<bool> = rows
            .item()
            .children()
            .map(|old| same_opening(new.item().view(), old))
            .collect();
        assert_eq!(matches, [true, false, false]);
    }

    #[test]
    fn opening_labels_describe_units_and_handing() {
        let o = test_tree(r#"{"hingeAtB":true,"swingRight":true}"#);
        let left = test_tree(r#"{"hingeAtB":false,"swingRight":true}"#);
        let hinged = test_tree(r#"{"family":"hinged","pair":false,"rise":4,"arch":"round"}"#);
        let pair = test_tree(r#"{"family":"hinged","pair":true}"#);
        let spec = test_tree(r#"{"label":"Panel Door","panels":1}"#);
        let spec = spec.item().view();
        let name = |o: &ScheduleTree, r: &ScheduleTree| {
            single_name(o.item().view(), r.item().view(), spec)
        };
        assert_eq!(name(&o, &hinged).as_c_str(), c"Panel Door (round top)");
        assert_eq!(name(&o, &pair).as_c_str(), c"Double Panel Door");
        let part = test_tree(r#"{"partOf":"Bay"}"#);
        assert_eq!(name(&part, &pair).as_c_str(), c"Panel Door (Bay component)");
        let hand =
            |o: &ScheduleTree, r: &ScheduleTree| handing(o.item().view(), r.item().view(), spec);
        assert_eq!(hand(&o, &hinged), c"RH");
        assert_eq!(hand(&left, &hinged), c"LH");
        assert_eq!(hand(&o, &pair), c"Pair");
        assert_eq!(hand(&o, &spec_family("casement")), c"RH");
        assert_eq!(hand(&o, &spec_family("win-sliding")), c"XO");
        assert_eq!(hand(&o, &spec_family("other")), c"-");
        let units = [c"Fixed", c"Casement"];
        assert_eq!(
            mulled_name(units.into_iter()).as_c_str(),
            c"Mulled Unit (Fixed + Casement)"
        );
        let long = CString::new("x".repeat(1500)).unwrap();
        let clipped = mulled_name([c"Fixed", &long, &long].into_iter());
        assert_eq!(clipped.count_bytes(), 13 + 5 + 3 + 1500 + 1);
    }

    fn spec_family(family: &str) -> ScheduleTree {
        test_tree(&format!(r#"{{"family":"{family}"}}"#))
    }

    #[test]
    fn glass_lists_tint_and_lites() {
        let r = test_tree(r#"{"glass":"tinted","lites":"2x2"}"#);
        assert_eq!(
            glass_text(r.item().view(), true).as_c_str(),
            c"Tinted, 2x2 lites"
        );
        assert_eq!(glass_text(r.item().view(), false).as_c_str(), c"-");
        let r = test_tree(r#"{"lites":"none"}"#);
        assert_eq!(glass_text(r.item().view(), true).as_c_str(), c"Clear");
    }

    #[test]
    fn bay_units_leave_out_posts_and_narrow_sides() {
        let o = test_tree(r#"{"id":"w1","wallId":"a","height":48,"sill":24,"glass":"tinted"}"#);
        let details = test_tree(r#"{"glass":"clear","lites":"3x3"}"#);
        let points = [v(-40., 0.), v(-34., 0.), v(34., 0.), v(54., 0.), v(0., 0.)];
        let mut parts = ScheduleTree::new(ARRAY);
        bay_parts(
            o.item().view(),
            details.item().view(),
            c"Bay",
            &points,
            &[c"side", c"center", c"side"],
            &mut parts.edit(),
        );
        assert_eq!(ids(&parts), ["w1#1", "w1#2"]);
        let part = parts.item().at(0);
        assert_eq!(part.num(c"width"), 65.0);
        assert_eq!(part.text(c"glass"), c"tinted");
        assert_eq!(part.text(c"lites"), c"3x3");
        assert_eq!(part.text(c"style"), c"center");
        assert_eq!(part.point(c"b").x, 34.0);
        assert_eq!(parts.item().at(1).num(c"width"), 18.0);
    }

    #[test]
    fn cuts_group_by_floor_role_stock_and_length() {
        let cut = |floor, order, size, length| Cut {
            floor,
            order,
            role: c"stud",
            member: c"Stud",
            size,
            length,
        };
        let mut cuts = [
            cut(1, 0, c"2x4", 96.),
            cut(0, 1, c"2x6", 96.),
            cut(0, 1, c"2x4", 92.625),
            cut(0, 0, c"2x8", 10.),
            cut(0, 1, c"2x4", 92.625),
            cut(0, 1, c"2x4", 12.),
        ];
        crt_sort(&mut cuts, cut_order);
        let mut rest = &cuts[..];
        let mut groups = Vec::new();
        while let Some((c, n)) = take_cuts(&mut rest) {
            groups.push((c.floor, c.size.to_str().unwrap(), c.length, n));
        }
        assert_eq!(
            groups,
            [
                (0, "2x8", 10., 1),
                (0, "2x4", 12., 1),
                (0, "2x4", 92.625, 2),
                (0, "2x6", 96., 1),
                (1, "2x4", 96., 1),
            ]
        );
    }

    #[test]
    fn capacities_prefer_the_object_and_group_thousands() {
        let o = test_tree(r#"{"props":{"btu":36000,"fuel":"gas","cfm":"bad"}}"#);
        let it = test_tree(r#"{"defaultProps":{"gallons":40,"btu":1,"tons":2.5,"cfm":5}}"#);
        let mut row = ScheduleTree::new(OBJECT);
        add_capacity(&mut row.edit(), o.item().view(), it.item().view());
        assert_eq!(
            row.item().text(c"rating"),
            c"40 gal, Gas, 36,000 BTU/h, 2.5 ton"
        );
        let text = |source: &str| {
            let fields = test_tree(source);
            rating_text(c"btu", c" BTU/h", fields.item().view())
        };
        assert_eq!(
            text(r#"{"btu":1234567}"#).unwrap().as_c_str(),
            c"1,234,567 BTU/h"
        );
        assert_eq!(text(r#"{"btu":999}"#).unwrap().as_c_str(), c"999 BTU/h");
        assert_eq!(text(r#"{"btu":"999"}"#), None);
        let mut empty = ScheduleTree::new(OBJECT);
        add_capacity(&mut empty.edit(), it.item().view(), o.item().view());
        assert_eq!(empty.item().text(c"rating"), c"-");
    }

    #[test]
    fn repeated_equipment_shares_a_row_and_totals_its_length() {
        let mut rows = ScheduleTree::new(ARRAY);
        for source in [
            r#"{"_level":0,"_catalog":"duct","size":"8","_length":10}"#,
            r#"{"_level":1,"_catalog":"duct","size":"8","_length":10}"#,
            r#"{"_level":0,"_catalog":"duct","size":"8","_length":5}"#,
        ] {
            add_equipment(&mut rows.edit(), test_tree(source));
        }
        let view = rows.item();
        assert_eq!(view.count(), 2);
        assert_eq!(
            (view.at(0).num(c"qty"), view.at(0).num(c"_length")),
            (2., 15.)
        );
        assert_eq!(
            (view.at(1).num(c"qty"), view.at(1).num(c"_order")),
            (1., 1.)
        );
    }

    #[test]
    fn equipment_is_numbered_by_group_in_schedule_order() {
        let p = test_tree("{}");
        let mut rows = test_tree(
            r#"[{"id":"grille","_rank":3},{"id":"b","_rank":0,"name":"b","_order":1},
                {"id":"register","_rank":2},{"id":"a","_rank":0,"name":"A","_order":2},
                {"id":"b0","_rank":0,"name":"B","_order":0}]"#,
        );
        rows.edit().sort_rows(equipment_order);
        assert_eq!(ids(&rows), ["a", "b0", "b", "register", "grille"]);
        mark_equipment(bare(&p), true, &mut rows.edit());
        let marks: Vec<_> = rows
            .item()
            .children()
            .map(|r| r.text(c"mark").to_owned())
            .collect();
        assert_eq!(
            marks,
            [c"M1", c"M2", c"M3", c"G1", c"G2"].map(CStr::to_owned)
        );
    }

    #[test]
    fn device_counts_become_one_field_per_floor() {
        let mut rows = test_tree(r#"[{"levels":{"up":2,"down":1}},{}]"#);
        spread_levels(&mut rows);
        assert_eq!(rows.item().at(0).num(c"level:up"), 2.0);
        assert_eq!(rows.item().at(0).num(c"level:down"), 1.0);
        assert_eq!(rows.item().at(1).count(), 0);
    }

    #[test]
    fn categories_and_preferences_have_the_original_fallbacks() {
        assert_eq!(subcategory(c"Furniture/Seating/Low"), c"Seating/Low");
        assert_eq!(subcategory(c"Furniture"), c"Furniture");
        assert_eq!(subcategory(c"Decor/"), c"");
        let sum = |source: &str| sum_openings(test_tree(source).item().view());
        assert!(sum("{}"));
        assert!(!sum(r#"{"doorWindowLibrary.sumSimilar":false}"#));
        assert!(sum(
            r#"{"doorWindowLibrary.sumSimilar":false,"doorWindowLibrary":{"sumSimilar":true}}"#
        ));
    }
}
