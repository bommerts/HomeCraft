use crate::*;
use std::{
    cell::Cell,
    cmp::Ordering,
    ffi::{CStr, CString},
    rc::Rc,
};

/// Borrow a native array. Null and empty arrays become empty slices.
///
/// # Safety
/// The array must hold `n` initialized values that stay live and unchanged
/// for as long as the slice is used.
unsafe fn elements<'a, T>(p: *const T, n: i32) -> &'a [T] {
    match usize::try_from(n) {
        Ok(n) if n > 0 && !p.is_null() => std::slice::from_raw_parts(p, n),
        _ => &[],
    }
}

/// The rooms and boundary stretches of one detection pass. Wall and tag
/// pointers only identify plan nodes and are never read through this view.
#[derive(Clone, Copy)]
pub(crate) struct FaceView<'a> {
    detected: Option<&'a DetectedFaces>,
    rooms: &'a [Room],
    edges: &'a [Stretch],
}

impl<'a> FaceView<'a> {
    /// # Safety
    /// The graph must be null or come from detect. Its arrays, including the
    /// arrays of every room, must stay live and unchanged while in use.
    pub(crate) unsafe fn from_raw(f: *const Faces) -> Self {
        if f.is_null() {
            return Self {
                detected: None,
                rooms: &[],
                edges: &[],
            };
        }
        Self {
            detected: None,
            rooms: elements((*f).room, (*f).n),
            edges: elements((*f).edge, (*f).edges),
        }
    }

    pub(crate) fn detected(f: &'a DetectedFaces) -> Self {
        Self {
            detected: Some(f),
            rooms: f.rooms(),
            edges: f.edges(),
        }
    }

    pub(crate) fn rooms(self) -> &'a [Room] {
        self.rooms
    }

    pub(crate) fn room(self, index: i32) -> Option<&'a Room> {
        self.rooms.get(usize::try_from(index).ok()?)
    }

    pub(crate) fn corners(self, index: i32) -> &'a [V] {
        if let Some(graph) = self.detected {
            return graph.corners(index as usize);
        }
        // SAFETY: the constructors promise the arrays of every room.
        self.room(index)
            .map_or(&[], |r| unsafe { elements(r.p, r.n) })
    }

    pub(crate) fn edges(self) -> &'a [Stretch] {
        self.edges
    }

    /// Resolve both stored tags and uncommitted automatic room selections.
    /// An external identity is only compared to members of the live stores.
    pub(crate) fn selection_index(self, temporary: PlanRef, identity: *mut Json, cursor: V) -> i32 {
        if identity.is_null() {
            return self.room_at(cursor);
        }
        let reference = temporary.field(c"roomTags").resolve_child(identity);
        if !reference.is_null() {
            return self.room_at(reference.point(c"at"));
        }
        self.rooms
            .iter()
            .position(|r| r.tag == identity)
            .map_or(-1, |i| i as i32)
    }

    pub(crate) fn room_at(self, point: V) -> i32 {
        let rings = self
            .rooms
            .iter()
            .enumerate()
            .map(|(i, r)| (r.bounds, r.area, self.corners(i as i32)));
        geometry::smallest_ring(rings, point)
    }

    /// Edge k is stretch k/2, reversed when odd.
    pub(crate) fn boundary_edges(self, index: i32) -> &'a [i32] {
        if let Some(graph) = self.detected {
            return graph.boundary(index as usize);
        }
        // SAFETY: as above, with one edge per corner.
        self.room(index)
            .map_or(&[], |r| unsafe { elements(r.edges, r.n) })
    }

    /// Keep the room's winding. Reject a negative edge before dividing,
    /// since -1 divided by 2 would otherwise select stretch zero.
    pub(crate) fn directed(self, key: i32) -> Option<(&'a Stretch, V, V)> {
        let key = usize::try_from(key).ok()?;
        let edge = self.edges.get(key / 2)?;
        Some(if key & 1 == 0 {
            (edge, edge.a, edge.b)
        } else {
            (edge, edge.b, edge.a)
        })
    }

    fn stretches(self, boundary: &'a [i32]) -> impl Iterator<Item = &'a Stretch> {
        boundary
            .iter()
            .filter_map(move |&k| self.edges.get(usize::try_from(k).ok()? / 2))
    }

    pub(crate) fn boundary(self, index: i32) -> impl Iterator<Item = &'a Stretch> {
        self.stretches(self.boundary_edges(index))
    }
}

fn native(s: &CStr) -> *mut i8 {
    s.as_ptr().cast_mut()
}

/// Own the text in a native buffer, up to its terminator.
fn buffer_text(text: &[i8]) -> CString {
    let bytes: Vec<u8> = text
        .iter()
        .map(|&c| c as u8)
        .take_while(|&c| c != 0)
        .collect();
    CString::new(bytes).unwrap_or_default()
}

/// Join text that has to fit a native buffer of `size` bytes.
fn joined(parts: &[&CStr], size: usize) -> CString {
    let mut bytes: Vec<u8> = parts
        .iter()
        .flat_map(|s| s.to_bytes().iter().copied())
        .collect();
    bytes.truncate(size.saturating_sub(1));
    CString::new(bytes).unwrap_or_default()
}

/// The name of one painted surface, or None when it is too long to store.
fn material_key(owner: &CStr, slot: &CStr) -> Option<CString> {
    let length = owner.count_bytes() + 1 + slot.count_bytes();
    (length < 768).then(|| joined(&[owner, c":", slot], 768))
}

fn set_material(materials: &mut PlanEdit<'_>, key: &CStr, material: &CStr) {
    if material.is_empty() {
        materials.unset(key);
    } else {
        materials.set_text(key, material);
    }
}

fn area_label(area: f64, u: i32) -> CString {
    CString::new(area_text(area, u >= MM).as_bytes()).unwrap_or_default()
}

pub(crate) fn size_label(size: V, u: i32) -> CString {
    let (x, y) = (size.x, size.y);
    let mut text = match u {
        FEET => {
            let (w, h) = (x.round(), y.round());
            format!(
                "{:.0}'-{:.0}\" x {:.0}'-{:.0}\"",
                (w / 12.).floor(),
                w % 12.,
                (h / 12.).floor(),
                h % 12.
            )
        }
        INCHES => format!("{:.0}\" x {:.0}\"", x.round(), y.round()),
        METERS => format!("{:.2} x {:.2} m", x * 0.0254, y * 0.0254),
        _ => {
            let (scale, suffix) = if u == MM { (25.4, "mm") } else { (2.54, "cm") };
            format!(
                "{:.0} x {:.0} {suffix}",
                (x * scale).round(),
                (y * scale).round()
            )
        }
    };
    text.truncate(159);
    CString::new(text).unwrap_or_default()
}

fn wide_label<const N: usize>(s: &CStr) -> [u16; N] {
    let mut out = [0; N];
    write_wide(&mut out, s);
    out
}

/// The order of _stricmp in the C locale, which the editor never changes.
fn compare_labels(a: &CStr, b: &CStr) -> Ordering {
    a.to_bytes()
        .to_ascii_lowercase()
        .cmp(&b.to_bytes().to_ascii_lowercase())
}

/// The size of a room along its longest wall.
pub(crate) fn ring_dimensions(ring: &[V]) -> V {
    let mut u = v(1.0, 0.0);
    let mut longest = 0.0;
    for (i, &p) in ring.iter().enumerate() {
        let e = sub(ring[(i + 1) % ring.len()], p);
        if length(e) > longest + 1e-6 {
            longest = length(e);
            u = unit(e);
        }
    }
    if fabs(u.x) < fabs(u.y) - 1e-9 {
        u = perp(u);
    }
    let mut b = Bounds::default();
    for &p in ring {
        grow(&mut b, v(dot(p, u), dot(p, perp(u))));
    }
    sub(b.hi, b.lo)
}

pub(crate) fn ring_bounds(ring: &[V]) -> Bounds {
    let mut b = Bounds::default();
    for &p in ring {
        grow(&mut b, p);
    }
    b
}

fn ring_perimeter(ring: &[V]) -> f64 {
    let mut total = 0.0;
    for (i, &p) in ring.iter().enumerate() {
        total += dist(p, ring[(i + 1) % ring.len()]);
    }
    total
}

/// # Safety
/// A detected room owns one initialized point per corner for this borrow.
pub(crate) unsafe fn room_corners(room: &Room) -> &[V] {
    unsafe { elements(room.p, room.n) }
}

#[no_mangle]
pub unsafe extern "C" fn room_dimensions(room: *mut Room) -> V {
    ring_dimensions(elements((*room).p, (*room).n))
}

#[no_mangle]
pub unsafe extern "C" fn room_bounds(r: *mut Room) -> Bounds {
    ring_bounds(elements((*r).p, (*r).n))
}

/// The room types of the library, with the changes stored in one plan.
#[derive(Clone, Copy)]
pub(crate) struct RoomProfiles<'a> {
    types: PlanRef<'a>,
    /// Functions fall back to the loaded library when none is given.
    functions: PlanRef<'a>,
    edits: PlanRef<'a>,
}

impl<'a> RoomProfiles<'a> {
    /// # Safety
    /// The library and plan must be null or live and unchanged while the
    /// profiles, or any text read from them, are in use.
    unsafe fn from_raw(lib: Library, p: *mut Json) -> Self {
        // SAFETY: both trees belong to the active scene for this borrow.
        let (library, plan) = unsafe { (PlanRef::from_raw(lib.data), PlanRef::from_raw(p)) };
        let functions = if library.is_null() {
            unsafe { PlanRef::from_raw(scene_library().data) }
        } else {
            library
        };
        Self::new(library, functions, plan)
    }

    pub(crate) fn new(library: PlanRef<'a>, functions: PlanRef<'a>, plan: PlanRef<'a>) -> Self {
        Self {
            types: library.field(c"rooms"),
            functions: functions.field(c"rooms"),
            edits: plan.field(c"roomTypeEdits"),
        }
    }

    fn find(self, types: PlanRef<'a>, key: &CStr) -> PlanRef<'a> {
        let base = types.find_id(if key.is_empty() { c"unspecified" } else { key });
        let from = self.edits.field(key).text(c"from");
        if !base.is_null() || from.is_empty() {
            return base;
        }
        types.find_id(from)
    }

    fn function(self, tag: PlanRef<'a>) -> &'a CStr {
        let key = match tag.text(c"type") {
            s if s.is_empty() => c"unspecified",
            s => s,
        };
        let mut name = self.edits.field(key).text(c"fn");
        if name.is_empty() {
            name = self.find(self.functions, key).text(c"fn");
        }
        if name.is_empty()
            && choice_listed(
                c"garage|deck|porch|court|attic|slab|open-below|balcony",
                key,
            )
        {
            name = key;
        }
        if name.is_empty() {
            c"interior"
        } else {
            name
        }
    }

    pub(crate) fn kind(self, tag: PlanRef<'a>) -> &'a CStr {
        let name = self.function(tag);
        if choice_listed(c"deck|court|balcony", name) {
            c"exterior"
        } else {
            name
        }
    }

    fn type_name(self, key: &CStr) -> &'a CStr {
        let label = self.edits.field(key).text(c"label");
        if !label.is_empty() {
            return label;
        }
        match self.find(self.types, key).text(c"label") {
            s if s.is_empty() => c"Room",
            s => s,
        }
    }

    pub(crate) fn room_name(self, tag: PlanRef<'a>) -> &'a CStr {
        let name = tag.text(c"name");
        if !name.is_empty() {
            return name;
        }
        let key = tag.text(c"type");
        if key.is_empty() || key == c"unspecified" {
            c"Room"
        } else {
            self.type_name(key)
        }
    }

    /// Whether a room counts as living area, or as conditioned space.
    fn counts(self, tag: PlanRef<'a>, conditioned: bool) -> bool {
        let key = tag.text(c"type");
        let (field, own) = if conditioned {
            (c"conditioned", c"conditioned")
        } else {
            (c"living", c"livingArea")
        };
        let edit = self.edits.field(key);
        let kind = self.kind(tag);
        let mut value = kind == c"interior" || (conditioned && kind == c"open-below");
        if edit.field(c"fn").is_null() {
            value = self.find(self.types, key).option(field, value);
        }
        tag.option(own, edit.option(field, value))
    }
}

pub(crate) fn room_use<'a>(library: PlanRef<'a>, plan: PlanRef<'a>, tag: PlanRef<'a>) -> &'a CStr {
    RoomProfiles::new(library, library, plan).function(tag)
}

#[no_mangle]
pub unsafe extern "C" fn room_function(lib: Library, p: *mut Json, tag: *mut Json) -> *mut i8 {
    native(RoomProfiles::from_raw(lib, p).function(PlanRef::from_raw(tag)))
}

#[no_mangle]
pub unsafe extern "C" fn room_kind(lib: Library, p: *mut Json, tag: *mut Json) -> *mut i8 {
    native(RoomProfiles::from_raw(lib, p).kind(PlanRef::from_raw(tag)))
}

#[no_mangle]
pub unsafe extern "C" fn room_name(lib: Library, p: *mut Json, tag: *mut Json) -> *mut i8 {
    native(RoomProfiles::from_raw(lib, p).room_name(PlanRef::from_raw(tag)))
}

#[no_mangle]
pub unsafe extern "C" fn room_counts(
    lib: Library,
    p: *mut Json,
    tag: *mut Json,
    conditioned: bool,
) -> bool {
    RoomProfiles::from_raw(lib, p).counts(PlanRef::from_raw(tag), conditioned)
}

/// # Safety
/// Supply at least 160 writable bytes for the terminated measurement.
#[no_mangle]
pub unsafe extern "C" fn format_room_size(out: *mut i8, size: V, u: i32) {
    if out.is_null() {
        return;
    }
    let label = size_label(size, u);
    let bytes = label.as_bytes_with_nul();
    // SAFETY: size_label returns at most 159 bytes plus the terminator.
    unsafe {
        out.copy_from_nonoverlapping(bytes.as_ptr().cast(), bytes.len());
    }
}

fn part_shown(
    options: PlanRef<'_>,
    type_: PlanRef<'_>,
    defaults: PlanRef<'_>,
    part: &CStr,
) -> bool {
    let standard = defaults.option(part, true);
    options.option(part, type_.field(c"labelParts").option(part, standard))
}

/// Terminate each line of a caption in place. Returns where the first ten
/// lines with visible text start, and how many there are.
fn split_caption(text: &mut [i8]) -> ([usize; 10], usize) {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    let is = |c: i8, set: &[u8]| set.contains(&(c as u8));
    let mut starts = [0; 10];
    let mut n = 0;
    let mut start = 0;
    for i in 0..=end {
        if i < end && !is(text[i], b"\r\n") {
            continue;
        }
        if n < starts.len() && text[start..i].iter().any(|&c| !is(c, b" \t")) {
            starts[n] = start;
            n += 1;
        }
        if i < end {
            text[i] = 0;
        }
        start = i + 1;
    }
    (starts, n)
}

// Only the C result contains pointers into itself. An editor caption
// stores offsets and optional owned text. It can move freely between layout,
// clipping and rasterization, and a line cannot outlive the caption.
pub(crate) struct CaptionText {
    name: [i8; 1024],
    offsets: [usize; 10],
    names: usize,
    measure: Option<CString>,
    area: Option<CString>,
    pub(crate) anchor: V,
    pub(crate) height: f64,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) enum CaptionPart {
    Name,
    Dimensions,
    Area,
}

#[derive(Copy, Clone)]
pub(crate) struct CaptionLine<'a> {
    pub(crate) part: CaptionPart,
    pub(crate) text: &'a CStr,
}

impl CaptionText {
    fn empty() -> Self {
        Self {
            name: [0; 1024],
            offsets: [0; 10],
            names: 0,
            measure: None,
            area: None,
            anchor: V::default(),
            height: 0.,
        }
    }

    fn set_name(&mut self, label: &CStr, upper: bool) {
        copy_label(&mut self.name, label);
        if upper {
            let mut unicode: [u16; 1024] = wide_label(fixed_cstr(&self.name));
            let n = unicode.iter().position(|&c| c == 0).unwrap_or(0);
            upper_wide(&mut unicode[..n]);
            // SAFETY: the source remains terminated and the output
            // length is the capacity of this room's name buffer.
            unsafe {
                WideCharToMultiByte(
                    65001,
                    0,
                    unicode.as_mut_ptr(),
                    -1,
                    self.name.as_mut_ptr(),
                    self.name.len() as i32,
                    null_mut(),
                    null_mut(),
                );
            }
            self.name[1023] = 0;
        }
        (self.offsets, self.names) = split_caption(&mut self.name);
    }

    pub(crate) fn has_name(&self) -> bool {
        self.names != 0
    }

    pub(crate) fn has_label(&self) -> bool {
        self.name[0] != 0 || self.area.as_ref().is_some_and(|text| !text.is_empty())
    }

    pub(crate) fn has_dimensions(&self) -> bool {
        self.measure.as_ref().is_some_and(|text| !text.is_empty())
    }

    pub(crate) fn lines(&self) -> impl Iterator<Item = CaptionLine<'_>> {
        self.offsets[..self.names]
            .iter()
            .map(|&i| CaptionLine {
                part: CaptionPart::Name,
                text: fixed_cstr(&self.name[i..]),
            })
            .chain(self.measure.as_deref().map(|text| CaptionLine {
                part: CaptionPart::Dimensions,
                text,
            }))
            .chain(self.area.as_deref().map(|text| CaptionLine {
                part: CaptionPart::Area,
                text,
            }))
    }

    fn write_native(&self, out: &mut RoomCaption) {
        *out = RoomCaption {
            name: self.name,
            anchor: self.anchor,
            height: self.height,
            names: self.names as i32,
            ..Default::default()
        };
        let name = out.name.as_mut_ptr();
        let mut n = 0;
        for &start in &self.offsets[..self.names] {
            out.lines[n] = name.wrapping_add(start);
            n += 1;
        }
        if let Some(measure) = &self.measure {
            copy_label(&mut out.measure, measure);
            out.lines[n] = out.measure.as_mut_ptr();
            n += 1;
        }
        if let Some(area) = &self.area {
            copy_label(&mut out.area, area);
            out.lines[n] = out.area.as_mut_ptr();
            n += 1;
        }
        out.n = n as i32;
    }
}

struct CaptionSource<'a> {
    tag: PlanRef<'a>,
    profiles: RoomProfiles<'a>,
    defaults: PlanRef<'a>,
    labels: bool,
    dimensions: bool,
    units: i32,
}

impl CaptionSource<'_> {
    fn build(&self, r: &Room, corners: &[V]) -> CaptionText {
        let room = self.tag;
        let spec = room.field(c"labelSpec");
        let options = room.field(c"labelOptions");
        let type_ = self.profiles.edits.field(room.text(c"type"));
        let defaults = self.defaults;
        let mut out = CaptionText::empty();
        if !options.option(c"show", true) || (!self.labels && !self.dimensions) {
            return out;
        }
        let unnamed = (room.text(c"type").is_empty() || room.is(c"type", c"unspecified"))
            && room.text(c"name").is_empty();
        let custom = spec.text(c"text");
        let blank = custom
            .to_bytes()
            .iter()
            .take_while(|c| b" \t\r\n".contains(c))
            .count();
        let custom = &custom[blank..];
        if unnamed && custom.is_empty() && !defaults.is(c"unspecified", c"size") {
            return out;
        }
        out.anchor = spec.xy();
        if !spec.flag(c"absolute") || spec.field(c"x").is_null() || spec.field(c"y").is_null() {
            out.anchor = add(r.label, out.anchor);
        }
        out.height = clamp(
            spec.number(c"size", defaults.number(c"size", 9.0)),
            0.1,
            120.0,
        );
        let shown = |part: &CStr| part_shown(options, type_, defaults, part);
        if self.labels && (!custom.is_empty() || (!unnamed && shown(c"name"))) {
            if custom.is_empty() {
                out.set_name(self.profiles.room_name(room), defaults.flag(c"uppercase"));
            } else {
                out.set_name(custom, false);
            }
        }
        if self.dimensions && shown(c"dims") {
            out.measure = Some(size_label(ring_dimensions(corners), self.units));
        }
        if self.labels && shown(c"area") {
            let area = if defaults.is(c"areaKind", c"standard") {
                r.standard_area
            } else {
                r.area
            };
            out.area = Some(area_label(area, self.units));
        }
        out
    }
}

pub(crate) fn room_caption_text(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    tag: PlanRef<'_>,
    room: &Room,
    corners: &[V],
    three: bool,
) -> CaptionText {
    CaptionSource {
        tag,
        profiles: RoomProfiles::new(lib, lib, drawing),
        defaults: drawing.settings().field(c"roomLabels"),
        labels: three || item_visible(drawing, c"roomTags", tag, c"room-labels", false),
        dimensions: three || item_visible(drawing, c"roomTags", tag, c"room-dims", false),
        units: plan_units(drawing),
    }
    .build(room, corners)
}

/// # Safety
/// The supplied room tag, active library and plan remain readable during
/// this calculation. The result borrows none of those trees.
pub(crate) unsafe fn caption_text(r: &Room, corners: &[V], three: bool) -> CaptionText {
    unsafe {
        room_caption_text(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(r.tag),
            r,
            corners,
            three,
        )
    }
}

/// # Safety
/// Supply a detected room with live corners and tag and a separate writable
/// output. Its line pointers are valid only at the original output address.
#[no_mangle]
pub unsafe extern "C" fn room_caption_lines(r: *mut Room, three: bool, out: *mut RoomCaption) {
    if out.is_null() {
        return;
    }
    // SAFETY: initialize native storage before borrowing it. Only the ABI
    // result contains pointers and those refer to its final location.
    unsafe {
        out.write(RoomCaption::default());
        if let Some(room) = r.as_ref() {
            caption_text(room, room_corners(room), three).write_native(&mut *out);
        }
    }
}

fn compare_types(x: PlanRef<'_>, y: PlanRef<'_>) -> Ordering {
    let d = x.number(c"order", 500.0) - y.number(c"order", 500.0);
    if d < 0.0 {
        Ordering::Less
    } else if d > 0.0 {
        Ordering::Greater
    } else {
        compare_labels(x.text(c"label"), y.text(c"label"))
    }
}

fn resolved_type(rows: &mut PlanEdit, key: &CStr, base: PlanRef, changes: PlanRef, custom: bool) {
    if changes.flag(c"deleted") {
        return;
    }
    let mut row = base.duplicate().unwrap_or_else(json::Owned::empty_object);
    let mut r = row.edit();
    if custom {
        r.set_flag(c"builtin", false);
        r.set_flag(c"custom", true);
        r.set_number(c"order", 500.0);
    }
    r.merge_from(changes);
    r.set_text(c"id", key);
    if r.view().text(c"label").is_empty() {
        r.set_text(c"label", key);
    }
    if r.view().text(c"fn").is_empty() {
        r.set_text(c"fn", c"interior");
    }
    let function = r.view().text(c"fn").to_owned();
    r.set_text(
        c"kind",
        if choice_listed(c"deck|court|balcony", &function) {
            c"exterior"
        } else {
            &function
        },
    );
    let interior = function.as_c_str() == c"interior";
    if changes.field(c"living").is_null() {
        r.set_flag(c"living", interior);
    }
    if changes.field(c"conditioned").is_null() {
        r.set_flag(
            c"conditioned",
            interior || function.as_c_str() == c"open-below",
        );
    }
    rows.append_owned(row);
}

pub(crate) fn available_room_types(library: PlanRef, drawing: PlanRef) -> json::Owned {
    let mut result = json::Owned::empty_array();
    let mut rows = result.edit();
    let profiles = RoomProfiles::new(library, library, drawing);
    for base in profiles.types.children() {
        resolved_type(
            &mut rows,
            base.id(),
            base,
            profiles.edits.field(base.id()),
            false,
        );
    }
    for item in profiles
        .edits
        .children()
        .filter(|item| item.kind() == OBJECT)
    {
        let Some(key) = item.key() else {
            continue;
        };
        if profiles.types.find_id(key).is_null() {
            resolved_type(
                &mut rows,
                key,
                profiles.find(profiles.types, key),
                item,
                true,
            );
        }
    }
    rows.sort_rows(compare_types);
    result
}

/// # Safety
/// The scene library and model must be readable until the list is copied.
unsafe fn plan_room_types(p: *mut Json) -> *mut Json {
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    available_room_types(library, drawing).into_raw()
}

/// # Safety
/// Called with a live editor drawing and library. C owns the returned list.
#[no_mangle]
pub unsafe extern "C" fn room_types() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    unsafe { plan_room_types(plan()) }
}

fn reset_type_moldings(tag: &mut PlanEdit<'_>) {
    tag.unset(c"moldingList");
    tag.unset(c"moldings");
}

impl<'a> RoomProfiles<'a> {
    fn with_edits(library: PlanRef<'a>, edits: PlanRef<'a>) -> Self {
        let types = library.field(c"rooms");
        Self {
            types,
            functions: types,
            edits,
        }
    }

    /// Apply a new default only where the previous one has not been
    /// overridden. Read the old assignments before writing the new ones.
    fn sync_type(self, room: &mut PlanEdit, mut materials: PlanEdit, key: &CStr) {
        let base = self.find(self.types, key);
        let edit = self.edits.field(key);
        let unspecified = key == c"unspecified";
        if base.is_null() && edit.is_null() && !unspecified {
            return;
        }
        let prior = room.view().field(c"typeApplied");
        let same = prior.is(c"type", key);
        if (prior.is_null() && unspecified) || (same && base.flag(c"foreign")) {
            return;
        }
        let before = !prior.is_null();
        let mut next = if same {
            prior.duplicate().unwrap_or_else(json::Owned::empty_object)
        } else {
            json::Owned::empty_object()
        };
        if !same {
            next.edit().set_text(c"type", key);
        }
        let mut changed = !same;
        for slot in [c"floor", c"ceiling"] {
            let Some(name) = material_key(room.view().id(), slot) else {
                continue;
            };
            let current = materials.view().text(&name);
            let previous = prior.text(slot);
            if (same || materials.view().has(&name)) && current != previous {
                continue;
            }
            let want = if edit.has(slot) {
                edit.text(slot)
            } else if base.flag(c"foreign") && !unspecified {
                current
            } else {
                base.text(slot)
            };
            if same && previous == want {
                continue;
            }
            let update = want.is_empty() || current != want;
            let want = want.to_owned();
            if update {
                set_material(&mut materials, &name, &want);
            }
            set_material(&mut next.edit(), slot, &want);
            changed = true;
        }
        if !same && before {
            reset_type_moldings(room);
        }
        if changed {
            if same {
                room.field(c"typeApplied").replace_contents(next);
            } else {
                room.replace(c"typeApplied", next);
            }
        }
    }

    fn assign(self, mut room: PlanEdit, materials: PlanEdit, key: &CStr) {
        if room.view().is_null() || key.is_empty() {
            return;
        }
        let standard = self.type_name(room.view().text(c"type"));
        if room.view().text(c"name").is_empty()
            || room.view().is(c"name", c"Room")
            || room.view().is(c"name", standard)
        {
            room.unset(c"name");
        }
        if !room.view().is(c"type", key) {
            reset_type_moldings(&mut room);
        }
        room.set_text(c"type", key);
        self.sync_type(&mut room, materials, key);
        if key != c"unspecified" {
            let mut options = room.field(c"labelOptions");
            if !options.view().option(c"show", true) {
                options.unset(c"show");
            }
            if options.view().count() == 0 {
                room.unset(c"labelOptions");
            }
        }
    }
}

/// # Safety
/// The caller lends a writable room tag, separate from the plan's
/// materials and type definitions. A terminated key may be inside the tag.
#[no_mangle]
pub unsafe extern "C" fn assign_room_type(tag: *mut Json, key: *mut i8) {
    if !editor_available() || tag.is_null() || key.is_null() {
        return;
    }
    // SAFETY: copy the key before any edits, then take disjoint views
    // of the room, material map and type definitions.
    let key = unsafe { CStr::from_ptr(key) }.to_owned();
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    let profiles = RoomProfiles::new(library, library, drawing);
    let materials = drawing.field(c"materials").as_ptr().cast_mut();
    let (room, materials) = unsafe { (PlanEdit::from_raw(tag), PlanEdit::from_raw(materials)) };
    profiles.assign(room, materials, &key);
}

/// Change the type of a saved room with the same defaults as the editor.
pub(crate) fn set_room_type(library: PlanRef, mut drawing: PlanEdit, index: i32, key: &CStr) {
    drawing.default_object(c"materials");
    let Some([mut tags, materials, edits]) =
        drawing.split_fields([c"roomTags", c"materials", c"roomTypeEdits"])
    else {
        return;
    };
    RoomProfiles::with_edits(library, edits.view()).assign(tags.at(index), materials, key);
}

fn numeric_room_option(o: &mut PlanEdit<'_>, key: &CStr, lo: f64, hi: f64) {
    if o.view().field(key).is_null() {
        return;
    }
    // A value of the wrong kind reads as NaN.
    let x = o.view().number(key, f64::NAN);
    if !x.is_finite() {
        o.unset(key);
    } else if x < lo || x > hi {
        o.set_number(key, clamp(x, lo, hi));
    }
}

/// Remove fields that hold a different kind of value.
fn keep_kind(o: &mut PlanEdit<'_>, kind: i32, fields: &[&CStr]) {
    for &key in fields {
        let x = o.view().field(key);
        if !x.is_null() && x.kind() != kind {
            o.unset(key);
        }
    }
}

fn clean_room_options(tag: &mut PlanEdit<'_>) {
    keep_kind(
        tag,
        OBJECT,
        &[
            c"structure",
            c"ceiling",
            c"labelOptions",
            c"labelSpec",
            c"typeApplied",
        ],
    );
    if !tag.view().field(c"floorOffset").is_null() {
        if tag.view().field(c"floorOffset").kind() == NUMBER {
            let offset = tag.view().num(c"floorOffset");
            tag.default_object(c"structure");
            tag.field(c"structure").set_number(c"floorOffset", offset);
        }
        tag.unset(c"floorOffset");
    }
    let mut s = tag.field(c"structure");
    numeric_room_option(&mut s, c"floorOffset", -120.0, 120.0);
    numeric_room_option(&mut s, c"floorFinish", 0.0, 12.0);
    if fabs(s.view().num(c"floorOffset")) < 1e-6 {
        s.unset(c"floorOffset");
    }
    if s.view().count() == 0 {
        tag.unset(c"structure");
    }
    keep_kind(tag, J_BOOL, &[c"roofOver", c"conditioned", c"livingArea"]);
    let mut options = tag.field(c"labelOptions");
    keep_kind(&mut options, J_BOOL, &[c"show", c"name", c"dims", c"area"]);
    if options.view().count() == 0 {
        tag.unset(c"labelOptions");
    }
    let mut label = tag.field(c"labelSpec");
    numeric_room_option(&mut label, c"x", -10000000.0, 10000000.0);
    numeric_room_option(&mut label, c"y", -10000000.0, 10000000.0);
    numeric_room_option(&mut label, c"angle", -360.0, 360.0);
    numeric_room_option(&mut label, c"size", 0.1, 120.0);
    if label.view().flag(c"absolute")
        && (label.view().field(c"x").is_null() || label.view().field(c"y").is_null())
    {
        label.unset(c"absolute");
    }
    let mut c = tag.field(c"ceiling");
    if c.view().is_null() {
        return;
    }
    if !choice_listed(
        c"flat|vaulted|cathedral|tray|coffered|none",
        c.view().text(c"type"),
    ) {
        c.set_text(c"type", c"flat");
    }
    for (key, values) in [
        (c"direction", c"auto|x|y"),
        (c"lowEdge", c"auto|top|bottom|left|right"),
        (c"traySides", c"vertical|sloped"),
    ] {
        if !choice_listed(values, c.view().text(key)) {
            c.unset(key);
        }
    }
    for (key, lo, hi) in [
        (c"height", 24.0, 600.0),
        (c"finish", 0.0, 48.0),
        (c"pitch", 0.0, 24.0),
        (c"trayInset", 1.0, 240.0),
        (c"trayRise", 1.0, 72.0),
        (c"cofferSpacing", 12.0, 240.0),
        (c"beamWidth", 1.0, 24.0),
        (c"beamDepth", 1.0, 36.0),
    ] {
        numeric_room_option(&mut c, key, lo, hi);
    }
    keep_kind(
        &mut c,
        J_BOOL,
        &[
            c"flip",
            c"trayCrown",
            c"followRoof",
            c"trayRecess",
            c"adjustWalls",
        ],
    );
}

fn plane_point(p: PlanRef<'_>) -> bool {
    return fabs(p.number(c"x", 100000000.0f64)) < 10000000.0f64
        && fabs(p.number(c"y", 100000000.0f64)) < 10000000.0f64;
}

fn normalize_ceiling_planes(p: &mut PlanEdit<'_>) {
    let (mut planes, levels) = p.field_with(c"ceilingPlanes", c"levels");
    for i in (0..planes.view().count()).rev() {
        let o = planes.view().at(i);
        if o.id().is_empty()
            || levels.find_id(o.text(c"levelId")).is_null()
            || !plane_point(o.field(c"a"))
            || !plane_point(o.field(c"b"))
            || !plane_point(o.field(c"up"))
            || length(o.direction()) < 1.0
        {
            planes.remove(i);
            continue;
        }
        let u = o.point(c"up");
        let line = o.direction();
        let mut o = planes.at(i);
        if fabs(length(u) - 1.0) > 1e-7 {
            let up = if length(u) < 1e-7 {
                perp(unit(line))
            } else {
                unit(u)
            };
            o.set_point(c"up", up);
        }
        for (key, standard, lo, hi) in [
            (c"depth", 120.0, 1.0, 10000000.0),
            (c"height", 96.0, 12.0, 1200.0),
            (c"pitch", 4.0, 0.0, 24.0),
        ] {
            let x = clamp(o.view().number(key, standard), lo, hi);
            o.set_number(key, x);
        }
    }
}

/// # Safety
/// The document is exclusively editable and the scene library is readable.
#[no_mangle]
pub unsafe extern "C" fn normalize_room_tags(p: *mut Json) {
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
        )
    };
    normalize_rooms(library, drawing);
}

pub(crate) fn normalize_rooms(library: PlanRef, mut plan: PlanEdit) {
    normalize_ceiling_planes(&mut plan);
    keep_kind(&mut plan, OBJECT, &[c"roomTypeEdits"]);
    let mut edits = plan.field(c"roomTypeEdits");
    for i in 0..edits.view().count() {
        let mut e = edits.at(i);
        if !choice_listed(
            c"interior|garage|porch|slab|deck|balcony|court|attic|open-below",
            e.view().text(c"fn"),
        ) {
            e.unset(c"fn");
        }
    }
    let Some([mut tags, mut materials, edits]) =
        plan.split_fields([c"roomTags", c"materials", c"roomTypeEdits"])
    else {
        return;
    };
    let profiles = RoomProfiles::with_edits(library, edits.view());
    for i in 0..tags.view().count() {
        let mut room = tags.at(i);
        clean_room_options(&mut room);
        let key = room.view().text(c"type");
        if !key.is_empty() && profiles.edits.field(key).flag(c"deleted") {
            room.unset(c"type");
        }
        if !room.view().id().is_empty() && !library.is_null() {
            let key = room.view().text(c"type").to_owned();
            profiles.sync_type(
                &mut room,
                materials.reborrow(),
                if key.is_empty() { c"unspecified" } else { &key },
            );
        }
    }
}

pub(crate) fn floor_adjustment(tag: PlanRef<'_>) -> f64 {
    tag.number(c"floorOffset", tag.field(c"structure").num(c"floorOffset"))
}

#[no_mangle]
pub unsafe extern "C" fn room_floor_offset(tag: *mut Json) -> f64 {
    floor_adjustment(unsafe { PlanRef::from_raw(tag) })
}

/// Dividers and railings do not carry a ceiling.
fn is_low_wall(w: PlanRef<'_>) -> bool {
    choice_listed(c"divider|railing|deck-railing", w.text(c"kind"))
}

pub(crate) fn height_along_boundary<'a>(
    faces: FaceView<'_>,
    index: i32,
    fallback: f64,
    mut resolve: impl FnMut(*mut Json) -> PlanRef<'a>,
) -> f64 {
    let mut result = 10000000000.0;
    for e in faces.boundary(index) {
        let w = resolve(e.wall);
        if !w.is_null() && !is_low_wall(w) {
            result = fmin(result, wall_height_at(w, dist(w.point(c"a"), e.a)));
        }
    }
    if result < 10000000000.0 {
        result
    } else {
        fallback
    }
}

pub(crate) fn detected_ceiling(
    plan: PlanRef<'_>,
    graph: &DetectedFaces,
    index: i32,
    fallback: f64,
) -> f64 {
    ceiling_for_room(plan, FaceView::detected(graph), index, fallback)
}

pub(crate) fn ceiling_for_room(
    plan: PlanRef<'_>,
    faces: FaceView<'_>,
    index: i32,
    fallback: f64,
) -> f64 {
    let Some(room) = faces.room(index) else {
        return fallback;
    };
    let height = plan
        .field(c"roomTags")
        .resolve_child(room.tag)
        .field(c"ceiling")
        .num(c"height");
    if height > 0.0 {
        return height;
    }
    let walls = plan.field(c"walls");
    height_along_boundary(faces, index, fallback, |id| walls.resolve_child(id))
}

/// # Safety
/// The graph must belong to a plan whose walls remain readable.
unsafe fn boundary_height(faces: FaceView<'_>, index: i32, fallback: f64) -> f64 {
    height_along_boundary(faces, index, fallback, |p| PlanRef::from_raw(p))
}

#[no_mangle]
pub unsafe extern "C" fn room_wall_height(f: *mut Faces, index: i32, fallback: f64) -> f64 {
    if index < 0 {
        return fallback;
    }
    boundary_height(FaceView::from_raw(f), index, fallback)
}

#[no_mangle]
pub unsafe extern "C" fn ceiling_base(f: *mut Faces, index: i32, fallback: f64) -> f64 {
    if index < 0 {
        return fallback;
    }
    let faces = FaceView::from_raw(f);
    let Some(room) = faces.room(index) else {
        return fallback;
    };
    let height = PlanRef::from_raw(room.tag).field(c"ceiling").num(c"height");
    if height > 0.0 {
        height
    } else {
        boundary_height(faces, index, fallback)
    }
}

#[no_mangle]
pub unsafe extern "C" fn living_room_area(f: *mut Faces, index: i32, level: *mut Json) -> bool {
    return room_living(plan(), f, index, level);
}

#[no_mangle]
pub unsafe extern "C" fn room_living(
    p: *mut Json,
    f: *mut Faces,
    index: i32,
    level: *mut Json,
) -> bool {
    if index < 0 {
        return false;
    }
    living_room(p, FaceView::from_raw(f), index, PlanRef::from_raw(level))
}

impl<'a> RoomProfiles<'a> {
    fn living_with(self, tag: PlanRef<'a>, height: impl FnOnce() -> f64) -> bool {
        let standard = self.counts(tag, false) && height() >= 48.;
        tag.option(c"livingArea", standard)
    }

    pub(crate) fn living(
        self,
        plan: PlanRef<'a>,
        faces: FaceView<'_>,
        index: i32,
        level: PlanRef<'_>,
    ) -> bool {
        let Some(room) = faces.room(index) else {
            return false;
        };
        let tag = plan.field(c"roomTags").resolve_child(room.tag);
        let walls = plan.field(c"walls");
        self.living_with(tag, || {
            height_along_boundary(faces, index, level.number(c"height", 96.), |id| {
                walls.resolve_child(id)
            })
        })
    }
}

/// # Safety
/// Native callers may provide unsaved room tags. The supplied graph,
/// its tags and all walls referenced by its edges must still be live.
unsafe fn living_room(p: *mut Json, faces: FaceView<'_>, index: i32, level: PlanRef<'_>) -> bool {
    let Some(room) = faces.room(index) else {
        return false;
    };
    let profiles = unsafe { RoomProfiles::from_raw(scene_library(), p) };
    profiles.living_with(unsafe { PlanRef::from_raw(room.tag) }, || unsafe {
        boundary_height(faces, index, level.number(c"height", 96.))
    })
}

/// Find any of the phrases as whole words in lower-case evidence.
fn has_words(value: &[u8], phrases: &CStr) -> bool {
    phrases
        .to_bytes()
        .split(|&c| c == b'|')
        .filter(|phrase| !phrase.is_empty())
        .any(|phrase| {
            value.windows(phrase.len()).enumerate().any(|(i, window)| {
                window == phrase
                    && (i == 0 || value[i - 1] == b' ')
                    && value.get(i + phrase.len()).is_none_or(|&c| c == b' ')
            })
        })
}

/// Add one name in lower case, with single spaces between its words. The
/// total stays below `cap`, with space for a terminator.
fn evidence_words(out: &mut Vec<u8>, cap: usize, part: &CStr) {
    for &ch in part.to_bytes() {
        if out.len() + 2 >= cap {
            break;
        }
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if out.last().is_some_and(|&c| c != b' ') {
            out.push(b' ');
        }
    }
    if out.last().is_some_and(|&c| c != b' ') && out.len() + 1 < cap {
        out.push(b' ');
    }
}

/// Guess a room type from its contents, openings and shape. The reason is
/// cut to the 512 bytes of the list.
unsafe fn room_suggestion(
    faces: FaceView<'_>,
    index: i32,
    level: &CStr,
) -> Option<(&'static CStr, CString)> {
    const CAR: usize = 0;
    const TOILET: usize = 1;
    const BATH: usize = 2;
    const BED: usize = 3;
    const COOK: usize = 4;
    const LAUNDRY: usize = 5;
    const ROD: usize = 6;
    const SHELF: usize = 7;
    const DINING: usize = 8;
    // Phrases that match, and phrases that rule the same item out.
    const EVIDENCE: [(&CStr, &CStr); 13] = [
        (
            c"car|cars|truck|suv|vehicle|automobile|sedan|minivan|pickup",
            c"",
        ),
        (c"toilet|toilets|wc|water closet|bidet", c""),
        (
            c"tub|bathtub|bath tub|shower|showers|soaking",
            c"tub chair|shower curtain rod",
        ),
        (
            c"bed|beds|bunk|daybed|crib|headboard",
            c"bedside|bed bench|flower bed|bedding|truck bed",
        ),
        (
            c"range|stove|cooktop|oven|ovens|refrigerator|fridge|dishwasher|microwave|kitchen",
            c"toy",
        ),
        (c"washer|dryer|washing machine|laundry", c"dishwasher"),
        (c"closet|hanging rod|clothes rod|wardrobe", c""),
        (
            c"shelving|shelf|shelves",
            c"bookshelf|bookshelves|bookcase|wall shelf|floating shelf",
        ),
        (c"dining|dinette|buffet|sideboard|china cabinet", c""),
        (
            c"sofa|couch|sectional|loveseat|love seat|recliner|armchair|television|tv|fireplace|piano",
            c"",
        ),
        (
            c"desk|office|bookcase|bookshelf|filing|file cabinet|workstation",
            c"",
        ),
        (
            c"treadmill|elliptical|exercise|weight|weights|rowing|gym|bench press",
            c"",
        ),
        (
            c"furnace|water heater|boiler|air handler|hvac|electrical panel|breaker panel",
            c"",
        ),
    ];
    // The types named by the evidence from DINING on.
    const LIVING_TYPES: [&CStr; 5] = [c"dining", c"living", c"office", c"gym", c"mechanical"];

    let room = faces.room(index)?;
    let corners = faces.corners(index);
    let area = room.area / 144.0;
    let d = ring_dimensions(corners);
    let small = fmin(d.x, d.y);
    let mut objects = 0;
    let mut cabinets = 0;
    let mut sinks = 0;
    let mut found: [Option<&CStr>; 13] = [None; 13];
    let mut primary = false;
    let mut tub = false;
    let mut shower = false;
    let mut words = Vec::new();
    let items = get(plan(), native(c"objects"));
    for i in 0..count(items) {
        let item = at(items, i);
        let o = PlanRef::from_raw(item);
        if !o.is(c"levelId", level) || !contains(corners, o.xy()) {
            continue;
        }
        let def = PlanRef::from_raw(definition(scene_library(), item));
        let name = match def.text(c"name") {
            s if s.is_empty() => o.text(c"catalogId"),
            s => s,
        };
        let label = o.text(c"label");
        let category = def.text(c"category");
        let slash = category.to_bytes().iter().rposition(|&c| c == b'/');
        words.clear();
        evidence_words(&mut words, 8192, label);
        evidence_words(&mut words, 8192, name);
        evidence_words(&mut words, 8192, &category[slash.map_or(0, |i| i + 1)..]);
        for keyword in def.field(c"keywords").children() {
            evidence_words(&mut words, 8192, keyword.as_text());
        }
        objects += 1;
        for (j, (pattern, exclude)) in EVIDENCE.into_iter().enumerate() {
            if found[j].is_some() || !has_words(&words, pattern) || has_words(&words, exclude) {
                continue;
            }
            found[j] = Some(if label.is_empty() { name } else { label });
            if j == BED {
                primary =
                    has_words(&words, c"king") || (area >= 200.0 && has_words(&words, c"queen"));
            }
        }
        tub |= has_words(&words, c"tub|bathtub");
        shower |= has_words(&words, c"shower");
        if has_words(&words, c"sink|vanity|lavatory|basin") {
            sinks += 1;
        }
        let category = category.to_bytes();
        let group = category.split(|&c| c == b'/').next().unwrap_or_default();
        if group.eq_ignore_ascii_case(b"Cabinets")
            && !has_words(&words, c"vanity")
            && !category.eq_ignore_ascii_case(b"Cabinets/Bath")
        {
            cabinets += 1;
        }
    }
    let mut doors = 0;
    let mut external = 0;
    let ops = get(plan(), native(c"openings"));
    for k in 0..count(ops) {
        let opening = at(ops, k);
        let o = PlanRef::from_raw(opening);
        if o.is(c"kind", c"window") {
            continue;
        }
        let w = host(plan(), opening);
        if w.is_null() {
            continue;
        }
        let pos = along(w, o.num(c"offset"));
        let side = faces
            .boundary(index)
            .find(|e| w == e.wall && !(dist(pos, closest(pos, e.a, e.b)) > 1e-6));
        if let Some(e) = side {
            doors += 1;
            if o.is(c"kind", c"door") && (e.left < 0 || e.right < 0) {
                external += 1;
            }
        }
    }
    let because = |source: usize| joined(&[found[source].unwrap_or(c"")], 512);
    let printed = |text: String| CString::new(text).unwrap_or_default();
    if found[CAR].is_some() {
        return Some((c"garage", because(CAR)));
    }
    if let Some(bath) = found[BATH] {
        let reason = match found[TOILET] {
            Some(toilet) => joined(&[toilet, c" + ", bath], 512),
            None => because(BATH),
        };
        let large = (tub && shower) || sinks >= 2 || (area >= 100.0 && found[TOILET].is_some());
        return Some((if large { c"primary-bath" } else { c"bath" }, reason));
    }
    if found[TOILET].is_some() {
        return Some((c"half-bath", because(TOILET)));
    }
    if found[BED].is_some() {
        let type_ = if primary {
            c"primary-bedroom"
        } else {
            c"bedroom"
        };
        return Some((type_, because(BED)));
    }
    if found[COOK].is_some() {
        return Some((c"kitchen", because(COOK)));
    }
    if cabinets >= 3 {
        return Some((c"kitchen", printed(format!("{cabinets} cabinets"))));
    }
    if found[LAUNDRY].is_some() {
        return Some((c"laundry", because(LAUNDRY)));
    }
    if (found[ROD].is_some() && area <= 150.0) || (found[SHELF].is_some() && area < 50.0) {
        let type_ = if area >= 36.0 && small >= 60.0 {
            c"walk-in-closet"
        } else {
            c"closet"
        };
        let source = if found[ROD].is_some() { ROD } else { SHELF };
        return Some((type_, because(source)));
    }
    for (j, type_) in LIVING_TYPES.into_iter().enumerate() {
        if found[DINING + j].is_some() {
            return Some((type_, because(DINING + j)));
        }
    }
    if small > 0.0 && small <= 78.0 && fmax(d.x, d.y) / small >= 2.2 && doors >= 2 {
        let reason = printed(format!("Long and narrow, {doors} doors"));
        return Some((c"hall", reason));
    }
    if area > 0.0 && area < 36.0 && doors <= 1 && small >= 18.0 {
        return Some((c"closet", c"Small room".to_owned()));
    }
    if external != 0 && area <= 100.0 && objects == 0 {
        return Some((c"entry", c"Exterior door in a small room".to_owned()));
    }
    None
}

#[no_mangle]
pub unsafe extern "C" fn infer_room(faces: *mut Faces, index: i32, level: *mut i8) -> *mut i8 {
    if index < 0 {
        return null_mut();
    }
    let level = if level.is_null() {
        c""
    } else {
        CStr::from_ptr(level)
    };
    room_suggestion(FaceView::from_raw(faces), index, level)
        .map_or(null_mut(), |(type_, _)| native(type_))
}

/* Selection must not dirty the plan. An unnamed room needs a real tag only
when the user edits it. Its temporary identity lasts until the next
rebuild of the floor's room graph. */

#[no_mangle]
pub unsafe extern "C" fn automatic_room(o: *mut Json) -> bool {
    // A detached model cannot contain temporary selection identities.
    if rendering_copy() {
        return false;
    }
    PlanRef::from_raw(app().room_refs.get())
        .field(c"roomTags")
        .child_index(o)
        .is_some()
}

fn detach_room_tags(editor: &App, tags: PlanRef<'_>) {
    let temporary = |id| tags.child_index(id).is_some();
    for i in (0..editor.selection_len()).rev() {
        let item = editor.selection_at(i as i32);
        if temporary(item) {
            editor.context_selection.set(false);
            editor.dim_extensions.set(false);
            editor.toggle_item(item);
        }
    }
    if temporary(editor.picked_owner.get()) {
        editor.picked_owner.set(null_mut());
    }
}

/// # Safety
/// The active editor owns the temporary room tree. No borrowed tag
/// may remain in use when the editor retires that tree.
#[no_mangle]
pub unsafe extern "C" fn clear_room_references() {
    if !editor_available() {
        return;
    }
    let editor = app();
    // SAFETY: detach the only owning slot before inspecting its children.
    let Some(rooms) = (unsafe { json::Owned::take_root(editor.room_refs.take()) }) else {
        return;
    };
    if !rendering_copy() {
        detach_room_tags(&editor, rooms.view().field(c"roomTags"));
    }
}

/// # Safety
/// The active graph and its selection store must be readable on this thread.
/// The incoming pointer is used only as a selection identity.
#[no_mangle]
pub unsafe extern "C" fn room_index(tag: *mut Json) -> i32 {
    if !editor_available() {
        return -1;
    }
    let faces = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    let refs = if rendering_copy() {
        PlanRef::empty()
    } else {
        unsafe { PlanRef::from_raw(app().room_refs.get()) }
    };
    faces.selection_index(refs, tag, app().mouse.get())
}

pub(crate) fn temporary_at<'a>(refs: PlanRef<'a>, level: &CStr, label: V) -> PlanRef<'a> {
    refs.field(c"roomTags")
        .children()
        .find(|t| t.is(c"levelId", level) && dist(t.point(c"at"), label) < 1e-6)
        .unwrap_or_else(PlanRef::empty)
}

#[no_mangle]
pub unsafe extern "C" fn room_at_point(pos: V) -> *mut Json {
    let index = room_at(app().faces.as_ptr(), pos);
    let Some(tag) = FaceView::from_raw(app().faces.as_ptr().cast_const())
        .room(index)
        .map(|r| r.tag)
    else {
        return null_mut();
    };
    if !object_visible(plan(), tag, native(c"rooms"), false)
        || layer_locked(object_layer(plan(), tag, native(c"rooms")))
        || item_locked(tag)
    {
        return null_mut();
    }
    room_reference(index)
}

/// # Safety
/// Called on the editor thread with a live room graph and drawing.
/// The returned tag belongs to the drawing or the temporary selection.
#[no_mangle]
pub unsafe extern "C" fn room_reference(index: i32) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let Some(&Room { tag, label, .. }) =
        unsafe { FaceView::from_raw(app().faces.as_ptr()) }.room(index)
    else {
        return null_mut();
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if !tag.is_null() {
        return drawing
            .field(c"roomTags")
            .resolve_child(tag)
            .as_ptr()
            .cast_mut();
    }
    let level = drawing.field(c"levels").at(app().level.get()).id();
    if app().room_refs.get().is_null() {
        app().room_refs.set(json::Owned::empty_object().into_raw());
    }
    // SAFETY: the temporary selection store has its own editor-owned
    // root. It is never the live drawing or a child of that drawing.
    let mut refs = unsafe { PlanEdit::from_raw(app().room_refs.get()) };
    let current = temporary_at(refs.view(), level, label);
    if !current.is_null() {
        return current.as_ptr().cast_mut();
    }
    let mut item = refs.append_entity(c"roomTags", Some(level));
    item.set_point(c"at", label);
    item.as_mut_ptr()
}

fn ensure_room_row(
    mut drawing: PlanEdit,
    room: &mut Room,
    level: &CStr,
    temporary: PlanRef,
) -> Option<i32> {
    if !room.tag.is_null() {
        return drawing.view().field(c"roomTags").child_index(room.tag);
    }
    let index = drawing.view().field(c"roomTags").count();
    if let Some(copy) = temporary.duplicate() {
        if !drawing.field(c"roomTags").append_owned(copy) {
            return None;
        }
    } else if drawing
        .append_entity(c"roomTags", Some(level))
        .view()
        .is_null()
    {
        return None;
    }
    let mut tags = drawing.field(c"roomTags");
    let mut tag = tags.at(index);
    tag.set_point(c"at", room.label);
    room.tag = tag.as_mut_ptr();
    Some(index)
}

/// # Safety
/// The graph owns a writable array of n rooms. No other room views or
/// native writes may overlap the returned borrow.
unsafe fn writable_room(graph: &mut Faces, index: i32) -> Option<&mut Room> {
    let index = usize::try_from(index).ok()?;
    if graph.room.is_null() || index >= usize::try_from(graph.n).ok()? {
        return None;
    }
    // SAFETY: the checked slot is exclusively borrowed from this graph.
    Some(unsafe { &mut *graph.room.add(index) })
}

/// # Safety
/// The graph belongs to the current private drawing. The caller grants
/// exclusive access to both, with no other views of the graph's rooms.
pub(crate) unsafe fn bind_trial_room(
    graph: &mut Faces,
    drawing: &mut PlanEdit<'_>,
    temporary: PlanRef<'_>,
) -> Option<i32> {
    if temporary.is_null() {
        return None;
    }
    // SAFETY: finish reading the contours before taking the writable slot.
    let index = unsafe { FaceView::from_raw(graph) }.room_at(temporary.point(c"at"));
    let room = unsafe { writable_room(graph, index) }?;
    if !room.tag.is_null() {
        return None;
    }
    // Use the original marker coordinates, even when they differ from
    // the detected room's suggested label position.
    let mut tags = drawing.field(c"roomTags");
    let slot = tags.view().count();
    if !tags.append_owned(temporary.duplicate()?) {
        return None;
    }
    room.tag = tags.at(slot).as_mut_ptr();
    Some(slot)
}

/// # Safety
/// The graph owns a writable array of n rooms. The supplied edit is
/// exclusive. No FaceView or tag reference can overlap the write.
pub(crate) unsafe fn bind_room(
    faces: *mut Faces,
    index: i32,
    level: &CStr,
    drawing: &mut PlanEdit,
) -> Option<i32> {
    // SAFETY: the caller owns the entire graph and supplied room array.
    let room = unsafe { writable_room(faces.as_mut()?, index) }?;
    let active = std::ptr::eq(faces, app().faces.as_ptr())
        && drawing.view().field(c"levels").at(app().level.get()).id() == level;
    let temporary = if active && room.tag.is_null() {
        temporary_at(
            unsafe { PlanRef::from_raw(app().room_refs.get()) },
            level,
            room.label,
        )
    } else {
        PlanRef::empty()
    };
    let slot = ensure_room_row(drawing.reborrow(), room, level, temporary)?;
    if !temporary.is_null() {
        let old = temporary.as_ptr().cast_mut();
        if app().sel.get() == old {
            app().sel.set(room.tag);
        }
        for item in app()
            .others
            .as_array_of_cells()
            .iter()
            .take(app().secondary_count())
        {
            if item.get() == old {
                item.set(room.tag);
            }
        }
    }
    Some(slot)
}

/// # Safety
/// The current drawing and detected graph are exclusively editable.
#[no_mangle]
pub unsafe extern "C" fn stored_room(index: i32) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let level = drawing
        .view()
        .field(c"levels")
        .at(app().level.get())
        .id()
        .to_owned();
    let Some(slot) = (unsafe { bind_room(app().faces.as_ptr(), index, &level, &mut drawing) })
    else {
        return null_mut();
    };
    drawing.field(c"roomTags").at(slot).as_mut_ptr()
}

/// Only the drawing and the library own paint names. Edges identify
/// rows in those trees, even when a room has no saved tag.
fn room_paint<'a>(
    lookup: SurfaceLookup<'a>,
    faces: FaceView,
    e: &Stretch,
    right: bool,
) -> &'a CStr {
    let room = if right { e.right } else { e.left };
    let name = if room < 0 {
        c"outside"
    } else {
        faces.room(room).map_or(c"", |r| {
            lookup.plan.field(c"roomTags").resolve_child(r.tag).id()
        })
    };
    let side = if right { c"right@" } else { c"left@" };
    let slot = joined(&[side, name], 512);
    lookup.override_for(lookup.plan.field(c"walls").resolve_child(e.wall), &slot)
}

fn copy_side(clip: &mut PlanEdit<'_>, id: &CStr, right: bool, material: &CStr) {
    let side = if right { c":right" } else { c":left" };
    let key = joined(&[id, side], 768);
    set_material(&mut clip.field(c"materials"), &key, material);
}

#[derive(Clone, Copy)]
pub(crate) struct RoomSelection<'a> {
    pub(crate) faces: FaceView<'a>,
    pub(crate) temporary: PlanRef<'a>,
    pub(crate) level: &'a CStr,
}

impl RoomSelection<'_> {
    pub(crate) fn picked(self, index: i32) -> bool {
        self.faces.room(index).is_some_and(|room| {
            let key = if room.tag.is_null() {
                temporary_at(self.temporary, self.level, room.label)
                    .as_ptr()
                    .cast_mut()
            } else {
                room.tag
            };
            selected(key)
        })
    }

    fn borders(self, edge: &Stretch) -> bool {
        self.picked(edge.left) || self.picked(edge.right)
    }
}

/// # Safety
/// The active editor owns the drawing, room graph and temporary tags.
#[no_mangle]
pub unsafe extern "C" fn room_selected(index: i32) -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    // SAFETY: no callbacks or drawing edits occur during this lookup.
    let (drawing, temporary, faces) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(editor.room_refs.get()),
            FaceView::from_raw(editor.faces.as_ptr().cast_const()),
        )
    };
    RoomSelection {
        faces,
        temporary,
        level: drawing.field(c"levels").at(editor.level.get()).id(),
    }
    .picked(index)
}

fn clip_stretch(
    drawing: PlanRef<'_>,
    clip: &mut PlanEdit<'_>,
    wall: PlanRef<'_>,
    a: V,
    b: V,
    left: &CStr,
    right: &CStr,
) {
    let u = unit(wall.direction());
    let whole = length(wall.direction());
    let start = clamp(dot(sub(a, wall.point(c"a")), u), 0., whole);
    let end = clamp(dot(sub(b, wall.point(c"a")), u), 0., whole);
    if end - start < 0.5 {
        return;
    }
    let mut part = clip.append_entity(c"walls", Some(wall.text(c"levelId")));
    if part.view().is_null() {
        return;
    }
    for prop in wall.children() {
        if let Some(key) = prop.key().filter(|&name| name != c"id") {
            part.copy_value(key, prop);
        }
    }
    part.set_point(c"a", wall.along(start));
    part.set_point(c"b", wall.along(end));
    if wall.has(c"heightB") {
        part.set_number(c"height", wall_height_at(wall, start));
        part.set_number(c"heightB", wall_height_at(wall, end));
    }
    if start > 1e-5 || end < whole - 1e-5 {
        part.unset(c"curve");
    }
    let id = part.view().id().to_owned();
    copy_appearance(drawing, clip, c"walls", wall, &id);
    copy_side(clip, &id, false, left);
    copy_side(clip, &id, true, right);

    for source in drawing.field(c"openings").children() {
        let offset = source.num(c"offset");
        if !source.is(c"wallId", wall.id()) || offset < start - 1e-6 || offset > end + 1e-6 {
            continue;
        }
        let dest = clip.view().field(c"openings");
        let row = if let Some(row) = dest.id_index(source.id()) {
            if !dest.at(row).is(c"wallId", wall.id()) {
                continue;
            }
            row
        } else {
            let row = dest.count();
            let Some(copy) = source.duplicate() else {
                continue;
            };
            if !clip.field(c"openings").append_owned(copy) {
                continue;
            }
            copy_appearance(drawing, clip, c"openings", source, source.id());
            row
        };
        let mut opening = clip.field(c"openings").into_at(row);
        opening.set_text(c"wallId", &id);
        opening.set_number(c"offset", offset - start);
    }
}

fn enclosed_by_selection(faces: FaceView<'_>, index: i32) -> bool {
    let boundary = faces.boundary_edges(index);
    boundary.len() >= 3
        && faces.stretches(boundary).count() == boundary.len()
        && faces.stretches(boundary).all(|e| selected(e.wall))
}

pub(crate) fn move_enclosed_tags(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    faces: FaceView<'_>,
    motion: Transform,
) {
    for (i, room) in faces.rooms().iter().enumerate() {
        if room.tag.is_null() || selected(room.tag) || !enclosed_by_selection(faces, i as i32) {
            continue;
        }
        let tags = drawing.view().field(c"roomTags");
        let Some(row) = tags.child_index(room.tag) else {
            continue;
        };
        let input = ItemTransform::resolve(library, drawing.view(), tags.at(row));
        input.apply(drawing.field(c"roomTags").at(row), motion);
    }
}

/// # Safety
/// Lend the current drawing exclusively and keep the room graph live.
#[no_mangle]
pub unsafe extern "C" fn follow_room_walls(t: Transform) {
    if !editor_available() {
        return;
    }
    // SAFETY: the graph has separate storage. Its tag identities are
    // resolved through the drawing before any write.
    unsafe {
        move_enclosed_tags(
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            FaceView::from_raw(app().faces.as_ptr().cast_const()),
            t,
        )
    }
}

/// Copy only the runs bordering selected rooms. Separate adjoining runs
/// at changes of finish and preserve each opening's original station.
pub(crate) fn copy_room_runs(
    lookup: SurfaceLookup<'_>,
    clip: &mut PlanEdit<'_>,
    selection: RoomSelection<'_>,
) {
    let faces = selection.faces;
    let drawing = lookup.plan;
    let mut tags = clip.field(c"roomTags");
    let temporary = selection.temporary.field(c"roomTags");
    for i in 0..selection_count() {
        if let Some(tag) = temporary.resolve_child(selected_at(i)).duplicate() {
            tags.append_owned(tag);
        }
    }
    let n = tags.view().count();
    let has_walls = clip.view().field(c"walls").count() != 0;
    if !has_walls && n == 0 {
        return;
    }
    if n == selection_count() && n != 0 {
        clip.set_flag(c"roomOnly", true);
    }
    for (i, r) in faces.rooms.iter().enumerate() {
        let source = drawing.field(c"roomTags").resolve_child(r.tag);
        if source.is_null() {
            continue;
        }
        let tags = clip.view().field(c"roomTags");
        let row = if let Some(row) = tags.id_index(source.id()) {
            row
        } else if has_walls && enclosed_by_selection(faces, i as i32) {
            let row = tags.count();
            let Some(copy) = source.duplicate() else {
                continue;
            };
            if !clip.field(c"roomTags").append_owned(copy) {
                continue;
            }
            copy_appearance(drawing, clip, c"roomTags", source, source.id());
            row
        } else {
            continue;
        };
        clip.field(c"roomTags").at(row).set_point(c"at", r.label);
    }
    for run in faces.edges.chunk_by(|a, b| a.wall == b.wall) {
        let wall = drawing.field(c"walls").resolve_child(run[0].wall);
        if wall.is_null() {
            continue;
        }
        if selected(run[0].wall) {
            let mut best = &run[0];
            for edge in &run[1..] {
                if dist(edge.a, edge.b) > dist(best.a, best.b) {
                    best = edge;
                }
            }
            for right in [false, true] {
                copy_side(
                    clip,
                    wall.id(),
                    right,
                    room_paint(lookup, faces, best, right),
                );
            }
            continue;
        }
        let mut rest = run;
        while let [edge, tail @ ..] = rest {
            rest = tail;
            if !selection.borders(edge) {
                continue;
            }
            let left = room_paint(lookup, faces, edge, false);
            let right = room_paint(lookup, faces, edge, true);
            let mut end = edge.b;
            while let [next, tail @ ..] = rest {
                if dist(end, next.a) > 0.001
                    || !selection.borders(next)
                    || left != room_paint(lookup, faces, next, false)
                    || right != room_paint(lookup, faces, next, true)
                {
                    break;
                }
                end = next.b;
                rest = tail;
            }
            clip_stretch(drawing, clip, wall, edge.a, end, left, right);
        }
    }
}

/// # Safety
/// The clipboard must be writable and independent of all editor trees.
/// The room graph and active drawing remain readable during the copy.
#[no_mangle]
pub unsafe extern "C" fn copy_room_walls(clip: *mut Json) {
    if !editor_available() {
        return;
    }
    let editor = app();
    // SAFETY: all editor borrows stay within this synchronous copy.
    let (lookup, faces, temporary, mut target) = unsafe {
        (
            SurfaceLookup::active(plan()),
            FaceView::from_raw(editor.faces.as_ptr().cast_const()),
            PlanRef::from_raw(editor.room_refs.get()),
            PlanEdit::from_raw(clip),
        )
    };
    let level = lookup.plan.field(c"levels").at(editor.level.get()).id();
    copy_room_runs(
        lookup,
        &mut target,
        RoomSelection {
            faces,
            temporary,
            level,
        },
    );
}

unsafe fn auto_rooms() {
    let levels = get(plan(), native(c"levels"));
    let rows = node(ARRAY);
    for i in 0..count(levels) {
        let l = at(levels, i);
        let level = PlanRef::from_raw(l);
        let graph = DetectedFaces::new(PlanRef::from_raw(plan()), PlanRef::from_raw(l).id());
        let faces = FaceView::detected(&graph);
        let profiles = RoomProfiles::from_raw(scene_library(), plan());
        for (j, r) in faces.rooms.iter().enumerate() {
            let tag = PlanRef::from_raw(r.tag);
            if !tag.text(c"type").is_empty() && !tag.is(c"type", c"unspecified") {
                continue;
            }
            let Some((key, reason)) = room_suggestion(faces, j as i32, level.id()) else {
                continue;
            };
            let size = size_label(ring_dimensions(faces.corners(j as i32)), units(plan()));
            let caption = joined(
                &[
                    level.text(c"name"),
                    c"   /   ",
                    profiles.type_name(key),
                    c"   (",
                    &size,
                    c")",
                ],
                1024,
            );
            let mut row = PlanEdit::from_raw(list_row(rows, native(&caption), native(&reason)));
            row.set_text(c"type", key);
            row.set_text(c"levelId", level.id());
            row.set_text(c"tag", tag.id());
            row.set_point(c"at", r.label);
        }
    }
    if count(rows) == 0 {
        drop(rows);
        notice(wide_ptr!(
            "No unnamed rooms matched the available furniture, fixtures or room shapes."
        ));
        return;
    }
    list_row(
        rows,
        native(c"Apply all suggestions"),
        native(c"Apply all the suggestions above as one undo step."),
    );
    let index = ChoicePrompt::read(
        wide_str!("Auto-Name Rooms"),
        PlanRef::from_raw(rows),
        count(rows) - 1,
        wide_str!("Apply"),
    )
    .show(null_mut());
    if index >= 0 {
        for i in 0..count(rows) - 1 {
            if index != count(rows) - 1 && i != index {
                continue;
            }
            let r = PlanRef::from_raw(at(rows, i));
            let mut tag = find_id(get(plan(), native(c"roomTags")), native(r.text(c"tag")));
            if tag.is_null() {
                tag = create(plan(), native(c"roomTags"), native(r.text(c"levelId")));
                PlanEdit::from_raw(tag).set_point(c"at", r.point(c"at"));
            }
            assign_room_type(tag, native(r.text(c"type")));
        }
        changed(true);
    }
    drop(rows);
}

fn accumulate(row: &mut PlanEdit<'_>, field: &CStr, amount: f64) {
    let total = row.view().num(field) + amount;
    row.set_number(field, total);
}

pub(crate) fn room_areas(library: PlanRef, drawing: PlanRef) -> json::Owned {
    let mut summary = json::Owned::empty_object();
    summary
        .edit()
        .replace(c"floors", json::Owned::empty_array());
    let profiles = RoomProfiles::new(library, library, drawing);
    let units = plan_units(drawing);
    let tags = drawing.field(c"roomTags");
    for level in drawing.field(c"levels").children() {
        let mut floor = json::Owned::empty_object();
        floor.edit().replace(c"rooms", json::Owned::empty_array());
        floor.edit().set_text(c"id", level.id());
        floor.edit().set_text(c"name", level.text(c"name"));
        let graph = DetectedFaces::new(drawing, level.id());
        let faces = FaceView::detected(&graph);
        for (index, r) in faces.rooms().iter().enumerate() {
            let j = index as i32;
            let tag = tags.resolve_child(r.tag);
            let kind = profiles.kind(tag);
            let living = profiles.living(drawing, faces, j, level);
            let conditioned = profiles.counts(tag, true);
            let area = r.standard_area;
            let mut rooms = floor.edit().into_field(c"rooms");
            let mut row = rooms.append_object();
            row.set_text(c"name", profiles.room_name(tag));
            row.set_text(
                c"dims",
                &size_label(ring_dimensions(faces.corners(j)), units),
            );
            row.set_text(c"kind", kind);
            row.set_text(c"type", tag.text(c"type"));
            row.set_text(c"id", tag.id());
            row.set_point(c"at", r.label);
            row.set_number(c"interior", r.area);
            row.set_number(c"standard", area);
            row.set_number(c"living", if living { area } else { 0. });
            row.set_number(c"conditioned", if conditioned { area } else { 0. });
            let group = if living {
                c"living"
            } else if choice_listed(c"garage|porch|exterior", kind) {
                kind
            } else {
                c"other"
            };
            for mut total in [floor.edit(), summary.edit()] {
                if conditioned {
                    accumulate(&mut total, c"conditioned", area);
                }
                if kind != c"open-below" {
                    accumulate(&mut total, c"interior", r.area);
                    accumulate(&mut total, c"standard", area);
                    accumulate(&mut total, group, area);
                }
            }
        }
        summary.edit().field(c"floors").append_owned(floor);
    }
    summary
}

/// # Safety
/// Read the active drawing on the editor thread. Ownership of the complete
/// summary passes to the caller, without borrowed room or floor pointers.
#[no_mangle]
pub unsafe extern "C" fn room_summary() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    unsafe {
        room_areas(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    }
    .into_raw()
}

struct AreaReport {
    layout: DialogFrame,
    summary: json::Owned,
    labels: std::collections::HashMap<CString, CString>,
    units: i32,
    level: i32,
    choice: Option<V>,
}

const FLOOR_TITLES: [&CStr; 8] = [
    c"Floor",
    c"Living Area",
    c"Garage",
    c"Porches",
    c"Decks & Patios",
    c"Other",
    c"Conditioned",
    c"Interior (all rooms)",
];
const FLOOR_SIZES: [i32; 8] = [15, 11, 10, 10, 14, 10, 13, 17];
const ROOM_TITLES: [&CStr; 7] = [
    c"Room",
    c"Type",
    c"Interior Size",
    c"Interior Area",
    c"Standard Area",
    c"Living",
    c"Conditioned",
];
const ROOM_SIZES: [i32; 7] = [20, 16, 16, 13, 13, 10, 12];

fn by_area(x: PlanRef<'_>, y: PlanRef<'_>) -> Ordering {
    let d = y.num(c"standard") - x.num(c"standard");
    if d < 0.0 {
        Ordering::Less
    } else if d > 0.0 {
        Ordering::Greater
    } else {
        compare_labels(x.text(c"name"), y.text(c"name"))
    }
}

enum AreaOutput<'a, 'b> {
    List(ReportList<'a>),
    Text(&'b mut TabbedReport),
}

impl AreaOutput<'_, '_> {
    fn row<const N: usize>(&mut self, cells: [&CStr; N]) -> Option<()> {
        match self {
            Self::Text(out) => {
                out.row(cells);
                (!out.failed()).then_some(())
            }
            Self::List(list) => {
                let words: [[u16; 512]; N] = cells.map(wide_label);
                list.insert(words.each_ref().map(|s| s.as_slice()), 0)?;
                Some(())
            }
        }
    }
}

impl AreaReport {
    fn new(library: PlanRef, drawing: PlanRef, level: i32) -> Self {
        let mut summary = room_areas(library, drawing);
        let profiles = RoomProfiles::new(library, library, drawing);
        let mut labels = std::collections::HashMap::new();
        let mut floors = summary.edit().into_field(c"floors");
        for i in 0..floors.view().count() {
            let mut rooms = floors.at(i).into_field(c"rooms");
            rooms.sort_rows(by_area);
            for room in rooms.view().children() {
                let kind = room.text(c"type");
                if !kind.is_empty() && kind != c"unspecified" && !labels.contains_key(kind) {
                    labels.insert(kind.to_owned(), profiles.type_name(kind).to_owned());
                }
            }
        }
        Self {
            summary,
            layout: DialogFrame::default(),
            units: plan_units(drawing),
            labels,
            level,
            choice: None,
        }
    }
    fn floors(&self) -> PlanRef<'_> {
        self.summary.view().field(c"floors")
    }

    fn columns(floors: ReportList, rooms: ReportList) {
        let titles: [[u16; 64]; 8] = FLOOR_TITLES.map(wide_label);
        floors.columns(titles.each_ref().map(|s| s.as_slice()), FLOOR_SIZES);
        floors.align_numbers(1..8);
        let titles: [[u16; 64]; 7] = ROOM_TITLES.map(wide_label);
        rooms.columns(titles.each_ref().map(|s| s.as_slice()), ROOM_SIZES);
        rooms.align_numbers(3..5);
    }

    fn floor_rows(&self, mut out: AreaOutput) -> Option<()> {
        const KEYS: [&CStr; 7] = [
            c"living",
            c"garage",
            c"porch",
            c"exterior",
            c"other",
            c"conditioned",
            c"interior",
        ];
        if matches!(out, AreaOutput::Text(_)) {
            out.row(FLOOR_TITLES)?;
        }
        for (name, entry) in self
            .floors()
            .children()
            .map(|f| (f.text(c"name"), f))
            .chain([(c"Total", self.summary.view())])
        {
            let values = KEYS.map(|key| {
                let area = entry.num(key);
                if area > 0. {
                    area_label(area, self.units)
                } else {
                    CString::default()
                }
            });
            let mut cells = [name; 8];
            for (cell, value) in cells[1..].iter_mut().zip(&values) {
                *cell = value;
            }
            out.row(cells)?;
        }
        Some(())
    }

    fn room_rows(&self, floor: PlanRef, mut out: AreaOutput) -> Option<()> {
        let rooms = floor.field(c"rooms");
        let copying = matches!(out, AreaOutput::Text(_));
        if copying && rooms.count() != 0 {
            out.row([c""])?;
            out.row([floor.text(c"name")])?;
            out.row(ROOM_TITLES)?;
        }
        let answer = |yes| match (yes, copying) {
            (true, _) => c"Yes",
            (false, true) => c"No",
            (false, false) => c"",
        };
        for r in rooms.children() {
            let name = self
                .labels
                .get(r.text(c"type"))
                .map_or(c"Unspecified", CString::as_c_str);
            let interior = area_label(r.num(c"interior"), self.units);
            let standard = area_label(r.num(c"standard"), self.units);
            out.row([
                r.text(c"name"),
                name,
                r.text(c"dims"),
                &interior,
                if !copying && r.is(c"kind", c"open-below") {
                    c""
                } else {
                    &standard
                },
                answer(r.num(c"living") > 0.),
                answer(r.num(c"conditioned") > 0.),
            ])?;
        }
        Some(())
    }

    fn text(&self) -> Option<CString> {
        let mut out = TabbedReport::default();
        self.floor_rows(AreaOutput::Text(&mut out))?;
        for floor in self.floors().children() {
            self.room_rows(floor, AreaOutput::Text(&mut out))?;
        }
        out.finish()
    }
    fn show_floor(&mut self, window: DialogWindow, grid: ReportList, i: i32) -> Option<()> {
        self.level = i;
        let redraw = grid.refill()?;
        let floor = self.floors().at(i);
        let count = floor.field(c"rooms").count();
        if floor.is_null() {
            window.child_text(15, wide_str!("Select a floor to see individual rooms."));
        } else {
            let name = wide_label::<512>(floor.text(c"name"));
            let mut title = [0u16; 640];
            write_units(&mut title, &name);
            let suffix = if count == 1 { "" } else { "s" };
            append_wide(&mut title, &format!("   ({count} room{suffix})"));
            window.child_text(15, &title);
            self.room_rows(floor, AreaOutput::List(grid))?;
        }
        if count > 0 {
            grid.select(0);
        }
        window.enable_child(1, count > 0);
        std::mem::drop(redraw);
        Some(())
    }

    fn select(&mut self, window: DialogWindow, rooms: ReportList) {
        let Some(index) = rooms.selected() else {
            return;
        };
        let row = self.floors().at(self.level).field(c"rooms").at(index);
        if !row.is_null() {
            self.choice = Some(row.point(c"at"));
            window.end(true);
        }
    }

    unsafe fn message(&mut self, window: DialogWindow, msg: u32, wp: u64, lp: i64) -> i64 {
        if !matches!(msg, 272 | 273 | 5 | 36 | 78) {
            return 0;
        }
        if msg == 273 && wp as u16 == 2 {
            window.end_with(2);
            return 1;
        }
        // SAFETY: resource 235 owns both standard list views.
        let (Some(floors), Some(rooms)) = (unsafe { ReportList::attach(window, 10) }, unsafe {
            ReportList::attach(window, 11)
        }) else {
            if msg == 272 {
                window.end(false);
            }
            return 0;
        };
        if msg == 272 {
            static ANCHORS: [DialogAnchor; 8] = [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 11,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 14,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 15,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 16,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 12,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
            ];
            self.layout = unsafe { dialog_layout(window.handle, &ANCHORS) };
            floors.configure();
            rooms.configure();
            Self::columns(floors, rooms);
            if self.floor_rows(AreaOutput::List(floors)).is_none() {
                window.end(false);
                return 0;
            }
            floors.select(self.level);
            if self.show_floor(window, rooms, self.level).is_none() {
                window.end(false);
                return 0;
            }
            floors.focus();
            return 0;
        }
        if unsafe { resize_dialog(window.handle, self.layout, msg, wp, lp) } {
            if msg == 5 {
                Self::columns(floors, rooms);
            }
            return 1;
        }
        if msg == 78 {
            if let Some(ReportEvent::Changed) = unsafe { floors.event(wp, lp) } {
                if let Some(i) = floors.selected() {
                    if i != self.level && self.show_floor(window, rooms, i).is_none() {
                        window.end(false);
                    }
                }
            } else {
                match unsafe { rooms.event(wp, lp) } {
                    Some(ReportEvent::Changed) => {
                        window.enable_child(1, rooms.selected().is_some())
                    }
                    Some(ReportEvent::Return | ReportEvent::Click { twice: true, .. }) => {
                        self.select(window, rooms)
                    }
                    _ => {}
                }
            }
            return 0;
        }
        if msg != 273 {
            return 0;
        }
        match wp as u16 {
            12 => {
                // SAFETY: text is independent of the editor. The clipboard
                // takes ownership of its block only on success.
                let ok = self
                    .text()
                    .and_then(|s| ClipboardBlock::text(&s))
                    .is_some_and(|block| {
                        window.is_live() && unsafe { block.give_to(window.handle) }
                    });
                window.child_text(
                    16,
                    if ok {
                        wide_str!("Copied the area summary for all floors.")
                    } else {
                        wide_str!("Could not copy the area summary.")
                    },
                );
                1
            }
            1 => {
                self.select(window, rooms);
                1
            }
            _ => 0,
        }
    }
}

/// # Safety
/// The drawing and detected floor graph are live on the editor thread.
/// No floor, room or shape reference survives a native view or tool change.
#[no_mangle]
pub unsafe extern "C" fn show_area_summary() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let stamp = RoomTarget::stamp(drawing);
    let report = AreaReport::new(
        unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        app().level.get(),
    );
    let (result, report) = unsafe { run_form(app().main.get(), 235, report, AreaReport::message) };
    let Some(point) = report.choice else {
        return;
    };
    let same = |mark: DrawingMark| {
        mark.current() && RoomTarget::stamp(unsafe { PlanRef::from_raw(plan()) }) == stamp
    };
    if result != 1 || !view.current() || !same(mark) {
        return;
    }
    unsafe {
        show_view(PLAN_VIEW);
    }
    if app().view.get() != PLAN_VIEW || !same(mark.on_floor(app().level.get())) {
        return;
    }
    if report.level != app().level.get() {
        unsafe {
            change_floor(report.level);
        }
    }
    let destination = mark.on_floor(report.level);
    if !same(destination) || app().view.get() != PLAN_VIEW {
        return;
    }
    if unsafe { FaceView::from_raw(app().faces.as_ptr()) }.room_at(point) < 0 {
        return;
    }
    let target = ViewMark::capture();
    unsafe {
        set_tool(SELECT_TOOL);
    }
    if !same(destination) || !target.current() || app().tool.get() != SELECT_TOOL {
        return;
    }
    unsafe {
        remember_zoom();
    }
    if !same(destination) || !target.current() {
        return;
    }
    let faces = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    let index = faces.room_at(point);
    if index < 0 {
        return;
    }
    let b = ring_bounds(faces.corners(index));
    if !b.valid {
        return;
    }
    let scale = 0.8
        * fmin(
            f64::from(app().width.get()) / fmax(1., b.hi.x - b.lo.x),
            f64::from(app().height.get()) / fmax(1., b.hi.y - b.lo.y),
        );
    app().center.set(mul(add(b.lo, b.hi), 0.5));
    app().zoom.set(clamp(scale, 0.002, 80.));
    unsafe {
        select_one(room_reference(index));
        redraw();
        update_ui();
    }
}

fn has_room_ceiling(profiles: RoomProfiles, tag: PlanRef) -> bool {
    !tag.field(c"ceiling").is(c"type", c"none")
        && !choice_listed(c"attic|exterior", profiles.kind(tag))
}

fn ceiling_limit(
    library: PlanRef,
    drawing: PlanRef,
    faces: FaceView,
    index: i32,
    level: i32,
) -> f64 {
    let Some(room) = faces.room(index) else {
        return f64::INFINITY;
    };
    let levels = drawing.field(c"levels");
    let lower = levels.at(level);
    let upper = levels.at(level.saturating_add(1));
    if upper.is_null() || lower.is_null() {
        return f64::INFINITY;
    }
    let top = upper.num(c"elevation") - lower.num(c"elevation") - upper.num(c"floorThickness");
    let graph = DetectedFaces::new(drawing, upper.id());
    let profiles = RoomProfiles::new(library, library, drawing);
    let mut limit = f64::INFINITY;
    let tags = drawing.field(c"roomTags");
    for (i, above) in graph.rooms().iter().enumerate() {
        let tag = tags.resolve_child(above.tag);
        if profiles.kind(tag) != c"open-below"
            && rings_overlap(room.label, faces.corners(index), graph.corners(i))
        {
            limit = fmin(limit, top + fmin(0., floor_adjustment(tag)));
        }
    }
    limit
}

#[derive(Copy, Clone)]
struct Plate {
    wall: i32,
    a: f64,
    b: f64,
}

fn round_height(x: f64) -> f64 {
    return round(x * 1000.0f64) / 1000.0f64;
}

// Pivot about the high end until the whole stretch alongside this room clears the ceiling.

fn raise_rake(plate: &mut Plate, whole: f64, lo: f64, hi: f64, target: f64) {
    let Plate { a, b, .. } = *plate;
    if whole < 0.001 {
        return;
    }
    let s = clamp((if b > a { lo } else { hi }) / whole, 0.0, 1.0);
    if a + (b - a) * s >= target - 0.001 {
        return;
    }
    if target >= fmax(a, b) - 0.001 {
        plate.a = round_height(target);
        plate.b = plate.a;
    } else if b > a {
        plate.a = round_height((target - b * s) / (1.0 - s));
    } else {
        plate.b = round_height((target - a * (1.0 - s)) / s);
    }
}

/// Validate the complete set of walls and openings before changing the
/// first wall. The result lists neighboring ceilings that would otherwise
/// have moved with the wall.
fn adjust_ceiling_walls(
    library: PlanRef,
    drawing: &mut PlanEdit,
    faces: FaceView,
    index: i32,
    level: i32,
    height: f64,
) -> Option<Vec<(i32, f64)>> {
    let profiles = RoomProfiles::new(library, library, drawing.view());
    let tags = drawing.view().field(c"roomTags");
    let fallback = drawing
        .view()
        .field(c"levels")
        .at(level)
        .number(c"height", 96.);
    let mut prior = Vec::with_capacity(faces.rooms().len());
    for (i, room) in faces.rooms().iter().enumerate() {
        let tag = tags.resolve_child(room.tag);
        if !room.tag.is_null() && tag.is_null() {
            return None;
        }
        prior.push(if i as i32 == index || !has_room_ceiling(profiles, tag) {
            0.
        } else {
            ceiling_for_room(drawing.view(), faces, i as i32, fallback)
        });
    }
    let plates = raised_plates(library, drawing.view(), faces, index, height, &prior)?;
    for plate in plates {
        let mut walls = drawing.field(c"walls");
        let mut wall = walls.at(plate.wall);
        wall.set_number(c"height", plate.a);
        if plate.a != plate.b {
            wall.set_number(c"heightB", plate.b);
        } else {
            wall.unset(c"heightB");
        }
    }
    let mut keep = Vec::new();
    let tags = drawing.view().field(c"roomTags");
    for (i, &before) in prior.iter().enumerate() {
        if before <= 0. {
            continue;
        }
        let room = faces.room(i as i32)?;
        if tags
            .resolve_child(room.tag)
            .field(c"ceiling")
            .has(c"height")
        {
            continue;
        }
        if (ceiling_for_room(drawing.view(), faces, i as i32, fallback) - before).abs() > 0.001 {
            keep.push((i as i32, before));
        }
    }
    Some(keep)
}

/// New heights for the walls around a room. None when a locked wall would
/// have to move or an opening would no longer fit. Nothing is changed yet.
fn raised_plates(
    library: PlanRef,
    drawing: PlanRef,
    faces: FaceView<'_>,
    index: i32,
    height: f64,
    prior: &[f64],
) -> Option<Vec<Plate>> {
    let ops = drawing.field(c"openings");
    let walls = drawing.field(c"walls");
    let mut plates: Vec<Plate> = Vec::new();
    for side in faces.boundary(index) {
        let w = side.wall;
        let slot = walls.child_index(w)?;
        let wall = walls.at(slot);
        if is_low_wall(wall) || plates.iter().any(|p| p.wall == slot) {
            continue;
        }
        let whole = length(wall.direction());
        let a = wall.num(c"height");
        let b = wall.number(c"heightB", a);
        let mut plate = Plate { wall: slot, a, b };
        let mut h = height;
        let mut lo = f64::INFINITY;
        let mut hi = 0.0;
        for e in faces.edges.iter().filter(|e| e.wall == w) {
            if e.left == index || e.right == index {
                let x = dist(wall.point(c"a"), e.a);
                let y = dist(wall.point(c"a"), e.b);
                lo = fmin(lo, fmin(x, y));
                hi = fmax(hi, fmax(x, y));
            }
            for room in [e.left, e.right] {
                if room >= 0 {
                    h = fmax(h, *prior.get(room as usize)?);
                }
            }
        }
        if fabs(a - b) > 0.001 {
            raise_rake(&mut plate, whole, lo, hi, height);
        } else {
            plate.a = round_height(h);
            plate.b = plate.a;
        }
        let moved = (plate.a - a).abs() >= 0.0001 || (plate.b - b).abs() >= 0.0001;
        if group_locked(library, drawing, c"walls", wall) {
            if moved {
                return None;
            }
            continue;
        }
        plates.push(plate);
        if !moved {
            continue;
        }
        for o in ops.children().filter(|o| o.is(c"wallId", wall.id())) {
            // Check the corner of the opening under the lower end.
            let low = if plate.a < plate.b { -1.0 } else { 1.0 };
            let x = o.num(c"offset") + (low * o.num(c"width")) / 2.0;
            let top = plate.a + (plate.b - plate.a) * clamp(x / fmax(0.001, whole), 0.0, 1.0);
            if o.num(c"sill") + o.num(c"height") > top + 0.01 {
                return None;
            }
        }
    }
    Some(plates)
}

struct CeilingRequest {
    level: i32,
    level_id: CString,
    index: i32,
    height: f64,
    adjust: bool,
    limited: bool,
}

impl CeilingRequest {
    fn prepare(
        library: PlanRef,
        drawing: PlanRef,
        faces: FaceView,
        index: i32,
        kind: &CStr,
        height: f64,
    ) -> Option<Self> {
        if height != 0. && !(24.0..=600.0).contains(&height) {
            return None;
        }
        let room = faces.room(index)?;
        let first = faces.boundary(index).next()?;
        let wall = drawing.field(c"walls").resolve_child(first.wall);
        if wall.is_null() {
            return None;
        }
        let levels = drawing.field(c"levels");
        let level = levels.id_index(wall.text(c"levelId"))?;
        let level_id = levels.at(level).id().to_owned();
        let tag = drawing.field(c"roomTags").resolve_child(room.tag);
        if !room.tag.is_null() && tag.is_null() {
            return None;
        }
        let spec = tag.field(c"ceiling");
        let shape = if kind.is_empty() {
            spec.text(c"type")
        } else {
            kind
        };
        let use_type = RoomProfiles::new(library, library, drawing).kind(tag);
        let fitted =
            height != 0. && shape != c"none" && !choice_listed(c"exterior|attic", use_type);
        let cap = if fitted {
            ceiling_limit(library, drawing, faces, index, level)
        } else {
            f64::INFINITY
        };
        if cap < 24. {
            return None;
        }
        Some(Self {
            level,
            level_id,
            index,
            height: height.min(cap),
            limited: height > cap,
            adjust: fitted && spec.option(c"adjustWalls", true),
        })
    }
    /// # Safety
    /// The graph is a live editable result from this drawing. No
    /// callback can run during the wall and room changes.
    unsafe fn apply(
        self,
        library: PlanRef,
        mut drawing: PlanEdit,
        faces: *mut Faces,
        kind: &CStr,
    ) -> Option<()> {
        if self.adjust {
            let keep = adjust_ceiling_walls(
                library,
                &mut drawing,
                unsafe { FaceView::from_raw(faces) },
                self.index,
                self.level,
                self.height,
            )?;
            // Release the entire graph view before attaching saved tags.
            for (index, before) in keep {
                let slot = unsafe { bind_room(faces, index, &self.level_id, &mut drawing) }?;
                let mut tags = drawing.field(c"roomTags");
                let mut tag = tags.at(slot);
                tag.default_object(c"ceiling");
                let mut spec = tag.field(c"ceiling");
                if !spec.view().has(c"type") {
                    spec.set_text(c"type", c"flat");
                }
                spec.set_number(c"height", before);
            }
        }
        let slot = unsafe { bind_room(faces, self.index, &self.level_id, &mut drawing) }?;
        let mut tags = drawing.field(c"roomTags");
        let mut tag = tags.at(slot);
        let mut spec = tag.ensure_object(c"ceiling");
        if !kind.is_empty() {
            spec.set_text(c"type", kind);
        }
        if self.height != 0. {
            spec.set_number(c"height", self.height);
        }
        Some(())
    }
}

/// # Safety
/// A graph supplied by the caller must stay allocated and exclusive
/// through the call. The editor owns its own graph and can rebuild it
/// during the warning, so no slice or drawing reference crosses it.
unsafe fn change_room_ceiling(faces: *mut Faces, index: i32, kind: &CStr, height: f64) -> bool {
    if !editor_available() || faces.is_null() {
        return false;
    }
    let (library, drawing, graph) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            FaceView::from_raw(faces),
        )
    };
    let Some(request) = CeilingRequest::prepare(library, drawing, graph, index, kind, height)
    else {
        return false;
    };
    if request.limited && !app().main.get().is_null() && !visiting_specs() {
        let Some(mark) = DrawingMark::capture() else {
            return false;
        };
        let view = ViewMark::capture();
        let stamp = drawing.stamp(0);
        let original = unsafe { faces.read() };
        let _guard = EditorGuard::enter();
        unsafe {
            notice(wide_ptr!(
                "The ceiling stops at the underside of the floor above."
            ));
        }
        if !mark.current() || !view.current() {
            return false;
        }
        let current = unsafe { faces.read() };
        if original.room != current.room
            || original.n != current.n
            || original.edge != current.edge
            || original.edges != current.edges
            || unsafe { PlanRef::from_raw(plan()) }.stamp(0) != stamp
        {
            return false;
        }
    }
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
        )
    };
    unsafe { request.apply(library, drawing, faces, kind) }.is_some()
}

/// # Safety
/// Supply the editor's active graph or an independent live result of
/// detection for this drawing. A terminated type may belong to the tag.
#[no_mangle]
pub unsafe extern "C" fn set_room_ceiling(
    faces: *mut Faces,
    index: i32,
    type_: *mut i8,
    height: f64,
) -> bool {
    if !editor_available() || type_.is_null() || faces.is_null() {
        return false;
    }
    let kind = unsafe { CStr::from_ptr(type_) }.to_owned();
    unsafe { change_room_ceiling(faces, index, &kind, height) }
}

const CEILING_TYPES: [&CStr; 6] = [
    c"flat",
    c"vaulted",
    c"cathedral",
    c"tray",
    c"coffered",
    c"none",
];

fn ceiling_kind(tag: PlanRef) -> i32 {
    let spec = tag.field(c"ceiling");
    let index = CEILING_TYPES.iter().position(|kind| spec.is(c"type", kind));
    FLAT_CEILING + index.unwrap_or(0) as i32
}

#[derive(PartialEq, Eq)]
struct SelectedRoom {
    identity: *mut Json,
    index: i32,
    kind: i32,
}

fn ceiling_selection(
    library: PlanRef,
    drawing: PlanRef,
    refs: PlanRef,
    faces: FaceView,
) -> Vec<SelectedRoom> {
    let tags = drawing.field(c"roomTags");
    let temporary = refs.field(c"roomTags");
    (0..app().selection_len())
        .filter_map(|i| {
            let identity = app().selection_at(i as i32);
            let stored = tags.resolve_child(identity);
            let (tag, index) = if !stored.is_null() {
                let i = faces.rooms().iter().position(|r| r.tag == identity)?;
                (stored, i as i32)
            } else {
                let tmp = temporary.resolve_child(identity);
                if tmp.is_null() {
                    return None;
                }
                (tmp, faces.room_at(tmp.point(c"at")))
            };
            (index >= 0 && tag.has(c"at") && can_edit_ceiling(library, drawing, tag)).then_some(
                SelectedRoom {
                    identity,
                    index,
                    kind: ceiling_kind(tag),
                },
            )
        })
        .collect()
}

fn common_ceiling(rows: &[SelectedRoom]) -> i32 {
    let Some(first) = rows.first() else {
        return 0;
    };
    if rows.iter().all(|row| row.kind == first.kind) {
        first.kind
    } else {
        -1
    }
}

/// # Safety
/// The current room graph and selected tag collections are readable
/// on this thread. The returned identities are for comparison only.
unsafe fn active_ceilings() -> Vec<SelectedRoom> {
    if !editor_available() {
        return Vec::new();
    }
    unsafe {
        ceiling_selection(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().room_refs.get()),
            FaceView::from_raw(app().faces.as_ptr()),
        )
    }
}

pub(crate) fn ceiling_action(
    library: PlanRef,
    drawing: PlanRef,
    refs: PlanRef,
    faces: FaceView,
) -> i32 {
    common_ceiling(&ceiling_selection(library, drawing, refs, faces))
}

/// # Safety
/// Called with the editor's current graph. Zero means no editable room
/// and minus one means the selected rooms have different ceiling types.
#[no_mangle]
pub unsafe extern "C" fn selected_ceiling() -> i32 {
    if !editor_available() {
        return 0;
    }
    unsafe {
        ceiling_action(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().room_refs.get()),
            FaceView::from_raw(app().faces.as_ptr()),
        )
    }
}

fn unlocked_planes(library: PlanRef, drawing: PlanRef) -> Vec<i32> {
    let planes = drawing.field(c"ceilingPlanes");
    (0..planes.count())
        .filter(|&i| !group_locked(library, drawing, c"ceilingPlanes", planes.at(i)))
        .collect()
}

pub(crate) fn editable_ceilings(library: PlanRef, drawing: PlanRef) -> bool {
    drawing
        .field(c"ceilingPlanes")
        .children()
        .any(|item| !group_locked(library, drawing, c"ceilingPlanes", item))
}

/// # Safety
/// The active drawing and catalog are readable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn can_delete_ceilings() -> bool {
    if !editor_available() {
        return false;
    }
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    editable_ceilings(library, drawing)
}

pub(crate) fn plane_outline(plane: PlanRef<'_>) -> [V; 4] {
    let a = plane.point(c"a");
    let b = plane.point(c"b");
    let depth = mul(unit(plane.point(c"up")), plane.num(c"depth"));
    [a, b, add(b, depth), add(a, depth)]
}

#[no_mangle]
pub unsafe extern "C" fn ceiling_corners(plane: *mut Json, q: *mut V) {
    if !q.is_null() {
        // SAFETY: the native caller supplies four writable points.
        let points = plane_outline(unsafe { PlanRef::from_raw(plane) });
        unsafe {
            q.cast::<[V; 4]>().write(points);
        }
    }
}

fn can_edit_ceiling(library: PlanRef, drawing: PlanRef, tag: PlanRef) -> bool {
    let layer = assigned_layer(drawing, c"roomTags", tag, Some(c"rooms")).unwrap_or(c"rooms");
    !drawing.field(c"layerLocks").flag(layer) && !group_locked(library, drawing, c"roomTags", tag)
}

fn below_plane(library: PlanRef, drawing: PlanRef, faces: FaceView, outline: &[V; 4]) -> Vec<i32> {
    let profiles = RoomProfiles::new(library, library, drawing);
    let tags = drawing.field(c"roomTags");
    faces
        .rooms()
        .iter()
        .enumerate()
        .filter_map(|(i, room)| {
            let tag = tags.resolve_child(room.tag);
            ((room.tag.is_null() || !tag.is_null())
                && contains(outline, room.label)
                && has_room_ceiling(profiles, tag)
                && !tag.field(c"ceiling").is(c"type", c"cathedral")
                && can_edit_ceiling(library, drawing, tag))
            .then_some(i as i32)
        })
        .collect()
}

/// # Safety
/// The drawing and current graph are writable on the editor thread.
/// Release the read views before any saved tags are attached.
unsafe fn switch_below(outline: &[V; 4]) {
    let (library, drawing, faces) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            FaceView::from_raw(app().faces.as_ptr()),
        )
    };
    let indices = below_plane(library, drawing, faces, outline);
    for index in indices {
        let tag = unsafe { stored_room(index) };
        if tag.is_null() {
            continue;
        }
        let mut row = unsafe { PlanEdit::from_raw(tag) };
        let mut spec = row.ensure_object(c"ceiling");
        spec.set_text(c"type", c"cathedral");
        spec.unset(c"followRoof");
    }
}

struct CeilingEdit {
    initial: json::Owned,
    row: DrawingRow,
    view: ViewMark,
    inside: f64,
}

fn reverse_plane(mut plane: PlanEdit) {
    if plane.view().flag(c"reverse") {
        let up = plane.view().point(c"up");
        plane.set_point(c"up", mul(up, -1.));
    }
    plane.unset(c"reverse");
}

fn ceiling_readouts(drawing: PlanRef, plane: PlanRef, base: f64, rooms: usize) -> [CString; 3] {
    let inside = plane.number(c"_inside", base);
    let pitch = plane.num(c"pitch");
    let degrees = atan(pitch / 12.) * 180. / std::f64::consts::PI;
    let ridge = inside + (pitch * plane.num(c"depth")) / 12.;
    [
        CString::new(format!("{degrees:.1} degrees")).unwrap_or_default(),
        CString::new(plan_length_text(drawing, ridge).as_bytes()).unwrap_or_default(),
        CString::new(format!(
            "{rooms} room{} with a flat ceiling",
            if rooms == 1 { "" } else { "s" }
        ))
        .unwrap_or_default(),
    ]
}

unsafe extern "C" fn ceiling_edit_values(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(edit) = InspectorContext::<CeilingEdit>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    let Some(mut next) = ui.draft(edit.initial.view()) else {
        return;
    };
    reverse_plane(next.edit());
    if !edit.view.current() {
        return;
    }
    // SAFETY: read the current graph and drawing on the editor thread.
    // The readouts are independent before any control refresh.
    let (library, drawing, faces) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            FaceView::from_raw(app().faces.as_ptr()),
        )
    };
    if edit.row.locate(drawing).is_none() {
        return;
    }
    let count = below_plane(library, drawing, faces, &plane_outline(next.view())).len();
    let [angle, ridge, rooms] = ceiling_readouts(drawing, next.view(), edit.inside, count);
    ui.readout(c"_angle", &angle);
    ui.readout(c"_ridge", &ridge);
    ui.readout(c"_flat", &rooms);
    ui.enable(c"_switch", count > 0);
}

fn ceiling_fields(drawing: PlanRef, plane: PlanRef, elev: f64, h: f64) -> InspectorFields {
    let baseline = CString::new(plan_length_text(drawing, length(plane.direction())).as_bytes())
        .unwrap_or_default();
    let mut fields = InspectorFields::default();
    fields
        .add(wide_str!("Plane"), c"pitch", wide_str!("Pitch"), ROOF_PITCH)
        .range(6., 0., 24.);
    fields
        .add(
            wide_str!("Plane"),
            c"_angle",
            wide_str!("Angle"),
            READ_FIELD,
        )
        .options(c"");
    fields
        .add(
            wide_str!("Plane"),
            c"_inside",
            wide_str!("Height inside wall"),
            DISTANCE,
        )
        .range(h, elev + 12., elev + 1200.);
    fields
        .add(
            wide_str!("Plane"),
            c"_ridge",
            wide_str!("Ridge height"),
            READ_FIELD,
        )
        .options(c"");
    fields
        .add(
            wide_str!("Plane"),
            c"depth",
            wide_str!("Horizontal depth"),
            POSITIVE,
        )
        .range(120., 6., 10000000.);
    fields
        .add(
            wide_str!("Plane"),
            c"_baseline",
            wide_str!("Baseline length"),
            READ_FIELD,
        )
        .options(&baseline);
    fields.add(
        wide_str!("Plane"),
        c"reverse",
        wide_str!("Reverse direction"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Plane"),
            c"_flat",
            wide_str!("Rooms below"),
            READ_FIELD,
        )
        .options(c"");
    fields.add(
        wide_str!("Plane"),
        c"_switch",
        wide_str!("Turn off flat ceilings below"),
        CHECK_BOX,
    );
    fields
}

fn finish_plane(mut draft: PlanEdit, elev: f64) -> Option<[V; 4]> {
    reverse_plane(draft.reborrow());
    if draft.view().has(c"_inside") {
        draft.set_number(c"height", draft.view().num(c"_inside") - elev);
    }
    draft.unset(c"_inside");
    let switch = draft.view().flag(c"_switch");
    draft.unset(c"_switch");
    switch.then(|| plane_outline(draft.view()))
}

/// # Safety
/// The active drawing and graph belong to the editor on this thread.
/// The plane identity is never dereferenced across the modal loop.
unsafe fn plane_settings(identity: *mut Json) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(row) = DrawingRow::capture(drawing, c"ceilingPlanes", identity) else {
        return false;
    };
    let plane = drawing.field(c"ceilingPlanes").resolve_child(identity);
    let Some(initial) = plane.duplicate() else {
        return false;
    };
    let Some(mut draft) = plane.duplicate() else {
        return false;
    };
    let elev = drawing
        .field(c"levels")
        .at(app().level.get())
        .num(c"elevation");
    let inside = elev + plane.num(c"height");
    let mut fields = ceiling_fields(drawing, plane, elev, inside);
    let state = Rc::new(CeilingEdit {
        initial,
        row,
        inside,
        view: ViewMark::capture(),
    });
    let Some(callback) = InspectorContext::register(state.clone()) else {
        return false;
    };
    let options = Inspector {
        context: callback.token(),
        on_edit: Some(ceiling_edit_values),
        ..Default::default()
    };
    let _guard = EditorGuard::enter();
    if !unsafe {
        fields.edit_using(
            wide_str!("Ceiling Plane Specification"),
            &mut draft,
            options,
        )
    } || !state.view.current()
    {
        return false;
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(index) = row.locate(drawing.view()) else {
        return false;
    };
    let outline = finish_plane(draft.edit(), elev);
    if !drawing
        .field(c"ceilingPlanes")
        .at(index)
        .replace_contents(draft)
    {
        return false;
    }
    if let Some(outline) = outline {
        unsafe { switch_below(&outline) };
    }
    true
}

fn room_wall_material<'a>(lookup: SurfaceLookup<'a>, faces: FaceView, index: i32) -> &'a CStr {
    let mut common = None;
    let walls = lookup.plan.field(c"walls");
    for edge in faces.boundary(index) {
        let wall = walls.resolve_child(edge.wall);
        if wall.is_null() || wall.is(c"kind", c"divider") {
            continue;
        }
        let paint = room_paint(lookup, faces, edge, edge.right == index);
        if common.is_some_and(|value| value != paint) {
            return c"_mixed";
        }
        common = Some(paint);
    }
    common.unwrap_or(c"")
}

fn room_finishes(
    lookup: SurfaceLookup,
    catalog: PlanRef,
    faces: FaceView,
    index: i32,
    mut defaults: PlanEdit,
) -> json::Owned {
    let mut mats = material_choices(lookup.library, catalog, lookup.plan);
    for (id, label) in [
        (c"", c"Use default material"),
        (c"_mixed", c"Multiple materials (no change)"),
    ] {
        let mut row = json::Owned::empty_object();
        row.edit().set_text(c"label", label);
        row.edit().set_text(c"hint", c"");
        row.edit().set_text(c"id", id);
        mats.edit().append_owned(row);
    }
    let tag = faces.room(index).map_or(PlanRef::empty(), |room| {
        lookup.plan.field(c"roomTags").resolve_child(room.tag)
    });
    defaults.set_text(c"_wallMaterial", room_wall_material(lookup, faces, index));
    defaults.set_text(c"_floorMaterial", lookup.override_for(tag, c"floor"));
    defaults.set_text(c"_ceilingMaterial", lookup.override_for(tag, c"ceiling"));
    mats
}

/// A wall may face several rooms on the same side. Resolve the selected
/// face against the plan before taking a mutable view of the paint map.
fn wall_paint_keys(
    library: PlanRef,
    drawing: PlanRef,
    faces: FaceView,
    index: i32,
) -> Option<Vec<CString>> {
    let tag = drawing
        .field(c"roomTags")
        .resolve_child(faces.room(index)?.tag);
    let walls = drawing.field(c"walls");
    let mut keys = Vec::new();
    for edge in faces.boundary(index) {
        let wall = walls.resolve_child(edge.wall);
        if wall.is_null() {
            return None;
        }
        if wall.is(c"kind", c"divider") || group_locked(library, drawing, c"walls", wall) {
            continue;
        }
        let left = edge.left == index;
        let name = several_rooms(faces.edges(), edge.wall, left).then_some(tag.id());
        let mut slot = [0; 128];
        if !write_wall_side(&mut slot, left, name) {
            return None;
        }
        keys.push(material_key(wall.id(), fixed_cstr(&slot))?);
    }
    Some(keys)
}

/// An empty choice restores the room type's finish. Copy its label
/// before recording that choice in the saved tag.
fn paint_surface(
    library: PlanRef,
    mut drawing: PlanEdit,
    tag: i32,
    slot: &CStr,
    choice: &CStr,
) -> bool {
    let owner = drawing.view().field(c"roomTags").at(tag);
    let Some(key) = material_key(owner.id(), slot) else {
        return false;
    };
    if !choice.is_empty() {
        set_material(&mut drawing.field(c"materials"), &key, choice);
        return true;
    }
    let kind = owner.text(c"type").to_owned();
    let profiles = RoomProfiles::new(library, library, drawing.view());
    let edit = profiles.edits.field(&kind);
    let source = if edit.has(slot) {
        edit
    } else {
        profiles.find(profiles.types, &kind)
    };
    let material = source.text(slot).to_owned();
    let mut tags = drawing.field(c"roomTags");
    let mut room = tags.at(tag);
    let mut applied = room.ensure_object(c"typeApplied");
    applied.set_text(
        c"type",
        if kind.is_empty() {
            c"unspecified"
        } else {
            &kind
        },
    );
    set_material(&mut applied, slot, &material);
    set_material(&mut drawing.field(c"materials"), &key, &material);
    true
}

fn room_paint_changes(
    library: PlanRef,
    catalog: PlanRef,
    mut drawing: PlanEdit,
    faces: FaceView,
    index: i32,
    mut edits: PlanEdit,
) -> bool {
    let Some(tag) = faces
        .room(index)
        .and_then(|room| drawing.view().field(c"roomTags").child_index(room.tag))
    else {
        return false;
    };
    for (key, slot) in [
        (c"_floorMaterial", Some(c"floor")),
        (c"_ceilingMaterial", Some(c"ceiling")),
        (c"_wallMaterial", None),
    ] {
        if !edits.view().has(key) {
            continue;
        }
        let choice = edits.view().text(key);
        if choice != c"_mixed" {
            if !choice.is_empty()
                && !install_named_finish(drawing.reborrow(), library, catalog, choice)
            {
                return false;
            }
            if let Some(slot) = slot {
                if !paint_surface(library, drawing.reborrow(), tag, slot, choice) {
                    return false;
                }
            } else {
                let Some(keys) = wall_paint_keys(library, drawing.view(), faces, index) else {
                    return false;
                };
                let mut materials = drawing.field(c"materials");
                for key in keys {
                    set_material(&mut materials, &key, choice);
                }
            }
        }
        edits.unset(key);
    }
    true
}

fn room_dimensions_edit(
    mut draft: PlanEdit,
    tag: PlanRef,
    center: V,
    height: f64,
    base: f64,
) -> bool {
    if draft.view().has(c"_floorElevation") {
        let offset = round((draft.view().num(c"_floorElevation") - base) * 1000.) / 1000.;
        draft
            .ensure_object(c"structure")
            .set_number(c"floorOffset", offset);
        draft.unset(c"_floorElevation");
    }
    if draft.view().flag(c"_resetFinish") {
        draft.field(c"structure").unset(c"floorFinish");
    }
    let off = floor_adjustment(draft.view());
    let floor_finish = draft
        .view()
        .field(c"structure")
        .number(c"floorFinish", 0.75);
    if draft.view().flag(c"_resetCeilingFinish") {
        draft.field(c"ceiling").unset(c"finish");
    } else if draft.view().has(c"_resetCeilingFinish")
        && !draft.view().field(c"ceiling").has(c"finish")
    {
        draft.ensure_object(c"ceiling").set_number(c"finish", 0.5);
    }
    let ceiling = draft.view().field(c"ceiling");
    let finish = ceiling.number(c"finish", 0.5);
    // More specific measurements take precedence when several were
    // entered in the same edit.
    let next = if draft.view().has(c"_finished") {
        Some(draft.view().num(c"_finished") + off + finish)
    } else if draft.view().has(c"_rough") {
        Some(draft.view().num(c"_rough") + off - floor_finish)
    } else if draft.view().has(c"_ceilingElevation") {
        Some(draft.view().num(c"_ceilingElevation") - base)
    } else if !draft.view().option(c"followHeight", true) {
        Some(ceiling.number(c"height", height))
    } else {
        None
    };
    if draft.view().has(c"_flat") {
        let flat = draft.view().flag(c"_flat");
        let mut ceiling = draft.ensure_object(c"ceiling");
        ceiling.set_text(c"type", if flat { c"flat" } else { c"cathedral" });
        if !flat {
            ceiling.set_flag(c"followRoof", true);
        }
    }
    if let Some(value) = next {
        if !(24.0..=600.0).contains(&value) {
            return false;
        }
        draft.ensure_object(c"ceiling").set_number(c"height", value);
    }
    for key in [c"_rough", c"_finished", c"_ceilingElevation", c"_flat"] {
        draft.unset(key);
    }
    let old = tag.field(c"labelSpec");
    let mut spec = draft.field(c"labelSpec");
    let absolute = spec.view().flag(c"absolute");
    if absolute != old.flag(c"absolute") {
        let mut pos = spec.view().xy();
        let sign = if absolute { 1. } else { -1. };
        if pos.x == old.num(c"x") {
            pos.x += sign * center.x;
        }
        if pos.y == old.num(c"y") {
            pos.y += sign * center.y;
        }
        spec.set_xy(pos);
    }
    true
}

/// # Safety
/// The caller owns the complete room draft and is on the editor thread.
/// Nested editors only receive lists from that detached draft.
unsafe fn room_finish_edit(draft: &mut json::Owned, old: &CStr, target: &RoomTarget) -> bool {
    if !draft.view().is(c"type", old) || draft.view().is(c"_roomMoldings", c"default") {
        reset_type_moldings(&mut draft.edit());
    }
    if draft.view().is(c"_roomMoldings", c"edit") {
        // SAFETY: finish all reads of the live model before dispatch.
        let (library, drawing) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            )
        };
        let items = room_trim(library, drawing, draft.view());
        let Some(items) = (unsafe { edit_trim_items(app().main.get(), items, false, false) })
        else {
            return false;
        };
        if !unsafe { target.current() } {
            return false;
        }
        draft.edit().replace(c"moldingList", items);
        draft.edit().unset(c"moldings");
    }
    if draft.view().is(c"_roomCovers", c"edit") {
        let list = draft
            .edit()
            .require_array(c"wallCoverings")
            .view()
            .duplicate()
            .unwrap_or_else(json::Owned::empty_array);
        let Some(list) = (unsafe { edit_trim_items(app().main.get(), list, true, false) }) else {
            return false;
        };
        if !unsafe { target.current() } {
            return false;
        }
        draft.edit().replace(c"wallCoverings", list);
    } else if draft.view().is(c"_roomCovers", c"none") {
        draft.edit().unset(c"wallCoverings");
    }
    true
}

fn apply_room_label(mut tag: PlanEdit, mut draft: PlanEdit, profile: PlanRef, defaults: PlanRef) {
    for (reset, keys) in [
        (c"_labelPosition", &[c"x", c"y", c"angle", c"absolute"][..]),
        (c"_labelSize", &[c"size"][..]),
    ] {
        if draft.view().flag(reset) {
            for &key in keys {
                draft.field(c"labelSpec").unset(key);
                tag.field(c"labelSpec").unset(key);
            }
        }
    }
    if draft.view().flag(c"_labelParts") {
        draft.unset(c"labelOptions");
        tag.unset(c"labelOptions");
    } else if draft.view().has(c"labelOptions") {
        let mut options = draft.field(c"labelOptions");
        let mut saved = tag.field(c"labelOptions");
        for key in [c"name", c"area", c"dims", c"show"] {
            let baseline = key == c"show" || part_shown(PlanRef::empty(), profile, defaults, key);
            if options.view().has(key)
                && options.view().flag(key) == baseline
                && (!saved.view().has(key) || saved.view().flag(key) != baseline)
            {
                options.unset(key);
                saved.unset(key);
            }
        }
    }
    for key in [c"_labelSize", c"_labelPosition", c"_labelParts"] {
        draft.unset(key);
    }
}

pub(crate) struct RoomTarget {
    drawing: DrawingMark,
    view: ViewMark,
    index: i32,
    tag: *mut Json,
    center: V,
    stamp: u64,
}

impl RoomTarget {
    pub(crate) fn capture(drawing: PlanRef, faces: FaceView, index: i32) -> Option<Self> {
        let mark = DrawingMark::capture()?;
        if !mark.matches(drawing) {
            return None;
        }
        let room = faces.room(index)?;
        if !room.tag.is_null() && drawing.field(c"roomTags").child_index(room.tag).is_none() {
            return None;
        }
        Some(Self {
            drawing: mark,
            view: ViewMark::capture(),
            index,
            tag: room.tag,
            center: room.label,
            stamp: Self::stamp(drawing),
        })
    }

    pub(crate) fn stamp(drawing: PlanRef) -> u64 {
        [
            c"levels",
            c"walls",
            c"roomTags",
            c"materials",
            c"roomTypeEdits",
            c"settings",
            c"roofPlanes",
            c"skylights",
            c"dormers",
            c"gableLines",
            c"objectLayers",
            c"layerLocks",
        ]
        .into_iter()
        .fold(0, |seed, key| drawing.field(key).stamp(seed))
    }

    /// # Safety
    /// The active drawing and its current room graph can be read on this
    /// thread. Do not use a saved address to locate an earlier graph.
    pub(crate) unsafe fn current(&self) -> bool {
        if !self.drawing.current() || !self.view.current() {
            return false;
        }
        let (drawing, faces) = unsafe {
            (
                PlanRef::from_raw(plan()),
                FaceView::from_raw(app().faces.as_ptr()),
            )
        };
        let Some(room) = faces.room(self.index) else {
            return false;
        };
        room.tag == self.tag
            && room.label.x == self.center.x
            && room.label.y == self.center.y
            && (room.tag.is_null() || drawing.field(c"roomTags").child_index(room.tag).is_some())
            && Self::stamp(drawing) == self.stamp
    }
}

fn area_choices(full_height: bool, kind: PlanRef) -> (&'static CStr, &'static CStr) {
    let living = if full_height && kind.flag(c"living") {
        c"default=Room type default (included)|yes=Include in living area|no=Exclude from living area"
    } else {
        c"default=Room type default (excluded)|yes=Include in living area|no=Exclude from living area"
    };
    let conditioned = if kind.flag(c"conditioned") {
        c"default=Room type default (conditioned)|yes=Conditioned|no=Unconditioned"
    } else {
        c"default=Room type default (unconditioned)|yes=Conditioned|no=Unconditioned"
    };
    (living, conditioned)
}

fn area_rule(tag: PlanRef, key: &CStr) -> &'static CStr {
    if !tag.has(key) {
        c"default"
    } else if tag.flag(key) {
        c"yes"
    } else {
        c"no"
    }
}

fn apply_area_rule(draft: &mut PlanEdit, tag: &mut PlanEdit, rule: &CStr, key: &CStr) {
    if draft.view().is(rule, c"default") {
        draft.unset(key);
        tag.unset(key);
    } else if draft.view().has(rule) {
        draft.set_flag(key, draft.view().is(rule, c"yes"));
    }
    draft.unset(rule);
}

fn room_type_draft(drawing: PlanRef) -> json::Owned {
    let mut result = json::Owned::empty_object();
    for key in [
        c"settings",
        c"roomTypeEdits",
        c"roomTags",
        c"materials",
        c"customMaterials",
        c"textures",
    ] {
        result.edit().copy_field(drawing, key);
    }
    result
}

fn adopt_room_types(drawing: &mut PlanEdit, model: PlanRef) {
    for key in [
        c"roomTypeEdits",
        c"materials",
        c"customMaterials",
        c"textures",
    ] {
        let value = model.field(key);
        if drawing.view().field(key).stamp(0) != value.stamp(0) {
            if value.is_null() {
                drawing.unset(key);
            } else {
                drawing.copy_value(key, value);
            }
        }
    }
    let mut tags = drawing.field(c"roomTags");
    let next = model.field(c"roomTags");
    for i in 0..next.count().min(tags.view().count()) {
        let mut tag = tags.at(i);
        let row = next.at(i);
        if !row.is(c"id", tag.view().id()) || row.stamp(0) == tag.view().stamp(0) {
            continue;
        }
        for key in [c"type", c"moldingList", c"moldings", c"typeApplied"] {
            if row.has(key) {
                tag.copy_field(row, key);
            } else {
                tag.unset(key);
            }
        }
    }
}

struct RoomOptions {
    target: RoomTarget,
    types: InspectorChoices,
    initial: CString,
    full_height: bool,
    model: Cell<Option<json::Owned>>,
    managing: Cell<bool>,
    platform: Option<PlatformForm>,
}

/// The inspector owns the edit tree. Extract only the name and action
/// before opening another dialog, then look up the editor again.
unsafe extern "C" fn room_options(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<RoomOptions>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    if state.managing.get() {
        return;
    }
    if let Some(platform) = state.platform.as_ref() {
        platform.update(&ui);
    }
    let Some((mut kind, manage, changed)) = ui.edit(|mut edits| {
        let changed = edits.view().has(c"type");
        let kind = if changed {
            edits.view().text(c"type").to_owned()
        } else {
            state.initial.clone()
        };
        let manage = edits.view().flag(c"_types");
        if manage {
            edits.unset(c"_types");
        }
        (kind, manage, changed)
    }) else {
        return;
    };
    if manage {
        let _guard = TemporaryCell::new(&state.managing, true);
        if !unsafe { state.target.current() } {
            return;
        }
        let model = state
            .model
            .take()
            .unwrap_or_else(|| room_type_draft(unsafe { PlanRef::from_raw(plan()) }));
        let (Some(model), choice) = (unsafe { type_editor(h, Some(model), Some(&kind)) }) else {
            return;
        };
        if !ui.active() || !unsafe { state.target.current() } {
            return;
        }
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let fresh = available_room_types(library, model.view());
        let choice = choice.as_deref().unwrap_or(c"");
        let replace = !choice.is_empty() || fresh.view().find_id(&kind).is_null();
        state.model.set(Some(model));
        if !state.types.replace_entries(fresh) {
            return;
        }
        if replace {
            kind = if choice.is_empty() {
                c"unspecified".to_owned()
            } else {
                choice.to_owned()
            };
            ui.edit(|mut changes| changes.set_text(c"type", &kind));
        }
        ui.refresh(c"type");
    }
    if manage || changed {
        if let Some((living, conditioned)) = state
            .types
            .find(&kind, |row| area_choices(state.full_height, row))
        {
            ui.choice_labels(c"_living", living);
            ui.choice_labels(c"_conditioned", conditioned);
        }
    }
}

struct RoomInspector {
    state: Rc<RoomOptions>,
    draft: json::Owned,
    defaults: json::Owned,
    fields: InspectorFields,
    old_type: CString,
    height: f64,
    elevation: f64,
    floor_finish: f64,
}

impl RoomInspector {
    fn prepare(
        lookup: SurfaceLookup,
        catalog: PlanRef,
        faces: FaceView,
        index: i32,
        level_number: i32,
    ) -> Option<Self> {
        let drawing = lookup.plan;
        let target = RoomTarget::capture(drawing, faces, index)?;
        let library = lookup.library;
        let room = faces.room(index)?;
        let tag = drawing.field(c"roomTags").resolve_child(room.tag);
        let levels = drawing.field(c"levels");
        let level = levels.at(level_number);
        if level.is_null() {
            return None;
        }
        let mut draft = tag.duplicate().unwrap_or_else(json::Owned::empty_object);
        if !draft.view().has(c"type") {
            draft.edit().set_text(c"type", c"unspecified");
        }
        let initial = draft.view().text(c"type").to_owned();
        let old_type = if tag.text(c"type").is_empty() {
            c"unspecified".to_owned()
        } else {
            tag.text(c"type").to_owned()
        };
        let profiles = RoomProfiles::new(library, library, drawing);
        let h = ceiling_for_room(drawing, faces, index, level.num(c"height"));
        let elev = level.num(c"elevation");
        let off = floor_adjustment(tag);
        let floor_finish = tag.field(c"structure").number(c"floorFinish", 0.75);
        let ceil0 = tag.field(c"ceiling");
        let mut defaults = json::Owned::empty_object();
        let mats = InspectorChoices::new(room_finishes(
            lookup,
            catalog,
            faces,
            index,
            defaults.edit(),
        ));
        let label_type = profiles.edits.field(&initial);
        let label_defaults = drawing.settings().field(c"roomLabels");
        let corners = faces.corners(index);
        let unit = plan_units(drawing);
        let area = area_label(room.area, unit);
        let size = size_label(ring_dimensions(corners), unit);
        let length = |x| CString::new(plan_length_text(drawing, x).as_bytes()).unwrap_or_default();
        let perimeter = length(ring_perimeter(corners));
        let neighbor = |index: i32| {
            if (0..levels.count()).contains(&index) {
                length(levels.at(index).num(c"elevation"))
            } else {
                c"None".to_owned()
            }
        };
        let above = neighbor(level_number.saturating_add(1));
        let below = neighbor(level_number.saturating_sub(1));
        let walls = drawing.field(c"walls");
        let full_height = height_along_boundary(faces, index, level.num(c"height"), |wall| {
            walls.resolve_child(wall)
        }) >= 48.;
        let rows = available_room_types(library, drawing);
        let (living, conditioned) = area_choices(full_height, rows.view().find_id(&initial));
        let types = InspectorChoices::new(rows);
        defaults
            .edit()
            .set_text(c"_living", area_rule(tag, c"livingArea"));
        defaults
            .edit()
            .set_text(c"_conditioned", area_rule(tag, c"conditioned"));
        let mut fields = InspectorFields::default();
        fields
            .add(wide_str!("Room"), c"type", wide_str!("Room type"), CHOICE)
            .shared_items(&types);
        fields.add(
            wide_str!("Room"),
            c"name",
            wide_str!("Name (blank uses type)"),
            LABEL,
        );
        fields
            .add(
                wide_str!("Room"),
                c"_living",
                wide_str!("Living area"),
                CHOICE,
            )
            .options(living);
        fields
            .add(
                wide_str!("Room"),
                c"_conditioned",
                wide_str!("Conditioned space"),
                CHOICE,
            )
            .options(conditioned);
        fields
            .add(
                wide_str!("Room"),
                c"roofOver",
                wide_str!("Roof over this room"),
                CHECK_BOX,
            )
            .initial(f64::from(profiles.kind(tag) != c"exterior"));
        fields
            .add(
                wide_str!("Room"),
                c"_size",
                wide_str!("Interior dimensions"),
                READ_FIELD,
            )
            .options(&size);
        fields
            .add(
                wide_str!("Room"),
                c"_area",
                wide_str!("Interior area"),
                READ_FIELD,
            )
            .options(&area);
        fields
            .add(
                wide_str!("Room"),
                c"_perimeter",
                wide_str!("Perimeter"),
                READ_FIELD,
            )
            .options(&perimeter);
        fields
            .add(
                wide_str!("Room"),
                c"_types",
                wide_str!("Room types"),
                ACTION_FIELD,
            )
            .options(c"Define Room Types...");
        fields
            .add(
                wide_str!("Structure"),
                c"_above",
                wide_str!("Floor above"),
                READ_FIELD,
            )
            .options(&above);
        fields
            .add(
                wide_str!("Structure"),
                c"_ceilingElevation",
                wide_str!("Ceiling elevation"),
                DISTANCE,
            )
            .range(elev + h, elev + 24., elev + 600.);
        fields
            .add(
                wide_str!("Structure"),
                c"_floorElevation",
                wide_str!("Floor elevation"),
                DISTANCE,
            )
            .range(elev + off, elev - 120., elev + 120.);
        fields
            .add(
                wide_str!("Structure"),
                c"_below",
                wide_str!("Floor below"),
                READ_FIELD,
            )
            .options(&below);
        fields
            .add(
                wide_str!("Structure"),
                c"_rough",
                wide_str!("Rough ceiling (R)"),
                DISTANCE,
            )
            .range((h - off) + floor_finish, 24., 600.);
        fields
            .add(
                wide_str!("Structure"),
                c"_finished",
                wide_str!("Finished ceiling (F)"),
                DISTANCE,
            )
            .range(h - ceil0.number(c"finish", 0.5) - off, 24., 600.);
        fields
            .add(
                wide_str!("Structure"),
                c"structure.floorOffset",
                wide_str!("Relative floor height"),
                DISTANCE,
            )
            .range(off, -120., 120.);
        fields
            .add(
                wide_str!("Structure"),
                c"structure.floorFinish",
                wide_str!("Floor finish thickness"),
                DISTANCE,
            )
            .range(0.75f64, 0., 12.);
        fields
            .add(
                wide_str!("Structure"),
                c"_resetFinish",
                wide_str!("Use default finish thickness"),
                CHECK_BOX,
            )
            .initial(f64::from(!tag.field(c"structure").has(c"floorFinish")));
        fields
            .add(
                wide_str!("Materials"),
                c"_floorMaterial",
                wide_str!("Floor"),
                CHOICE,
            )
            .shared_items(&mats);
        fields
            .add(
                wide_str!("Materials"),
                c"_wallMaterial",
                wide_str!("Walls facing this room"),
                CHOICE,
            )
            .shared_items(&mats);
        fields
            .add(
                wide_str!("Materials"),
                c"_ceilingMaterial",
                wide_str!("Ceiling"),
                CHOICE,
            )
            .shared_items(&mats);
        fields
            .add(
                wide_str!("Materials"),
                c"_fillMode",
                wide_str!("Plan fill"),
                CHOICE,
            )
            .initial(if !tag.has(c"fill") {
                0.
            } else if tag.text(c"fill").is_empty() {
                1.
            } else {
                2.
            })
            .options(c"auto=Room type default|none=No fill|color=Solid color");
        fields.add(
            wide_str!("Materials"),
            c"fill",
            wide_str!("Fill color (#RRGGBB)"),
            HEX_COLOR,
        );
        fields.add(wide_str!("Ceiling"),c"ceiling.type",wide_str!("Type"),CHOICE).options(c"flat=Flat|vaulted=Vaulted (shed)|cathedral=Cathedral|tray=Tray|coffered=Coffered|none=No ceiling");
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceiling.height",
                wide_str!("Height above level"),
                POSITIVE,
            )
            .range(h, 24., 600.);
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceiling.finish",
                wide_str!("Finish thickness"),
                DISTANCE,
            )
            .range(0.5f64, 0., 48.);
        fields
            .add(
                wide_str!("Ceiling"),
                c"_resetCeilingFinish",
                wide_str!("Use default ceiling finish"),
                CHECK_BOX,
            )
            .initial(f64::from(!ceil0.has(c"finish")));
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceiling.adjustWalls",
                wide_str!("Move walls with ceiling"),
                CHECK_BOX,
            )
            .initial(1.);
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceiling.pitch",
                wide_str!("Pitch"),
                ROOF_PITCH,
            )
            .range(6., 0., 24.);
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceiling.direction",
                wide_str!("Ridge or low side"),
                CHOICE,
            )
            .options(c"auto=Automatic|x=Horizontal|y=Vertical");
        fields.add(
            wide_str!("Ceiling"),
            c"ceiling.flip",
            wide_str!("Reverse slope"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceiling.followRoof",
                wide_str!("Follow roof above"),
                CHECK_BOX,
            )
            .initial(f64::from(!tag.is(c"type", c"porch")));
        fields
            .add(
                wide_str!("Ceiling"),
                c"followHeight",
                wide_str!("Height from walls"),
                CHECK_BOX,
            )
            .initial(f64::from(!ceil0.has(c"height")));
        fields
            .add(
                wide_str!("Ceiling"),
                c"_flat",
                wide_str!("Flat ceiling over this room"),
                CHECK_BOX,
            )
            .initial(f64::from(!choice_listed(
                c"vaulted|cathedral|none",
                ceil0.text(c"type"),
            )));
        fields
            .add(
                wide_str!("Tray and coffers"),
                c"ceiling.trayInset",
                wide_str!("Tray inset"),
                POSITIVE,
            )
            .range(18., 1., 240.);
        fields
            .add(
                wide_str!("Tray and coffers"),
                c"ceiling.trayRise",
                wide_str!("Tray rise"),
                POSITIVE,
            )
            .range(12., 1., 72.);
        fields
            .add(
                wide_str!("Tray and coffers"),
                c"ceiling.traySides",
                wide_str!("Tray sides"),
                CHOICE,
            )
            .options(c"vertical=Vertical|sloped=Sloped");
        fields
            .add(
                wide_str!("Tray and coffers"),
                c"ceiling.trayRecess",
                wide_str!("Raise center"),
                CHECK_BOX,
            )
            .initial(1.);
        fields.add(
            wide_str!("Tray and coffers"),
            c"ceiling.trayCrown",
            wide_str!("Crown molding"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Tray and coffers"),
                c"ceiling.cofferSpacing",
                wide_str!("Coffer spacing"),
                POSITIVE,
            )
            .range(48., 12., 240.);
        fields
            .add(
                wide_str!("Tray and coffers"),
                c"ceiling.beamWidth",
                wide_str!("Beam width"),
                POSITIVE,
            )
            .range(6., 1., 24.);
        fields
            .add(
                wide_str!("Tray and coffers"),
                c"ceiling.beamDepth",
                wide_str!("Beam depth"),
                POSITIVE,
            )
            .range(6., 1., 36.);
        fields
            .add(
                wide_str!("Framing"),
                c"_retainFloor",
                wide_str!("Retain floor framing"),
                CHECK_BOX,
            )
            .initial(f64::from(retained_frame(drawing, FRAME_FLOOR, level)));
        fields
            .add(
                wide_str!("Framing"),
                c"_retainCeiling",
                wide_str!("Retain ceiling framing"),
                CHECK_BOX,
            )
            .initial(f64::from(retained_frame(drawing, FRAME_CEILING, level)));
        fields
            .add(
                wide_str!("Framing"),
                c"_scope",
                wide_str!("Applies to"),
                READ_FIELD,
            )
            .options(c"The entire platform on this floor");
        fields
            .add(
                wide_str!("Moldings"),
                c"_roomMoldings",
                wide_str!("Moldings"),
                CHOICE,
            )
            .options(
                c"keep=No change|default=Use room type defaults|edit=Edit individual moldings...",
            );
        fields
            .add(
                wide_str!("Moldings"),
                c"_roomCovers",
                wide_str!("Wall coverings"),
                CHOICE,
            )
            .options(c"keep=No change|none=None|edit=Edit wall coverings...");
        fields
            .add(
                wide_str!("Label"),
                c"labelOptions.show",
                wide_str!("Show label"),
                CHECK_BOX,
            )
            .initial(1.);
        fields
            .add(
                wide_str!("Label"),
                c"labelOptions.name",
                wide_str!("Show name"),
                CHECK_BOX,
            )
            .initial(f64::from(part_shown(
                PlanRef::empty(),
                label_type,
                label_defaults,
                c"name",
            )));
        fields
            .add(
                wide_str!("Label"),
                c"labelOptions.dims",
                wide_str!("Show dimensions"),
                CHECK_BOX,
            )
            .initial(f64::from(part_shown(
                PlanRef::empty(),
                label_type,
                label_defaults,
                c"dims",
            )));
        fields
            .add(
                wide_str!("Label"),
                c"labelOptions.area",
                wide_str!("Show area"),
                CHECK_BOX,
            )
            .initial(f64::from(part_shown(
                PlanRef::empty(),
                label_type,
                label_defaults,
                c"area",
            )));
        fields.add(
            wide_str!("Label"),
            c"labelSpec.text",
            wide_str!("Custom label"),
            LABEL,
        );
        fields
            .add(
                wide_str!("Label"),
                c"labelSpec.size",
                wide_str!("Name text height"),
                POSITIVE,
            )
            .range(label_defaults.number(c"size", 9.), 0.1f64, 120.);
        fields
            .add(
                wide_str!("Label"),
                c"labelSpec.angle",
                wide_str!("Clockwise angle"),
                REAL_VALUE,
            )
            .range(0., -360., 360.);
        fields.add(
            wide_str!("Label"),
            c"labelSpec.absolute",
            wide_str!("Absolute position"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Label"),
                c"labelSpec.x",
                wide_str!("Horizontal position"),
                DISTANCE,
            )
            .range(0., -10000000., 10000000.);
        fields
            .add(
                wide_str!("Label"),
                c"labelSpec.y",
                wide_str!("Vertical position"),
                DISTANCE,
            )
            .range(0., -10000000., 10000000.);
        fields.add(
            wide_str!("Label"),
            c"labelSpec.border",
            wide_str!("Display border"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Label"),
            c"labelSpec.fill",
            wide_str!("Background (#RRGGBB)"),
            HEX_COLOR,
        );
        fields.add(
            wide_str!("Label"),
            c"_labelParts",
            wide_str!("Use default label content"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Label"),
            c"_labelSize",
            wide_str!("Use default text height"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Label"),
            c"_labelPosition",
            wide_str!("Center label automatically"),
            CHECK_BOX,
        );
        if tag.is(c"type", c"porch") && !visiting_specs() {
            let page = wide_str!("Shed preview");
            fields.add(
                page,
                c"_reviewShed",
                wide_str!("Set up shed ceiling on OK"),
                CHECK_BOX,
            );
            fields.add(
                page,
                c"_shedInfo",
                wide_str!("When changing a shed"),
                READ_FIELD,
            );
            defaults
                .edit()
                .set_text(c"_shedInfo", c"Review section and 3D on OK");
        }
        let platform = room_platform_kind(library, drawing, tag).map(|_| {
            let shape = deck_shape(library, drawing, tag, Some(faces), index, visiting_specs());
            PlatformForm::add(drawing, &shape, defaults.edit(), &mut fields)
        });
        let state = Rc::new(RoomOptions {
            target,
            types,
            initial,
            full_height,
            model: Cell::new(None),
            managing: Cell::new(false),
            platform,
        });
        Some(Self {
            state,
            draft,
            defaults,
            fields,
            old_type,
            height: h,
            elevation: elev,
            floor_finish,
        })
    }

    /// # Safety
    /// The current thread owns the editor. Reacquire live drawing and
    /// face data only after all modal work and validity checks finish.
    unsafe fn show(mut self) {
        let Some(callback) = InspectorContext::register(self.state.clone()) else {
            return;
        };
        let options = Inspector {
            defaults: self.defaults.as_mut_ptr(),
            context: callback.token(),
            on_edit: Some(room_options),
            ..Default::default()
        };
        let accepted = unsafe {
            self.fields
                .edit_using(wide_str!("Room Specification"), &mut self.draft, options)
        };
        let target = &self.state.target;
        if !accepted
            || !unsafe { target.current() }
            || !unsafe { room_finish_edit(&mut self.draft, &self.old_type, target) }
        {
            return;
        }
        let index = target.index;
        let review = {
            let draft = self.draft.view();
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let original = drawing.field(c"roomTags").resolve_child(target.tag);
            let ceiling = draft.field(c"ceiling");
            draft.is(c"type", c"porch")
                && !visiting_specs()
                && !app().main.get().is_null()
                && (draft.flag(c"_reviewShed")
                    || ceiling.is(c"type", c"vaulted")
                        && (!ceiling.same_value(original.field(c"ceiling"))
                            || [
                                c"_finished",
                                c"_rough",
                                c"_ceilingElevation",
                                c"_resetCeilingFinish",
                                c"followHeight",
                            ]
                            .iter()
                            .any(|&key| draft.has(key))))
        };
        self.draft.edit().unset(c"_reviewShed");
        self.draft.edit().unset(c"_shedInfo");
        let decision = if review {
            let Some(mut proposed) = self.draft.view().duplicate() else {
                return;
            };
            {
                let drawing = unsafe { PlanRef::from_raw(plan()) };
                let original = drawing.field(c"roomTags").resolve_child(target.tag);
                if !room_dimensions_edit(
                    proposed.edit(),
                    original,
                    target.center,
                    self.height,
                    self.elevation,
                ) {
                    unsafe {
                        notice(wide_ptr!("Check the porch ceiling dimensions. The height must be between 24 and 600 inches."))
                    };
                    return;
                }
            }
            let Some(decision) =
                (unsafe { review_shed(index, proposed.view().field(c"ceiling"), self.height) })
            else {
                return;
            };
            if !unsafe { target.current() } {
                return;
            }
            decision.set_ceiling(self.draft.edit());
            Some(decision)
        } else {
            None
        };
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        if let Some(model) = self.state.model.take() {
            adopt_room_types(&mut drawing, model.view());
        }
        let original = drawing.view().field(c"roomTags").resolve_child(target.tag);
        let mut ok = room_dimensions_edit(
            self.draft.edit(),
            original,
            target.center,
            self.height,
            self.elevation,
        );
        for (key, group) in [
            (c"_retainFloor", FRAME_FLOOR),
            (c"_retainCeiling", FRAME_CEILING),
        ] {
            let level = drawing.view().field(c"levels").at(app().level.get());
            if self.draft.view().has(key) {
                let keep = self.draft.view().flag(key);
                if keep != retained_frame(drawing.view(), group, level) {
                    let identity = level.as_ptr();
                    // SAFETY: retain_assembly resolves the floor by identity
                    // and finishes generation during this exclusive edit.
                    ok &= unsafe { retain_assembly(&mut drawing, group, identity, keep) };
                }
            }
            self.draft.edit().unset(key);
        }
        // SAFETY: materialize a temporary selection only after acceptance.
        // This updates the editor graph, so read it again afterwards.
        let identity = unsafe { stored_room(index) };
        let (library, catalog, mut drawing, faces) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().catalog.get()),
                PlanEdit::from_raw(plan()),
                FaceView::from_raw(app().faces.as_ptr()),
            )
        };
        let Some(slot) = drawing.view().field(c"roomTags").child_index(identity) else {
            unsafe { changed(false) };
            return;
        };
        let next = RoomChanges {
            library,
            catalog,
            index,
            slot,
            faces,
            floor_finish: self.floor_finish,
            platform: self.state.platform.as_ref(),
        };
        let result = next.apply(&mut drawing, self.draft.edit(), ok);
        ok = result.is_some();
        if let Some(Some((kind, height))) = result {
            // SAFETY: the kind is owned by this call, even if the
            // ceiling editor replaces the saved tag or its fields.
            ok = unsafe { change_room_ceiling(app().faces.as_ptr(), index, &kind, height) };
        }
        if !target.drawing.current() || !target.view.current() {
            return;
        }
        let live = unsafe { PlanRef::from_raw(plan()) };
        if live.field(c"roomTags").child_index(identity).is_none() {
            return;
        }
        let update_roof = decision.as_ref().is_none_or(ShedDecision::updates_roof);
        if ok {
            if let Some(review) = decision {
                let library = unsafe { PlanRef::from_raw(scene_library().data) };
                let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
                review.apply(library, &mut drawing);
            }
        }
        unsafe {
            select_one(identity);
            publish_with_roof(ok, update_roof);
        }
    }
}

struct RoomChanges<'a> {
    library: PlanRef<'a>,
    catalog: PlanRef<'a>,
    faces: FaceView<'a>,
    index: i32,
    slot: i32,
    floor_finish: f64,
    platform: Option<&'a PlatformForm>,
}

impl RoomChanges<'_> {
    fn apply(
        &self,
        drawing: &mut PlanEdit,
        mut draft: PlanEdit,
        ready: bool,
    ) -> Option<Option<(CString, f64)>> {
        let Some([mut tags, materials, edits, settings]) =
            drawing.split_fields([c"roomTags", c"materials", c"roomTypeEdits", c"settings"])
        else {
            return None;
        };
        let mut tag = tags.at(self.slot);
        let profiles = RoomProfiles::with_edits(self.library, edits.view());
        let old = tag.view().field(c"ceiling");
        let next = draft.view().field(c"ceiling");
        let adjust = next.has(c"height")
            && (next.num(c"height") != old.num(c"height")
                || (!old.option(c"adjustWalls", true) && next.option(c"adjustWalls", true))
                || (old.is(c"type", c"none") && !next.is(c"type", c"none")));
        let reset = draft.view().flag(c"followHeight");
        draft.unset(c"followHeight");
        apply_area_rule(&mut draft, &mut tag, c"_living", c"livingArea");
        apply_area_rule(&mut draft, &mut tag, c"_conditioned", c"conditioned");
        if draft.view().flag(c"_resetCeilingFinish") {
            tag.field(c"ceiling").unset(c"finish");
        }
        draft.unset(c"_resetCeilingFinish");
        if let Some(platform) = self.platform {
            platform.finish(tag.field(c"deck"), draft.reborrow());
        }
        let previous = tag.view().text(c"type");
        if !draft.view().is(
            c"type",
            if previous.is_empty() {
                c"unspecified"
            } else {
                previous
            },
        ) {
            if draft.view().is(c"name", tag.view().text(c"name"))
                && (tag.view().is(c"name", c"Room")
                    || tag.view().is(c"name", profiles.type_name(previous)))
            {
                draft.unset(c"name");
            }
            if !draft.view().is(c"type", c"unspecified")
                && draft.view().field(c"labelOptions").option(c"show", true)
                    == tag.view().field(c"labelOptions").option(c"show", true)
            {
                draft.field(c"labelOptions").unset(c"show");
            }
            profiles.assign(tag.reborrow(), materials, draft.view().text(c"type"));
        }
        if draft.view().is(c"_roomMoldings", c"default")
            || draft.view().is(c"_roomMoldings", c"edit")
        {
            reset_type_moldings(&mut tag);
        }
        if draft.view().is(c"_roomCovers", c"none")
            || (draft.view().is(c"_roomCovers", c"edit")
                && draft.view().field(c"wallCoverings").count() == 0)
        {
            tag.unset(c"wallCoverings");
            draft.unset(c"wallCoverings");
        }
        draft.unset(c"_roomMoldings");
        draft.unset(c"_roomCovers");
        let profile = edits.view().field(draft.view().text(c"type"));
        apply_room_label(
            tag.reborrow(),
            draft.reborrow(),
            profile,
            settings.view().field(c"roomLabels"),
        );
        if draft.view().is(c"_fillMode", c"auto") {
            tag.unset(c"fill");
            draft.unset(c"fill");
        } else if draft.view().is(c"_fillMode", c"none") {
            draft.set_text(c"fill", c"");
        } else if draft.view().is(c"_fillMode", c"color") && draft.view().text(c"fill").is_empty() {
            draft.set_text(c"fill", c"#FBFAF7");
        }
        draft.unset(c"_fillMode");
        if draft.view().flag(c"_resetFinish") {
            tag.field(c"structure").unset(c"floorFinish");
        } else if draft.view().has(c"_resetFinish")
            && !draft.view().field(c"structure").has(c"floorFinish")
        {
            draft
                .ensure_object(c"structure")
                .set_number(c"floorFinish", self.floor_finish);
        }
        draft.unset(c"_resetFinish");
        if !ready
            || !room_paint_changes(
                self.library,
                self.catalog,
                drawing.reborrow(),
                self.faces,
                self.index,
                draft.reborrow(),
            )
        {
            return None;
        }
        for key in [c"typeApplied", c"id", c"levelId"] {
            draft.unset(key);
        }
        let (mut tags, edits) = drawing.field_with(c"roomTags", c"roomTypeEdits");
        let mut tag = tags.at(self.slot);
        tag.merge_from(draft.view());
        let profiles = RoomProfiles::with_edits(self.library, edits);
        if tag.view().flag(c"roofOver") == (profiles.kind(tag.view()) != c"exterior") {
            tag.unset(c"roofOver");
        }
        let mut ceiling = tag.field(c"ceiling");
        if reset {
            ceiling.unset(c"height");
        }
        Some((!reset && adjust).then(|| {
            (
                ceiling.view().text(c"type").to_owned(),
                ceiling.view().num(c"height"),
            )
        }))
    }
}

/// # Safety
/// The editor owns its active scene and graph on this thread. A supplied
/// address is only used as an identity and need not be a current tag.
#[no_mangle]
pub unsafe extern "C" fn room_specification(tag: *mut Json, mut index: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let lookup = unsafe { SurfaceLookup::active(plan()) };
    if lookup
        .plan
        .field(c"ceilingPlanes")
        .child_index(tag)
        .is_some()
    {
        if unsafe { plane_settings(tag) } {
            unsafe { changed(true) };
        }
        return true;
    }
    let faces = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    let temporary = unsafe { PlanRef::from_raw(app().room_refs.get()) }
        .field(c"roomTags")
        .resolve_child(tag);
    if index < 0 {
        index = if tag.is_null() {
            faces.room_at(app().mouse.get())
        } else if !temporary.is_null() {
            faces.room_at(temporary.point(c"at"))
        } else {
            faces
                .rooms()
                .iter()
                .position(|room| room.tag == tag)
                .map_or(-1, |i| i as i32)
        };
    }
    let Some(room) = faces.room(index) else {
        return false;
    };
    if !tag.is_null() && temporary.is_null() && room.tag != tag {
        return false;
    }
    let catalog = unsafe { PlanRef::from_raw(app().catalog.get()) };
    let Some(form) = RoomInspector::prepare(lookup, catalog, faces, index, app().level.get())
    else {
        return false;
    };
    let _guard = EditorGuard::enter();
    unsafe { form.show() };
    true
}

const ROOM_PARTS: [&CStr; 3] = [c"name", c"dims", c"area"];
const TYPE_SURFACES: [&CStr; 2] = [c"floor", c"ceiling"];

fn change_label_parts(mut dst: PlanEdit, values: PlanRef, defaults: PlanRef) {
    for key in ROOM_PARTS {
        if !values.has(key) {
            continue;
        }
        let show = values.flag(key);
        if show == defaults.option(key, true) {
            dst.field(c"labelParts").unset(key);
        } else {
            dst.ensure_object(c"labelParts").set_flag(key, show);
        }
    }
    if dst.view().field(c"labelParts").count() == 0 {
        dst.unset(c"labelParts");
    }
}

fn copy_type(mut edit: PlanEdit, source: PlanRef) {
    let original = source.text(c"from");
    edit.set_text(
        c"from",
        if original.is_empty() {
            source.id()
        } else {
            original
        },
    );
    for key in [
        c"label",
        c"fn",
        c"living",
        c"conditioned",
        c"fill",
        c"moldings",
        c"labelParts",
    ] {
        edit.copy_field(source, key);
    }
    for key in TYPE_SURFACES {
        if source.has(key) {
            edit.copy_field(source, key);
        } else {
            edit.set_null(key);
        }
    }
    edit.set_number(c"order", source.number(c"order", 500.) + 0.5);
}

fn sync_rooms(library: PlanRef, mut drawing: PlanEdit, key: &CStr, deleted: bool) {
    let Some([mut tags, mut materials, edits]) =
        drawing.split_fields([c"roomTags", c"materials", c"roomTypeEdits"])
    else {
        return;
    };
    let profiles = RoomProfiles::with_edits(library, edits.view());
    for i in 0..tags.view().count() {
        let mut room = tags.at(i);
        let previous = room.view().text(c"type");
        if previous != key && (deleted || key != c"unspecified" || !previous.is_empty()) {
            continue;
        }
        if deleted {
            room.unset(c"type");
            reset_type_moldings(&mut room);
        }
        profiles.sync_type(
            &mut room,
            materials.reborrow(),
            if deleted { c"unspecified" } else { key },
        );
    }
}

fn restore_deleted(mut drawing: PlanEdit) -> bool {
    let mut edits = drawing.field(c"roomTypeEdits");
    let mut any = false;
    for i in (0..edits.view().count()).rev() {
        let mut edit = edits.at(i);
        if !edit.view().flag(c"deleted") {
            continue;
        }
        edit.unset(c"deleted");
        if edit.view().count() == 0 {
            edits.remove(i);
        }
        any = true;
    }
    if edits.view().count() == 0 {
        drawing.unset(c"roomTypeEdits");
    }
    any
}

fn restore_type(mut edits: PlanEdit, key: &CStr, source: PlanRef) {
    if !source.flag(c"custom") {
        edits.unset(key);
        return;
    }
    let mut reset = json::Owned::empty_object();
    reset.edit().set_text(c"label", source.text(c"label"));
    if !source.text(c"from").is_empty() {
        reset.edit().set_text(c"from", source.text(c"from"));
    }
    if source.has(c"order") {
        reset.edit().set_number(c"order", source.num(c"order"));
    }
    edits.replace(key, reset);
}

fn type_properties(
    mut edit: PlanEdit,
    source: PlanRef,
    changes: PlanRef,
    fixed: bool,
    single: bool,
) {
    let label = changes.text(c"label");
    if !fixed && !label.is_empty() && single {
        edit.set_text(c"label", label);
    }
    let function = changes.text(c"fn");
    if !fixed && !function.is_empty() && !source.is(c"fn", function) {
        edit.set_text(c"fn", function);
        edit.unset(c"living");
        edit.unset(c"conditioned");
    }
    for key in [c"living", c"conditioned", c"moldings"] {
        edit.copy_field(changes, key);
    }
    for key in TYPE_SURFACES {
        if !changes.has(key) {
            continue;
        }
        if changes.text(key).is_empty() {
            edit.set_null(key);
        } else {
            edit.copy_field(changes, key);
        }
    }
    if changes.is(c"_fillMode", c"auto") {
        edit.unset(c"fill");
    } else if changes.is(c"_fillMode", c"none") {
        edit.set_text(c"fill", c"");
    } else if !changes.text(c"fill").is_empty() {
        edit.set_text(c"fill", changes.text(c"fill"));
    } else if changes.is(c"_fillMode", c"color") && edit.view().text(c"fill").is_empty() {
        edit.set_text(c"fill", c"#E9DFC9");
    }
    if changes.is(c"_moldingMode", c"floor") {
        edit.unset(c"moldings");
    }
}

/// A plan can contain gaps left by deleted custom types. At most count+1
/// distinct names need to be tried. Keep the key independent of the map.
fn unused_room_key(edits: PlanRef) -> Option<CString> {
    (1..=i64::from(edits.count()) + 1).find_map(|i| {
        let key = CString::new(format!("room-type-{i}")).ok()?;
        (!edits.has(&key)).then_some(key)
    })
}

fn edit_room_types(
    library: PlanRef,
    catalog: PlanRef,
    mut drawing: PlanEdit,
    types: PlanRef,
    changes: PlanRef,
    duplicate: bool,
) -> bool {
    if changes.flag(c"_restoreDeleted") {
        return restore_deleted(drawing);
    }
    let new_type = types.count() == 0 || duplicate;
    if changes.count() == 0
        || (new_type && changes.text(c"label").is_empty())
        || (duplicate && types.count() != 1)
    {
        return false;
    }
    for name in TYPE_SURFACES.map(|slot| changes.text(slot)) {
        if !name.is_empty() && !install_named_finish(drawing.reborrow(), library, catalog, name) {
            return false;
        }
    }
    if drawing.ensure_object(c"roomTypeEdits").view().is_null() {
        return false;
    }
    let mut any = false;
    for j in 0..if new_type { 1 } else { types.count() } {
        let source = types.at(j);
        let custom;
        let key = if new_type {
            let Some(fresh) = unused_room_key(drawing.view().field(c"roomTypeEdits")) else {
                break;
            };
            custom = fresh;
            custom.as_c_str()
        } else {
            source.id()
        };
        let fixed = key == c"unspecified";
        let mut edits = drawing.field(c"roomTypeEdits");
        if changes.flag(c"_delete") {
            if new_type || fixed {
                continue;
            }
            if source.flag(c"custom") {
                edits.unset(key);
            } else {
                edits.ensure_object(key).set_flag(c"deleted", true);
            }
            sync_rooms(library, drawing.reborrow(), key, true);
            any = true;
            continue;
        }
        if changes.flag(c"_restore") && !new_type {
            if !edits.view().has(key) {
                any = true;
                continue;
            }
            restore_type(edits, key, source);
        } else {
            let mut edit = edits.ensure_object(key);
            if edit.view().is_null() {
                continue;
            }
            if duplicate {
                copy_type(edit.reborrow(), source);
            }
            type_properties(edit, source, changes, fixed, types.count() <= 1);
            if changes.is(c"_moldingMode", c"freeze") {
                // Resolve the effective rules after the property update.
                // Release the edit before borrowing the complete model.
                let mut tag = json::Owned::empty_object();
                tag.edit().set_text(c"type", key);
                let list = room_trim(library, drawing.view(), tag.view());
                drawing
                    .field(c"roomTypeEdits")
                    .field(key)
                    .replace(c"moldings", list);
            }
            let (mut edits, settings) = drawing.field_with(c"roomTypeEdits", c"settings");
            change_label_parts(
                edits.field(key),
                changes.field(c"labelParts"),
                settings.field(c"roomLabels"),
            );
            if edits.view().field(key).count() == 0 {
                edits.unset(key);
            }
        }
        sync_rooms(library, drawing.reborrow(), key, false);
        any = true;
    }
    if drawing.view().field(c"roomTypeEdits").count() == 0 {
        drawing.unset(c"roomTypeEdits");
    }
    any
}

/// # Safety
/// The calling editor lends readable inputs and an editable active drawing.
/// Requests can be subtrees of that drawing, so detach both before editing.
#[no_mangle]
pub unsafe extern "C" fn change_room_types(
    types: *mut Json,
    changes: *mut Json,
    duplicate: bool,
) -> bool {
    if !editor_available() {
        return false;
    }
    let selected = unsafe { PlanRef::from_raw(types) }.duplicate();
    let Some(request) = unsafe { PlanRef::from_raw(changes) }.duplicate() else {
        return false;
    };
    if !types.is_null() && selected.is_none() {
        return false;
    }
    unsafe {
        edit_room_types(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().catalog.get()),
            PlanEdit::from_raw(plan()),
            selected
                .as_ref()
                .map_or(PlanRef::empty(), json::Owned::view),
            request.view(),
            duplicate,
        )
    }
}

static TYPE_HELP: [u16; 222] = utf16(
    "A room type sets the function, area calculations, moldings, plan fill, labels and finishes for rooms of that type. Rooms that use the default finish follow changes here. Finishes painted on individual rooms stay in place.",
);

fn type_form(t: PlanRef, defaults: PlanRef) -> json::Owned {
    let mut form = t.duplicate().unwrap_or_else(json::Owned::empty_object);
    let mut edit = form.edit();
    if t.is_null() {
        edit.set_text(c"label", c"New Room Type");
        edit.set_text(c"fn", c"interior");
    }
    for slot in TYPE_SURFACES {
        if edit.view().text(slot).is_empty() {
            edit.set_text(slot, c"");
        }
    }
    let fill = if !edit.view().has(c"fill") {
        c"auto"
    } else if edit.view().text(c"fill").is_empty() {
        c"none"
    } else {
        c"color"
    };
    edit.set_text(c"_fillMode", fill);
    edit.set_text(c"_moldingMode", c"keep");
    let mut parts = edit.ensure_object(c"labelParts");
    for key in ROOM_PARTS {
        if !parts.view().has(key) {
            parts.set_flag(key, defaults.option(key, true));
        }
    }
    form
}

const TYPE_FUNCTIONS:&CStr=c"interior=Interior|garage=Garage|porch=Porch|slab=Slab|deck=Deck|balcony=Balcony|court=Court|attic=Attic|open-below=Open below";

struct TypeForm {
    title: &'static [u16],
    fields: InspectorFields,
    defaults: json::Owned,
    mixed: Option<json::Owned>,
    create: bool,
    moldings: json::Owned,
}

impl TypeForm {
    fn prepare(
        library: PlanRef,
        catalog: PlanRef,
        drawing: PlanRef,
        model: PlanRef,
        types: PlanRef,
        duplicate: bool,
        rename: bool,
    ) -> Option<Self> {
        let first = types.at(0);
        let many = types.count() > 1;
        let fixed = !duplicate && !many && first.id() == c"unspecified";
        let create = first.is_null() || duplicate;
        if (rename && (fixed || many || create)) || (duplicate && types.count() != 1) {
            return None;
        }
        let labels = drawing.settings().field(c"roomLabels");
        let mut defaults = type_form(first, labels);
        if duplicate {
            defaults.edit().set_text(
                c"label",
                &bounded_label(&[first.text(c"label"), c" 2"], 511),
            );
        }
        let mut fields = InspectorFields::default();
        if !fixed && !many {
            fields.add(wide_str!("Type"), c"label", wide_str!("Type name"), LABEL);
        }
        if !rename {
            if !fixed {
                fields
                    .add(wide_str!("Type"), c"fn", wide_str!("Function"), CHOICE)
                    .options(TYPE_FUNCTIONS);
            }
            let mut materials = material_choices(library, catalog, drawing);
            let mut extra = json::Owned::empty_object();
            extra.edit().set_text(c"label", c"Use default material");
            extra.edit().set_text(c"hint", c"");
            extra.edit().set_text(c"id", c"");
            materials.edit().append_owned(extra);
            let mats = InspectorChoices::new(materials);
            fields
                .add(
                    wide_str!("Type"),
                    c"living",
                    wide_str!("Include in living area"),
                    CHECK_BOX,
                )
                .initial(1.);
            fields
                .add(
                    wide_str!("Type"),
                    c"conditioned",
                    wide_str!("Conditioned"),
                    CHECK_BOX,
                )
                .initial(1.);
            fields
                .add(
                    wide_str!("Type"),
                    c"_areaNote",
                    wide_str!("After changing function"),
                    READ_FIELD,
                )
                .options(c"Area follows the new function unless changed here.");
            fields
                .add(
                    wide_str!("Finishes"),
                    c"floor",
                    wide_str!("Floor material"),
                    CHOICE,
                )
                .shared_items(&mats);
            fields
                .add(
                    wide_str!("Finishes"),
                    c"ceiling",
                    wide_str!("Ceiling material"),
                    CHOICE,
                )
                .shared_items(&mats);
            fields
                .add(
                    wide_str!("Finishes"),
                    c"_moldingMode",
                    wide_str!("Moldings"),
                    CHOICE,
                )
                .options(if many {
                    c"keep=No change|floor=Use floor defaults|freeze=Keep current profiles"
                } else {
                    c"keep=No change|floor=Use floor defaults|edit=Edit individual moldings..."
                });
            fields
                .add(
                    wide_str!("Finishes"),
                    c"_fillMode",
                    wide_str!("Plan fill"),
                    CHOICE,
                )
                .options(c"auto=Default tint|none=No fill|color=Solid color");
            fields.add(
                wide_str!("Finishes"),
                c"fill",
                wide_str!("Fill color (#RRGGBB)"),
                HEX_COLOR,
            );
            fields
                .add(
                    wide_str!("Label"),
                    c"labelParts.name",
                    wide_str!("Show name"),
                    CHECK_BOX,
                )
                .initial(1.);
            fields
                .add(
                    wide_str!("Label"),
                    c"labelParts.dims",
                    wide_str!("Show dimensions"),
                    CHECK_BOX,
                )
                .initial(1.);
            fields
                .add(
                    wide_str!("Label"),
                    c"labelParts.area",
                    wide_str!("Show area"),
                    CHECK_BOX,
                )
                .initial(1.);
            if !create {
                fields.add(
                    wide_str!("Defaults"),
                    c"_restore",
                    wide_str!("Reset to original defaults"),
                    CHECK_BOX,
                );
            }
        }
        let mut mixed = many.then(json::Owned::empty_object);
        if let Some(mixed) = &mut mixed {
            for i in 1..types.count() {
                let other = type_form(types.at(i), labels);
                for key in fields.paths() {
                    if defaults.view().property(key).stamp(0) != other.view().property(key).stamp(0)
                    {
                        mixed.edit().set_flag(key, true);
                    }
                }
            }
        }
        let title: &[u16] = if rename {
            wide_str!("Rename Room Type")
        } else if many {
            wide_str!("Multiple Room Type Defaults")
        } else {
            wide_str!("Room Type")
        };
        let mut tag = json::Owned::empty_object();
        tag.edit().set_text(c"type", first.id());
        let moldings = room_trim(library, model, tag.view());
        Some(Self {
            title,
            fields,
            defaults,
            mixed,
            create,
            moldings,
        })
    }

    fn expand(&self, values: json::Owned) -> json::Owned {
        if self.mixed.is_none() {
            return values;
        }
        let mut nested = json::Owned::empty_object();
        for value in values.view().children() {
            if let Some(key) = value.key() {
                nested.edit().copy_property(key, value);
            }
        }
        nested
    }

    /// # Safety
    /// Supply a modal owner on this editor thread. The form and private
    /// draft retain all buffers through the synchronous inspector.
    unsafe fn inspect(&mut self, owner: *mut c_void) -> Option<json::Owned> {
        let mut values = json::Owned::empty_object();
        let opts = Inspector {
            owner,
            defaults: self.defaults.as_mut_ptr(),
            mixed: self
                .mixed
                .as_mut()
                .map_or(null_mut(), json::Owned::as_mut_ptr),
            help: TYPE_HELP.as_ptr().cast_mut(),
            ..Default::default()
        };
        if !unsafe { self.fields.edit_using(self.title, &mut values, opts) } {
            return None;
        }
        let mut values = self.expand(values);
        if self.create && !values.view().has(c"label") {
            values
                .edit()
                .set_text(c"label", self.defaults.view().text(c"label"));
        }
        (values.view().count() != 0).then_some(values)
    }

    unsafe fn run(mut self, window: DialogWindow) -> Option<json::Owned> {
        if !window.is_live() {
            return None;
        }
        let mut values = unsafe { self.inspect(window.handle) }?;
        if !window.is_live() {
            return None;
        }
        if values.view().has(c"label") && values.view().text(c"label").is_empty() {
            unsafe {
                native_prompt(
                    window.handle,
                    wide_ptr!("Enter a name for this room type."),
                    wide_ptr!("Room Type"),
                    64,
                );
            }
            return None;
        }
        if !values.view().flag(c"_restore") && values.view().is(c"_moldingMode", c"edit") {
            let list = unsafe { edit_trim_items(app().main.get(), self.moldings, false, false) }?;
            values.edit().replace(c"moldings", list);
        }
        Some(values)
    }
}

struct RoomTypePanel {
    layout: DialogFrame,
    // A room inspector lends its private model by value. A top-level
    // editor reads the live plan afresh for each accepted undo step.
    draft: Option<json::Owned>,
    types: json::Owned,
    initial: Option<CString>,
    choice: Option<CString>,
    mark: DrawingMark,
    view: ViewMark,
    stamp: u64,
}

impl RoomTypePanel {
    fn stamp(drawing: PlanRef) -> u64 {
        [
            c"roomTypeEdits",
            c"settings",
            c"roomTags",
            c"materials",
            c"customMaterials",
        ]
        .into_iter()
        .fold(0, |stamp, key| drawing.field(key).stamp(stamp))
    }

    unsafe fn current(&self) -> bool {
        self.mark.current()
            && self.view.current()
            && self.stamp == Self::stamp(unsafe { PlanRef::from_raw(plan()) })
    }

    fn columns(list: ReportList) {
        list.columns(
            [
                wide_str!("Name"),
                wide_str!("Function"),
                wide_str!("Living"),
                wide_str!("Conditioned"),
                wide_str!("Source"),
            ],
            [31, 22, 12, 19, 16],
        );
    }

    fn update(&self, window: DialogWindow, list: ReportList) {
        let mut selected = list.selections().filter(|&i| i < self.types.view().count());
        let first = selected.next();
        let n = usize::from(first.is_some()) + selected.count();
        let can =
            n > 1 || first.is_some_and(|i| !self.types.view().at(i).is(c"id", c"unspecified"));
        for (id, enabled) in [
            (1, n != 0),
            (13, n == 1),
            (14, can),
            (18, can && n == 1),
            (19, n != 0),
            (20, n == 1),
        ] {
            window.enable_child(id, enabled);
        }
        let msg = format!("{n} of {} room types selected", self.types.view().count());
        window.child_text(17, &msg.encode_utf16().chain([0]).collect::<Vec<_>>());
    }

    fn row(list: ReportList, t: PlanRef, edited: bool, index: i32) -> Option<i32> {
        let name = wide_label::<1024>(t.text(c"label"));
        let mut key = [0; 512];
        let mut function = [0; 256];
        let mut k = 0;
        while Choices::Text(TYPE_FUNCTIONS).write(k, &mut key, &mut function) {
            if t.is(c"fn", fixed_cstr(&key)) {
                break;
            }
            k += 1;
        }
        let yes = |on| -> &'static [u16] {
            if on {
                wide_str!("Yes")
            } else {
                wide_str!("No")
            }
        };
        let source: &[u16] = if t.flag(c"custom") {
            wide_str!("Plan")
        } else if edited {
            wide_str!("Edited")
        } else {
            wide_str!("Built in")
        };
        list.insert(
            [
                &name,
                &function,
                yes(t.flag(c"living")),
                yes(t.flag(c"conditioned")),
                source,
            ],
            i64::from(index),
        )
    }

    unsafe fn refresh(
        &mut self,
        window: DialogWindow,
        list: ReportList,
        keep: Option<PlanRef>,
        added: bool,
    ) -> Option<()> {
        if !window.is_live() || !unsafe { self.current() } {
            return None;
        }
        let (types, edited, deleted) = {
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let model = self.draft.as_ref().map_or(drawing, json::Owned::view);
            let types =
                available_room_types(unsafe { PlanRef::from_raw(scene_library().data) }, model);
            let edits = model.field(c"roomTypeEdits");
            let edited: Vec<_> = types
                .view()
                .children()
                .map(|row| edits.has(row.id()))
                .collect();
            let deleted = edits.children().any(|e| e.flag(c"deleted"));
            (types, edited, deleted)
        };
        // Only private data is borrowed while notifying the list.
        let old = std::mem::replace(&mut self.types, types);
        let redraw = list.refill()?;
        let mut first = None;
        for (i, was_edited) in edited.into_iter().enumerate() {
            let t = self.types.view().at(i as i32);
            let row = Self::row(list, t, was_edited, i as i32)?;
            if row != i as i32 {
                return None;
            }
            let pick = if added {
                old.view().find_id(t.id()).is_null()
            } else if let Some(selected) = keep {
                !selected.find_id(t.id()).is_null()
            } else {
                self.initial.as_deref() == Some(t.id())
            };
            if pick {
                list.mark(row);
                first.get_or_insert(row);
            }
        }
        if self.types.view().count() > 0 {
            list.select(first.unwrap_or(0));
        }
        std::mem::drop(redraw);
        window.enable_child(15, deleted);
        self.update(window, list);
        Some(())
    }

    fn selection(&self, grid: ReportList) -> Option<json::Owned> {
        let mut rows = json::Owned::empty_array();
        for i in grid.selections() {
            let row = self.types.view().at(i).duplicate()?;
            if !rows.edit().append_owned(row) {
                return None;
            }
        }
        grid.live().then_some(rows)
    }

    unsafe fn request(
        &self,
        window: DialogWindow,
        cmd: i32,
        chosen: PlanRef,
    ) -> Option<json::Owned> {
        if !window.is_live() || !unsafe { self.current() } {
            return None;
        }
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let model = self.draft.as_ref().map_or(drawing, json::Owned::view);
        if matches!(cmd, 14 | 15) {
            if cmd == 14 {
                let count = model
                    .field(c"roomTags")
                    .children()
                    .filter(|tag| {
                        !tag.is(c"type", c"unspecified")
                            && !chosen.find_id(tag.text(c"type")).is_null()
                    })
                    .count();
                let mut message:Vec<u16>=format!("Remove the selected room types from this plan? {count} rooms will become Unspecified.").encode_utf16().chain([0]).collect();
                if unsafe {
                    native_prompt(
                        window.handle,
                        message.as_mut_ptr(),
                        wide_ptr!("Room Types"),
                        32 | 4 | 256,
                    )
                } != 6
                {
                    return None;
                }
            }
            let mut request = json::Owned::empty_object();
            request.edit().set_flag(
                if cmd == 15 {
                    c"_restoreDeleted"
                } else {
                    c"_delete"
                },
                true,
            );
            return Some(request);
        }
        if cmd != 12 && chosen.count() == 0 {
            return None;
        }
        let form = unsafe {
            TypeForm::prepare(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().catalog.get()),
                drawing,
                model,
                chosen,
                cmd == 13,
                cmd == 18,
            )
        }?;
        unsafe { form.run(window) }
    }

    unsafe fn apply(
        &mut self,
        window: DialogWindow,
        grid: ReportList,
        chosen: PlanRef,
        changes: PlanRef,
        cmd: i32,
    ) {
        if !window.is_live() {
            return;
        }
        if !unsafe { self.current() } {
            window.end(false);
            return;
        }
        let ok = {
            let (library, catalog) = unsafe {
                (
                    PlanRef::from_raw(scene_library().data),
                    PlanRef::from_raw(app().catalog.get()),
                )
            };
            let model = if let Some(draft) = &mut self.draft {
                draft.edit()
            } else {
                unsafe { PlanEdit::from_raw(plan()) }
            };
            edit_room_types(library, catalog, model, chosen, changes, cmd == 13)
        };
        if self.draft.is_none() {
            if ok {
                unsafe {
                    changed(true);
                }
            }
            // An accepted edit advances history. Only continue on the same
            // drawing and view. No pointer to a previous plan is retained.
            if !window.is_live() {
                return;
            }
            if !self.mark.same_drawing() || !self.view.current() {
                window.end(false);
                return;
            }
            let Some(next) = DrawingMark::capture() else {
                window.end(false);
                return;
            };
            self.mark = next;
            self.stamp = Self::stamp(unsafe { PlanRef::from_raw(plan()) });
        } else if !ok {
            unsafe {
                native_prompt(
                    window.handle,
                    wide_ptr!("The room type could not be saved. Check the selected materials."),
                    wide_ptr!("Room Types"),
                    64,
                );
            }
        }
        if unsafe { self.refresh(window, grid, Some(chosen), ok && matches!(cmd, 12 | 13)) }
            .is_none()
        {
            window.end(false);
        }
    }

    unsafe fn command(&mut self, window: DialogWindow, grid: ReportList, cmd: i32) {
        match cmd {
            2 => window.end(false),
            9 => unsafe {
                native_prompt(
                    window.handle,
                    TYPE_HELP.as_ptr().cast_mut(),
                    wide_ptr!("Help for Room Type Defaults"),
                    64,
                );
            },
            16 | 19 => {
                grid.mark_all(cmd == 16);
                self.update(window, grid);
            }
            20 if self.draft.is_some() => {
                let Some(selected) = self.selection(grid) else {
                    return;
                };
                if selected.view().count() == 1 && unsafe { self.current() } {
                    self.choice = Some(selected.view().at(0).id().to_owned());
                    window.end(true);
                }
            }
            1 | 12..=15 | 18 if window.child_enabled(cmd) => {
                let selected = if cmd == 12 {
                    json::Owned::empty_array()
                } else {
                    let Some(rows) = self.selection(grid) else {
                        return;
                    };
                    rows
                };
                let Some(request) = (unsafe { self.request(window, cmd, selected.view()) }) else {
                    return;
                };
                unsafe {
                    self.apply(window, grid, selected.view(), request.view(), cmd);
                }
            }
            _ => {}
        }
    }

    unsafe fn message(&mut self, window: DialogWindow, msg: u32, wp: u64, lp: i64) -> i64 {
        if !matches!(msg, 272 | 273 | 78 | 5 | 36) {
            return 0;
        }
        // SAFETY: resource 213 owns a standard list view at id 10.
        let Some(list) = (unsafe { ReportList::attach(window, 10) }) else {
            if msg == 272 {
                window.end(false);
            }
            return 0;
        };
        if msg == 272 {
            static ANCHORS: [DialogAnchor; 13] = [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X,
                },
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
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 17,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 18,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 19,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 20,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 9,
                    flags: MOVE_X,
                },
            ];
            self.layout = unsafe { dialog_layout(window.handle, &ANCHORS) };
            if self.draft.is_none() {
                window.hide_child(20);
            }
            list.configure();
            Self::columns(list);
            if unsafe { self.refresh(window, list, None, false) }.is_none() {
                window.end(false);
            } else {
                list.focus();
            }
            return 0;
        }
        if unsafe { resize_dialog(window.handle, self.layout, msg, wp, lp) } {
            if msg == 5 {
                Self::columns(list);
            }
            return 1;
        }
        let cmd = match msg {
            78 => match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => {
                    self.update(window, list);
                    return 0;
                }
                Some(ReportEvent::Click {
                    row, twice: true, ..
                }) if row >= 0 => 1,
                Some(ReportEvent::Key(46)) => 14,
                Some(ReportEvent::Key(113)) => 18,
                Some(ReportEvent::Key(65)) if GetKeyState(17) < 0 => 16,
                _ => return 0,
            },
            273 => i32::from(wp as u16),
            _ => return 0,
        };
        if !matches!(cmd,1|2|9|12..=16|18..=20) {
            return 0;
        }
        unsafe {
            self.command(window, list, cmd);
        }
        i64::from(msg == 273)
    }
}

/// # Safety
/// The editor owns the live drawing and the supplied modal parent.
/// The nested editor always receives its model back by value, including
/// when the user closes the list without choosing a type.
unsafe fn type_editor(
    owner: *mut c_void,
    draft: Option<json::Owned>,
    initial: Option<&CStr>,
) -> (Option<json::Owned>, Option<CString>) {
    let Some(mark) = DrawingMark::capture() else {
        return (draft, None);
    };
    let panel = RoomTypePanel {
        layout: DialogFrame::default(),
        draft,
        types: json::Owned::empty_array(),
        initial: initial.map(CStr::to_owned),
        choice: None,
        mark,
        view: ViewMark::capture(),
        stamp: RoomTypePanel::stamp(unsafe { PlanRef::from_raw(plan()) }),
    };
    let (ok, panel) = unsafe { run_form(owner, 213, panel, RoomTypePanel::message) };
    (panel.draft, if ok == 1 { panel.choice } else { None })
}

#[no_mangle]
pub unsafe extern "C" fn room_command(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    if cmd == ROOM_DEFINITIONS {
        unsafe {
            type_editor(app().main.get(), None, None);
        }
        return true;
    }
    if cmd == AUTO_ROOM_NAMES {
        auto_rooms();
        return true;
    }
    if cmd == CEILING_PLANE {
        begin_variant(LINE_TOOL, cmd, Some(json::Owned::empty_object()));
        return true;
    }
    if cmd == DELETE_CEILINGS {
        unsafe { delete_ceiling_planes() };
        return true;
    }
    if (CEILING_MENU..=NO_CEILING).contains(&cmd) {
        unsafe { set_selected_ceilings(cmd) };
        return true;
    }
    false
}

/// # Safety
/// Use only the editor's current drawing and owner window. Resolve the
/// set of unlocked planes again on return from the confirmation.
unsafe fn delete_ceiling_planes() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    let rows = unlocked_planes(library, drawing);
    if rows.is_empty() {
        return;
    }
    let before = drawing.field(c"ceilingPlanes").stamp(0);
    let view = ViewMark::capture();
    let _guard = EditorGuard::enter();
    if unsafe {
        native_prompt(
            app().main.get(),
            wide_ptr!("Delete ceiling planes on all floors? Locked planes will stay."),
            wide_ptr!("Ceiling Planes"),
            4 | 32,
        )
    } != 6
        || !mark.current()
        || !view.current()
    {
        return;
    }
    let (library, mut drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
        )
    };
    if drawing.view().field(c"ceilingPlanes").stamp(0) != before
        || rows != unlocked_planes(library, drawing.view())
    {
        return;
    }
    unsafe { select_one(null_mut()) };
    let ok = rows
        .into_iter()
        .rev()
        .all(|i| erase_row(library, &mut drawing, c"ceilingPlanes", i));
    unsafe { changed(ok) };
}

/// # Safety
/// The status line and choice window belong to this editor. Do not
/// follow an earlier selection after a nested change or tab switch.
unsafe fn set_selected_ceilings(command: i32) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let rows = unsafe { active_ceilings() };
    let current = common_ceiling(&rows);
    if current == 0 {
        let status = app().status.get();
        if !status.is_null() {
            unsafe {
                SetWindowTextW(
                    status,
                    wide_ptr!("Select one or more unlocked rooms first."),
                )
            };
        }
        return;
    }
    let kind = if command == CEILING_MENU {
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let mut choices = json::Owned::empty_array();
        for i in 0..CEILING_TYPES.len() {
            let mut list = choices.edit();
            let mut entry = list.append_object();
            entry.set_text(c"label", action_label(library, FLAT_CEILING + i as i32));
            entry.set_text(c"hint", c"");
        }
        let view = ViewMark::capture();
        let _guard = EditorGuard::enter();
        let prompt = ChoicePrompt::read(
            wide_str!("Ceiling Type"),
            choices.view(),
            if current > 0 {
                current - FLAT_CEILING
            } else {
                0
            },
            wide_str!("Apply"),
        );
        let kind = unsafe { prompt.show(null_mut()) };
        if kind < 0 || !view.current() || !mark.current() || unsafe { active_ceilings() } != rows {
            return;
        }
        kind
    } else {
        command - FLAT_CEILING
    };
    let Some(&shape) = CEILING_TYPES.get(kind as usize) else {
        return;
    };
    let mut tags = Vec::new();
    for target in rows {
        if unsafe { change_room_ceiling(app().faces.as_ptr(), target.index, shape, 0.) } {
            let faces = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
            if let Some(room) = faces.room(target.index) {
                tags.push(room.tag);
            }
        }
    }
    if let Some((&first, rest)) = tags.split_first() {
        unsafe { select_one(first) };
        for &tag in rest {
            unsafe { toggle_selection(tag) };
        }
        unsafe { changed(true) };
    }
}

struct NewCeilingPlane {
    a: V,
    b: V,
    up: V,
    depth: f64,
    height: f64,
    pitch: f64,
    level: CString,
}

impl NewCeilingPlane {
    fn prepare(
        drawing: PlanRef,
        level: i32,
        faces: FaceView,
        opts: PlanRef,
        point: V,
        default_pitch: f64,
    ) -> Option<Self> {
        let a = opts.point(c"a");
        let b = opts.point(c"b");
        if !opts.has(c"a")
            || !opts.has(c"b")
            || ![a, b, point]
                .iter()
                .all(|p| p.x.is_finite() && p.y.is_finite())
            || dist(a, b) < 6.
        {
            return None;
        }
        let mut up = perp(unit(sub(b, a)));
        let depth = dot(sub(point, a), up);
        if !depth.is_finite() || depth.abs() < 6. {
            return None;
        }
        if depth < 0. {
            up = mul(up, -1.);
        }
        let probe = add(mul(add(a, b), 0.5), mul(up, 4.));
        let floor = drawing.field(c"levels").at(level);
        if floor.is_null() {
            return None;
        }
        let h = ceiling_for_room(drawing, faces, faces.room_at(probe), floor.num(c"height"));
        let pitch = opts.number(c"pitch", default_pitch);
        if !pitch.is_finite() || !h.is_finite() {
            return None;
        }
        Some(Self {
            a,
            b,
            up,
            depth: round_height(depth.abs()),
            height: clamp(h, 12., 1200.),
            pitch: clamp(pitch, 0., 24.),
            level: floor.id().to_owned(),
        })
    }
    fn insert(self, mut drawing: PlanEdit) -> Option<(*mut Json, [V; 4])> {
        let mut plane = drawing.append_entity(c"ceilingPlanes", Some(&self.level));
        if plane.view().is_null() {
            return None;
        }
        plane.set_point(c"a", self.a);
        plane.set_point(c"b", self.b);
        plane.set_point(c"up", self.up);
        plane.set_number(c"depth", self.depth);
        plane.set_number(c"height", self.height);
        plane.set_number(c"pitch", self.pitch);
        Some((plane.as_mut_ptr(), plane_outline(plane.view())))
    }
}

/// # Safety
/// The current drawing, placement options and graph are editor-owned.
/// No placement reads overlap updates to the drawing or selection.
#[no_mangle]
pub unsafe extern "C" fn place_ceiling_plane(at: V) -> bool {
    if !editor_available() || app().variant.get() != CEILING_PLANE {
        return false;
    }
    let (drawing, opts) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().tool_options.get()),
        )
    };
    if !opts.has(c"a") {
        return false;
    }
    if drawing.field(c"layerLocks").flag(c"ceiling-planes") {
        let status = app().status.get();
        if !status.is_null() {
            unsafe { SetWindowTextW(status, wide_ptr!("Unlock the Ceiling Planes layer first.")) };
        }
        return true;
    }
    let faces = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    let pitch = plane_pitch_for(drawing, app().roof_preset.get(), true);
    let Some(next) = NewCeilingPlane::prepare(drawing, app().level.get(), faces, opts, at, pitch)
    else {
        return true;
    };
    let Some((plane, outline)) = next.insert(unsafe { PlanEdit::from_raw(plan()) }) else {
        return true;
    };
    unsafe { switch_below(&outline) };
    let mut options = unsafe { PlanEdit::from_raw(app().tool_options.get()) };
    options.unset(c"a");
    options.unset(c"b");
    unsafe {
        select_one(plane);
        changed(true);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_remain_readable_after_a_move_and_rebuild_native_line_addresses() {
        let mut corners = rectangle();
        let room = room(&mut corners, &mut [0, 1, 2, 3]);
        let moved = {
            let tag = Plan::new(
                r#"{"labelSpec":{"text":" \t0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10","x":4,"y":3}}"#,
            );
            let empty = PlanRef::empty();
            let src = CaptionSource {
                tag: tag.view(),
                labels: true,
                dimensions: true,
                defaults: empty,
                units: FEET,
                profiles: RoomProfiles {
                    types: empty,
                    functions: empty,
                    edits: empty,
                },
            };
            Box::new(src.build(&room, &corners))
        };
        assert!(near(moved.anchor, v(64., 51.)));
        assert!(moved.has_label() && moved.has_name() && moved.has_dimensions());
        let lines: Vec<_> = moved.lines().collect();
        assert_eq!(lines.len(), 12);
        assert_eq!(lines[9].part, CaptionPart::Name);
        assert_eq!(lines[9].text, c"9");
        assert_eq!(lines[10].part, CaptionPart::Dimensions);
        assert_eq!(lines[10].text, c"10'-0\" x 8'-0\"");
        assert_eq!(lines[11].part, CaptionPart::Area);
        assert_eq!(lines[11].text, c"80 sq ft");
        let mut a = RoomCaption::default();
        let mut b = RoomCaption::default();
        moved.write_native(&mut a);
        moved.write_native(&mut b);
        assert_eq!(a.lines[0], a.name.as_mut_ptr());
        assert_eq!(b.lines[0], b.name.as_mut_ptr());
        assert_ne!(a.lines[0], b.lines[0]);
        assert_eq!(b.lines[10], b.measure.as_mut_ptr());
        assert_eq!(b.lines[11], b.area.as_mut_ptr());
        CaptionText::empty().write_native(&mut a);
        assert_eq!(a.n, 0);
        assert!(a.lines.iter().all(|p| p.is_null()));
    }

    #[test]
    fn caption_dimensions_and_area_can_be_enabled_independently() {
        let mut corners = rectangle();
        let mut room = room(&mut corners, &mut [0, 1, 2, 3]);
        room.standard_area = 144.;
        let tag = Plan::new(r#"{"name":"Loft","labelOptions":{"name":false}}"#);
        let defaults = Plan::new(r#"{"areaKind":"standard"}"#);
        let empty = PlanRef::empty();
        let mut src = CaptionSource {
            tag: tag.view(),
            labels: true,
            dimensions: false,
            defaults: defaults.view(),
            units: INCHES,
            profiles: RoomProfiles {
                types: empty,
                functions: empty,
                edits: empty,
            },
        };
        let area = src.build(&room, &corners);
        assert!(!area.has_name() && area.has_label() && !area.has_dimensions());
        assert_eq!(area.lines().next().unwrap().text, c"1 sq ft");
        src.dimensions = true;
        src.labels = false;
        let size = src.build(&room, &corners);
        assert!(size.has_dimensions() && !size.has_label());
        assert_eq!(size.lines().next().unwrap().text, c"120\" x 96\"");
        src.dimensions = false;
        assert_eq!(src.build(&room, &corners).lines().count(), 0);
    }

    #[test]
    fn room_measurements_keep_the_original_units_and_output_bounds() {
        let size = v(120., 96.);
        assert_eq!(size_label(size, METERS).as_c_str(), c"3.05 x 2.44 m");
        assert_eq!(size_label(size, CM).as_c_str(), c"305 x 244 cm");
        assert_eq!(size_label(size, MM).as_c_str(), c"3048 x 2438 mm");
        assert_eq!(size_label(v(f64::MAX, f64::MAX), INCHES).count_bytes(), 159);
    }

    struct Plan(*mut Json);

    impl Plan {
        fn new(source: &str) -> Self {
            let root = unsafe { parse(source.as_ptr().cast_mut().cast(), source.len()) };
            assert!(!root.is_null());
            Self(root)
        }

        fn view(&self) -> PlanRef<'_> {
            unsafe { PlanRef::from_raw(self.0) }
        }

        fn edit(&mut self) -> PlanEdit<'_> {
            unsafe { PlanEdit::from_raw(self.0) }
        }
    }

    impl Drop for Plan {
        fn drop(&mut self) {
            unsafe { crate::drop(self.0) }
        }
    }

    fn room(ring: &mut [V], edges: &mut [i32]) -> Room {
        assert_eq!(ring.len(), edges.len());
        Room {
            p: ring.as_mut_ptr(),
            label: v(60.0, 48.0),
            n: ring.len() as i32,
            area: 120.0 * 96.0,
            tag: null_mut(),
            edges: edges.as_mut_ptr(),
            standard_area: 0.0,
            bounds: ring_bounds(ring),
        }
    }

    fn near(a: V, b: V) -> bool {
        dist(a, b) < 1e-9
    }

    fn rectangle() -> Vec<V> {
        vec![v(0.0, 0.0), v(120.0, 0.0), v(120.0, 96.0), v(0.0, 96.0)]
    }

    #[test]
    fn trial_room_keeps_the_original_marker_and_cannot_replace_a_bound_tag() {
        let mut outline = rectangle();
        let mut edges = [0, 2, 4, 6];
        let mut place = room(&mut outline, &mut edges);
        let mut graph = Faces {
            room: &mut place,
            n: 1,
            ..Faces::default()
        };
        let source = json::Owned::from_bytes(br#"{"id":"original","at":{"x":30,"y":27}}"#).unwrap();
        let mut plan = json::Owned::from_bytes(br#"{"roomTags":[]}"#).unwrap();
        // SAFETY: all the room and contour storage is held locally. Only
        // these calls have writable access to it and to the drawing.
        unsafe {
            assert!(writable_room(&mut graph, -1).is_none());
            assert!(writable_room(&mut graph, 1).is_none());
            assert_eq!(
                bind_trial_room(&mut graph, &mut plan.edit(), source.view()),
                Some(0)
            );
            assert_eq!(
                bind_trial_room(&mut graph, &mut plan.edit(), source.view()),
                None
            );
        }
        let stored = plan.view().field(c"roomTags").at(0);
        assert!(stored.same_value(source.view()));
        assert!(!stored.same_node(source.view()));
        assert_eq!(stored.as_ptr(), place.tag);
        assert_eq!(plan.view().field(c"roomTags").count(), 1);
    }

    #[test]
    fn measures_rooms_along_the_longest_wall() {
        assert!(near(ring_dimensions(&rectangle()), v(120.0, 96.0)));
        let turned: Vec<V> = rectangle().iter().map(|&p| rotate(p, 0.3)).collect();
        assert!(near(ring_dimensions(&turned), v(120.0, 96.0)));
        // The measurement reads across first, even when the long wall is upright.
        let upright: Vec<V> = rectangle().iter().map(|p| v(p.y, p.x)).collect();
        assert!(near(ring_dimensions(&upright), v(96.0, 120.0)));
        assert_eq!(ring_perimeter(&rectangle()), 432.0);
        assert!(near(ring_dimensions(&[]), v(0.0, 0.0)));
        assert!(!ring_bounds(&[]).valid);
        assert_eq!(ring_perimeter(&[]), 0.0);
    }

    #[test]
    fn exported_measurements_accept_missing_arrays() {
        let mut empty = Room {
            p: null_mut(),
            edges: null_mut(),
            ..room(&mut rectangle(), &mut [0, 2, 4, 6])
        };
        unsafe {
            assert!(near(room_dimensions(&mut empty), v(0.0, 0.0)));
            assert!(!room_bounds(&mut empty).valid);
            assert_eq!(room_wall_height(null_mut(), -1, 96.0), 96.0);
            assert_eq!(ceiling_base(null_mut(), -1, 96.0), 96.0);
        }
    }

    #[test]
    fn wall_heights_skip_dividers_and_bad_edges() {
        let walls = Plan::new(
            r#"[{"a":{"x":0,"y":0},"b":{"x":120,"y":0},"height":108,"heightB":96},
                {"kind":"divider","a":{"x":120,"y":0},"b":{"x":120,"y":96},"height":1},
                {"kind":"railing","a":{"x":120,"y":96},"b":{"x":0,"y":96},"height":36},
                {"a":{"x":0,"y":96},"b":{"x":0,"y":0},"height":102}]"#,
        );
        let mut ring = rectangle();
        // The last index is outside the graph and must be ignored.
        let mut boundary = [0, 3, 4, 900];
        let mut edges: Vec<Stretch> = (0..4)
            .map(|i| Stretch {
                a: ring[i],
                b: ring[(i + 1) % 4],
                wall: unsafe { at(walls.0, i as i32) },
                left: 0,
                right: -1,
            })
            .collect();
        let mut rooms = [room(&mut ring, &mut boundary)];
        let mut faces = Faces {
            room: rooms.as_mut_ptr(),
            n: 1,
            edge: edges.as_mut_ptr(),
            edges: 4,
            ..Default::default()
        };
        unsafe {
            assert_eq!(room_wall_height(&mut faces, 0, 50.0), 108.0);
            (*faces.room).edges.add(3).write(6);
            assert_eq!(room_wall_height(&mut faces, 0, 50.0), 102.0);
            assert_eq!(ceiling_base(&mut faces, 0, 50.0), 102.0);
            assert_eq!(room_wall_height(&mut faces, 1, 50.0), 50.0);
        }
        let tag = Plan::new(r#"{"ceiling":{"height":90}}"#);
        unsafe {
            (*faces.room).tag = tag.0;
            assert_eq!(ceiling_base(&mut faces, 0, 50.0), 90.0);
        }
    }

    #[test]
    fn plane_placement_needs_a_finite_point_and_keeps_the_chosen_side() {
        let plan = Plan::new(r#"{"levels":[{"id":"L1","height":96}]}"#);
        let opts = Plan::new(r#"{"a":{"x":0,"y":0},"b":{"x":120,"y":0},"pitch":6}"#);
        let faces = FaceView {
            detected: None,
            rooms: &[],
            edges: &[],
        };
        let place = |p| NewCeilingPlane::prepare(plan.view(), 0, faces, opts.view(), p, 8.);
        assert!(place(v(30., f64::INFINITY)).is_none());
        assert!(place(v(20., -5.)).is_none());
        let mut draft = Plan::new(r#"{"ceilingPlanes":[]}"#);
        let (_, outline) = place(v(40., -120.)).unwrap().insert(draft.edit()).unwrap();
        assert_eq!(outline[3].y, -120.);
        let mut tree = draft.edit();
        let mut plane = tree.field(c"ceilingPlanes").into_at(0);
        plane.set_flag(c"reverse", true);
        plane.set_flag(c"_switch", true);
        plane.set_number(c"_inside", 132.);
        assert_eq!(finish_plane(plane.reborrow(), 24.).unwrap()[3].y, 120.);
        assert_eq!(plane.view().num(c"height"), 108.);
        assert!(!plane.view().has(c"_switch") && !plane.view().has(c"_inside"));
    }

    #[test]
    fn raised_rakes_clear_the_ceiling() {
        let rake = |a, b, lo, hi, target| {
            let mut plate = Plate { wall: 0, a, b };
            raise_rake(&mut plate, 100.0, lo, hi, target);
            (plate.a, plate.b)
        };
        assert_eq!(rake(96.0, 144.0, 50.0, 100.0, 110.0), (96.0, 144.0));
        assert_eq!(rake(96.0, 144.0, 50.0, 100.0, 132.0), (120.0, 144.0));
        assert_eq!(rake(144.0, 96.0, 0.0, 50.0, 132.0), (144.0, 120.0));
        assert_eq!(rake(96.0, 144.0, 0.0, 100.0, 150.0), (150.0, 150.0));
    }

    #[test]
    fn choices_match_whole_names() {
        assert!(choice_listed(c"flat|tray", c"flat"));
        assert!(choice_listed(c"flat|tray", c"tray"));
        for name in [c"", c"tra", c"trays", c"flat|tray"] {
            assert!(!choice_listed(c"flat|tray", name), "{name:?}");
        }
    }

    #[test]
    fn evidence_uses_whole_words_and_stays_in_its_buffer() {
        let mut words = Vec::new();
        evidence_words(&mut words, 8192, c"  Bath-Tub, 60\"");
        evidence_words(&mut words, 8192, c"");
        evidence_words(&mut words, 8192, c"Caf\xc3\xa9");
        assert_eq!(words, b"bath tub 60 caf ");
        assert!(has_words(&words, c"shower|bath tub"));
        assert!(has_words(&words, c"caf"));
        for phrase in [c"", c"bat", c"ub", c"tub 6", c"tub bath"] {
            assert!(!has_words(&words, phrase), "{phrase:?}");
        }
        assert!(!has_words(b"", c"tub"));
        let mut small = Vec::new();
        evidence_words(&mut small, 8, c"abcdefghij");
        assert_eq!(small, b"abcdef ");
        evidence_words(&mut small, 8, c"k");
        assert_eq!(small, b"abcdef ");
    }

    #[test]
    fn captions_split_into_at_most_ten_visible_lines() {
        let split = |s: &CStr| {
            let mut text = [1i8; 64];
            copy_label(&mut text, s);
            let (starts, n) = split_caption(&mut text);
            starts[..n]
                .iter()
                .map(|&i| buffer_text(&text[i..]).into_string().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(split(c"Great\r\n \t\n\n Room"), ["Great", " Room"]);
        assert!(split(c"").is_empty());
        assert!(split(c"\n\r").is_empty());
        assert_eq!(split(c"0\n1\n2\n3\n4\n5\n6\n7\n8\n9\na\nb").len(), 10);
    }

    #[test]
    fn labels_and_material_keys_keep_their_limits() {
        let mut out = [1i8; 4];
        copy_label(&mut out, c"Kitchen");
        assert_eq!(buffer_text(&out).as_c_str(), c"Kit");
        copy_label(&mut [], c"Kitchen");
        assert_eq!(joined(&[c"ab", c"cd"], 4).as_c_str(), c"abc");
        assert_eq!(
            material_key(c"r1", c"floor").unwrap().as_c_str(),
            c"r1:floor"
        );
        let owner = |n| CString::new(vec![b'r'; n]).unwrap();
        assert_eq!(
            material_key(&owner(761), c"floor").unwrap().count_bytes(),
            767
        );
        assert!(material_key(&owner(762), c"floor").is_none());
        assert_eq!(
            size_label(v(150.0, 125.6), FEET).as_c_str(),
            c"12'-6\" x 10'-6\""
        );
    }

    #[test]
    fn mixed_room_defaults_use_literal_keys_before_expanding_nested_fields() {
        let rows = Plan::new(
            r#"[{"id":"one","label":"One","fn":"garage","labelParts":{"dims":false}},
            {"id":"two","label":"Two","fn":"garage","labelParts":{"area":false}}]"#,
        );
        let empty = PlanRef::empty();
        let form =
            TypeForm::prepare(empty, empty, empty, empty, rows.view(), false, false).unwrap();
        let mixed = form.mixed.as_ref().unwrap().view();
        assert!(mixed.flag(c"labelParts.dims") && mixed.flag(c"labelParts.area"));
        assert!(!mixed.has(c"label") && !mixed.has(c"fn") && !mixed.has(c"labelParts.name"));
        let changes = form.expand(
            json::Owned::from_bytes(br#"{"labelParts.dims":true,"conditioned":false}"#).unwrap(),
        );
        assert!(changes.view().field(c"labelParts").flag(c"dims"));
        assert!(changes.view().has(c"conditioned"));
        assert!(!changes.view().has(c"labelParts.dims"));
        assert!(TypeForm::prepare(empty, empty, empty, empty, rows.view(), false, true).is_none());
    }

    #[test]
    fn room_type_edits_reuse_gaps_and_preserve_explicit_label_defaults() {
        let mut model=json::Owned::from_bytes(br#"{"roomTypeEdits":{"room-type-1":{},"room-type-3":{}},"settings":{"roomLabels":{"name":false}}}"#).unwrap();
        let changes = Plan::new(
            r#"{"label":"Quiet room","labelParts":{"name":false,"area":false},"_fillMode":"color","floor":""}"#,
        );
        let empty = PlanRef::empty();
        assert!(!edit_room_types(
            empty,
            empty,
            model.edit(),
            empty,
            changes.view(),
            true
        ));
        assert!(edit_room_types(
            empty,
            empty,
            model.edit(),
            empty,
            changes.view(),
            false
        ));
        let added = model.view().field(c"roomTypeEdits").field(c"room-type-2");
        assert!(added.is(c"label", c"Quiet room"));
        assert!(added.is(c"fill", c"#E9DFC9"));
        assert!(added.has(c"floor") && added.field(c"floor").kind() == NIL);
        let parts = added.field(c"labelParts");
        assert_eq!(parts.count(), 1);
        assert!(parts.has(c"area") && !parts.flag(c"area"));
    }

    #[test]
    fn room_types_follow_plan_edits_and_room_choices() {
        let library = Plan::new(
            r#"{"rooms":[{"id":"unspecified","label":"Room","living":true},
                {"id":"bath","label":"Bath","fn":"interior","living":true},
                {"id":"shop","label":"Shop","fn":"garage","living":false}]}"#,
        );
        let plan = Plan::new(
            r#"{"roomTypeEdits":{"spa":{"from":"bath","label":"Spa"},
                "bath":{"living":false},"void":{"fn":"open-below"}}}"#,
        );
        let tags = Plan::new(
            r#"[{"type":"spa"},{"type":"bath"},{"type":"bath","livingArea":true},
                {"type":"shop","name":"Den"},{"type":"deck"},{"type":"void"},{}]"#,
        );
        let types = library.view().field(c"rooms");
        let profiles = RoomProfiles {
            types,
            functions: types,
            edits: plan.view().field(c"roomTypeEdits"),
        };
        for (i, (name, kind, living, conditioned)) in [
            (c"Spa", c"interior", true, true),
            (c"Bath", c"interior", false, true),
            (c"Bath", c"interior", true, true),
            (c"Den", c"garage", false, false),
            (c"Room", c"exterior", false, false),
            (c"Room", c"open-below", false, true),
            (c"Room", c"interior", true, true),
        ]
        .into_iter()
        .enumerate()
        {
            let tag = tags.view().at(i as i32);
            assert_eq!(profiles.room_name(tag), name, "name {i}");
            assert_eq!(profiles.kind(tag), kind, "kind {i}");
            assert_eq!(profiles.counts(tag, false), living, "living {i}");
            assert_eq!(profiles.counts(tag, true), conditioned, "conditioned {i}");
        }
    }

    #[test]
    fn elevation_and_label_changes_use_only_the_original_center_and_overrides() {
        let old = Plan::new(r#"{"labelSpec":{"x":5,"y":0}}"#);
        let mut draft = Plan::new(
            r#"{"_floorElevation":130.0001,"_ceilingElevation":200,"_rough":88,"_finished":94,"_flat":false,
        "labelSpec":{"x":5,"y":22,"absolute":true}}"#,
        );
        assert!(room_dimensions_edit(
            draft.edit(),
            old.view(),
            v(80., 30.),
            96.,
            120.
        ));
        assert_eq!(floor_adjustment(draft.view()), 10.);
        let ceiling = draft.view().field(c"ceiling");
        assert_eq!(ceiling.num(c"height"), 104.5);
        assert!(ceiling.flag(c"followRoof"));
        let label = draft.view().field(c"labelSpec");
        assert_eq!((label.num(c"x"), label.num(c"y")), (85., 22.));
        assert!(!draft.view().has(c"_floorElevation") && !draft.view().has(c"_rough"));
        draft.edit().set_number(c"_finished", 600.);
        assert!(!room_dimensions_edit(
            draft.edit(),
            old.view(),
            v(0., 0.),
            96.,
            120.
        ));
    }

    #[test]
    fn changing_the_room_finish_keeps_only_real_overrides() {
        let library = Plan::new(r#"{"rooms":[{"id":"bath","floor":"stone","ceiling":"white"}]}"#);
        let mut plan = Plan::new(
            r#"{"roomTags":[{"id":"r","type":"bath"}],"materials":{"r:floor":"custom"},"roomTypeEdits":{"bath":{"floor":"tile"}}}"#,
        );
        assert!(paint_surface(library.view(), plan.edit(), 0, c"floor", c""));
        assert!(plan.view().field(c"materials").is(c"r:floor", c"tile"));
        let mut draft =
            Plan::new(r#"{"_labelParts":true,"_labelPosition":true,"labelSpec":{"x":2,"size":5}}"#);
        let mut tree = plan.edit();
        let Some([mut tags, materials, edits]) =
            tree.split_fields([c"roomTags", c"materials", c"roomTypeEdits"])
        else {
            panic!()
        };
        let mut room = tags.at(0);
        room.ensure_object(c"labelOptions").set_flag(c"show", false);
        apply_room_label(
            room.reborrow(),
            draft.edit(),
            PlanRef::empty(),
            PlanRef::empty(),
        );
        assert!(!room.view().has(c"labelOptions"));
        assert_eq!(draft.view().field(c"labelSpec").count(), 1);
        RoomProfiles::with_edits(library.view(), edits.view()).assign(room, materials, c"bath");
        assert!(plan.view().field(c"materials").is(c"r:ceiling", c"white"));
    }

    #[test]
    fn room_options_are_repaired_in_place() {
        let mut tag = Plan::new(
            r#"{"floorOffset":-500,"roofOver":1,"labelOptions":{"show":"no"},
                "labelSpec":{"absolute":true,"x":5,"size":900,"angle":"up"},
                "ceiling":{"type":"dome","direction":"z","traySides":"sloped",
                    "height":10,"pitch":30,"flip":true,"trayCrown":0}}"#,
        );
        clean_room_options(&mut tag.edit());
        let tag = tag.view();
        assert!(tag.field(c"floorOffset").is_null());
        assert_eq!(tag.field(c"structure").num(c"floorOffset"), -120.0);
        assert!(tag.field(c"roofOver").is_null());
        assert!(tag.field(c"labelOptions").is_null());
        let label = tag.field(c"labelSpec");
        assert!(label.field(c"absolute").is_null() && label.field(c"angle").is_null());
        assert_eq!((label.num(c"x"), label.num(c"size")), (5.0, 120.0));
        let ceiling = tag.field(c"ceiling");
        assert_eq!(ceiling.text(c"type"), c"flat");
        assert!(ceiling.field(c"direction").is_null());
        assert_eq!(ceiling.text(c"traySides"), c"sloped");
        assert_eq!(
            (ceiling.num(c"height"), ceiling.num(c"pitch")),
            (24.0, 24.0)
        );
        assert!(ceiling.flag(c"flip") && ceiling.field(c"trayCrown").is_null());
    }

    #[test]
    fn ceiling_planes_need_a_floor_a_line_and_a_direction() {
        let mut plan = Plan::new(
            r#"{"levels":[{"id":"L1"}],"ceilingPlanes":[
                {"id":"lost","levelId":"L9","a":{"x":0,"y":0},"b":{"x":9,"y":0},"up":{"x":0,"y":1}},
                {"id":"ok","levelId":"L1","a":{"x":0,"y":0},"b":{"x":100,"y":0},
                    "up":{"x":0,"y":5},"depth":60,"height":5000},
                {"id":"flat","levelId":"L1","a":{"x":0,"y":0},"b":{"x":100,"y":0},"up":{"x":0,"y":0}},
                {"id":"short","levelId":"L1","a":{"x":0,"y":0},"b":{"x":0.5,"y":0},"up":{"x":0,"y":1}}]}"#,
        );
        normalize_ceiling_planes(&mut plan.edit());
        let planes = plan.view().field(c"ceilingPlanes");
        assert_eq!(planes.count(), 2);
        let first = planes.at(0);
        assert_eq!(first.id(), c"ok");
        assert_eq!((first.num(c"height"), first.num(c"pitch")), (1200.0, 4.0));
        let expected = [v(0.0, 0.0), v(100.0, 0.0), v(100.0, 60.0), v(0.0, 60.0)];
        let mut corners = [V::default(); 4];
        unsafe {
            ceiling_corners(
                at(get(plan.0, native(c"ceilingPlanes")), 0),
                corners.as_mut_ptr(),
            )
        };
        assert!(corners.iter().zip(expected).all(|(&p, q)| near(p, q)));
        assert!(near(planes.at(1).point(c"up"), v(0.0, 1.0)));
    }

    #[test]
    fn room_lists_sort_by_order_then_label() {
        let mut types = Plan::new(
            r#"[{"label":"zoo"},{"label":"Attic"},{"label":"Den","order":9},{"label":"bath","order":500}]"#,
        );
        types.edit().sort_rows(compare_types);
        let labels: Vec<_> = types.view().children().map(|t| t.text(c"label")).collect();
        assert_eq!(labels, [c"Den", c"Attic", c"bath", c"zoo"]);
        let mut rows = Plan::new(
            r#"[{"name":"b","standard":5},{"name":"A","standard":5},{"name":"c","standard":8}]"#,
        );
        rows.edit().sort_rows(by_area);
        let names: Vec<_> = rows.view().children().map(|t| t.text(c"name")).collect();
        assert_eq!(names, [c"c", c"A", c"b"]);
    }
}
