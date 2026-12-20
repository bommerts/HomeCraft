use crate::*;
use std::{
    cell::RefCell,
    ffi::{CStr, CString},
    rc::Rc,
};

const STOCK_NAMES: [&CStr; 10] = [
    c"2x3",
    c"2x4",
    c"2x6",
    c"2x8",
    c"2x10",
    c"2x12",
    c"I-9.5",
    c"I-11.875",
    c"I-14",
    c"I-16",
];

const sizes: &[Lumber; 10] = &[
    Lumber {
        size: STOCK_NAMES[0].as_ptr().cast_mut(),
        depth: 2.5f64,
        width: 1.5f64,
        floor_span: 0.0f64,
        ceiling_span: 0.0f64,
        nominal: 3,
    },
    Lumber {
        size: STOCK_NAMES[1].as_ptr().cast_mut(),
        depth: 3.5f64,
        width: 1.5f64,
        floor_span: 0.0f64,
        ceiling_span: 138.0f64,
        nominal: 4,
    },
    Lumber {
        size: STOCK_NAMES[2].as_ptr().cast_mut(),
        depth: 5.5f64,
        width: 1.5f64,
        floor_span: 129.0f64,
        ceiling_span: 217.0f64,
        nominal: 6,
    },
    Lumber {
        size: STOCK_NAMES[3].as_ptr().cast_mut(),
        depth: 7.25f64,
        width: 1.5f64,
        floor_span: 170.0f64,
        ceiling_span: 286.0f64,
        nominal: 8,
    },
    Lumber {
        size: STOCK_NAMES[4].as_ptr().cast_mut(),
        depth: 9.25f64,
        width: 1.5f64,
        floor_span: 216.0f64,
        ceiling_span: 360.0f64,
        nominal: 10,
    },
    Lumber {
        size: STOCK_NAMES[5].as_ptr().cast_mut(),
        depth: 11.25f64,
        width: 1.5f64,
        floor_span: 263.0f64,
        ceiling_span: 420.0f64,
        nominal: 12,
    },
    Lumber {
        size: STOCK_NAMES[6].as_ptr().cast_mut(),
        depth: 9.5f64,
        width: 2.5f64,
        floor_span: 192.0f64,
        ceiling_span: 300.0f64,
        nominal: 0,
    },
    Lumber {
        size: STOCK_NAMES[7].as_ptr().cast_mut(),
        depth: 11.875f64,
        width: 2.5f64,
        floor_span: 234.0f64,
        ceiling_span: 360.0f64,
        nominal: 0,
    },
    Lumber {
        size: STOCK_NAMES[8].as_ptr().cast_mut(),
        depth: 14.0f64,
        width: 2.5f64,
        floor_span: 264.0f64,
        ceiling_span: 400.0f64,
        nominal: 0,
    },
    Lumber {
        size: STOCK_NAMES[9].as_ptr().cast_mut(),
        depth: 16.0f64,
        width: 2.5f64,
        floor_span: 288.0f64,
        ceiling_span: 440.0f64,
        nominal: 0,
    },
];
fn stock_index(name: &CStr) -> Option<usize> {
    STOCK_NAMES.iter().position(|&s| s == name)
}

/// A position in the fixed lumber table. Only the C interface needs
/// an address. Roof layout can step between sizes without comparing
/// pointers or assuming that two promoted constants have the same address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct FramingStock(usize);

impl FramingStock {
    const LARGEST_BOARD: usize = 5;
    const SMALLEST_RAFTER: usize = 2;

    pub(crate) fn named(name: &CStr) -> Self {
        Self(stock_index(name).unwrap_or(1))
    }

    pub(crate) fn specified(data: PlanRef<'_>, key: &CStr, fallback: &CStr) -> Self {
        let name = data.text(key);
        Self::named(if name.is_empty() || name == c"auto" {
            fallback
        } else {
            name
        })
    }

    pub(crate) fn joist(plan: PlanRef<'_>, level: PlanRef<'_>, ceiling: bool) -> Self {
        Self(joist_index(plan, level, ceiling))
    }

    pub(crate) fn header(plan: PlanRef<'_>, width: f64) -> Self {
        Self(header_stock_index(
            plan.settings().field(c"headerTable"),
            width,
        ))
    }

    fn for_depth(depth: f64) -> Self {
        let mut best = 0;
        for (index, row) in sizes.iter().enumerate() {
            let distance = (row.depth - depth).abs();
            if distance < 0.06 {
                return Self(index);
            }
            if index <= Self::LARGEST_BOARD && distance < (sizes[best].depth - depth).abs() {
                best = index
            }
        }
        Self(best)
    }

    pub(crate) fn rafter(depth: f64, thickness: f64, secant: f64) -> Self {
        if depth > 1. {
            return Self::for_depth(depth);
        }
        if thickness > 0. {
            let mut index = Self::LARGEST_BOARD;
            while index > Self::SMALLEST_RAFTER && sizes[index].depth > thickness / secant - 1. {
                index -= 1;
            }
            return Self(index);
        }
        Self::named(c"2x8")
    }

    pub(crate) fn edge_board(self, ridge: bool, secant: f64) -> Self {
        let mut index = (self.0 + 1).min(Self::LARGEST_BOARD);
        while ridge && index < Self::LARGEST_BOARD && sizes[index].depth < self.depth() * secant {
            index += 1;
        }
        Self(index)
    }

    pub(crate) fn name(self) -> &'static CStr {
        STOCK_NAMES[self.0]
    }
    pub(crate) fn width(self) -> f64 {
        sizes[self.0].width
    }
    pub(crate) fn depth(self) -> f64 {
        sizes[self.0].depth
    }
    fn native(self) -> *mut Lumber {
        std::ptr::from_ref(&sizes[self.0]).cast_mut()
    }
}

fn beam_label(depth: f64) -> &'static CStr {
    if depth == 11.875 {
        c"11 7/8\" I-joist"
    } else if depth == 9.5 {
        c"9 1/2\" I-joist"
    } else if depth == 14.0 {
        c"14\" I-joist"
    } else {
        c"16\" I-joist"
    }
}

/// # Safety
/// A non-null name must be terminated. Treat the returned stock as read-only.
#[no_mangle]
pub unsafe extern "C" fn lumber(name: *mut i8) -> *mut Lumber {
    let name = if name.is_null() {
        c""
    } else {
        CStr::from_ptr(name)
    };
    FramingStock::named(name).native()
}

/// # Safety
/// The stock and its name must be readable. The returned label is borrowed.
#[no_mangle]
pub unsafe extern "C" fn stock_label(stock: *mut Lumber) -> *mut i8 {
    let Some(stock) = stock.as_ref() else {
        return c"".as_ptr().cast_mut();
    };
    if stock.nominal != 0 {
        stock.size
    } else {
        beam_label(stock.depth).as_ptr().cast_mut()
    }
}

#[no_mangle]
pub extern "C" fn stock_depth(depth: f64) -> *mut Lumber {
    FramingStock::for_depth(depth).native()
}

fn automatic_joist(level: PlanRef<'_>) -> usize {
    let depth = level.number(c"floorThickness", 12.);
    (7..sizes.len())
        .rev()
        .find(|&i| sizes[i].depth <= depth + 1e-6)
        .or_else(|| {
            (0..6)
                .rev()
                .find(|&i| sizes[i].depth <= depth - 0.75 + 1e-6)
        })
        .unwrap_or(1)
}

pub(crate) fn joist_index(plan: PlanRef<'_>, level: PlanRef<'_>, ceiling: bool) -> usize {
    let (size, fallback) = if ceiling {
        (c"ceilingSize", c"ceilingJoistSize")
    } else {
        (c"floorSize", c"joistSize")
    };
    let local = level.field(c"framing").text(size);
    let name = if local.is_empty() {
        plan.settings().text(fallback)
    } else {
        local
    };
    stock_index(name).unwrap_or_else(|| if ceiling { 2 } else { automatic_joist(level) })
}

/// # Safety
/// Both nodes are readable. The result belongs to the read-only stock table.
#[no_mangle]
pub unsafe extern "C" fn joist_stock(p: *mut Json, level: *mut Json, ceiling: bool) -> *mut Lumber {
    unsafe { FramingStock::joist(PlanRef::from_raw(p), PlanRef::from_raw(level), ceiling) }.native()
}

fn header_stock_index(table: PlanRef<'_>, width: f64) -> usize {
    let mut best = None;
    let mut largest = None;
    for row in table.children() {
        let size = row.text(c"size");
        let limit = row.num(c"upTo");
        if size.is_empty() || limit <= 0.0 {
            continue;
        }
        if largest.is_none_or(|(v, _)| limit > v) {
            largest = Some((limit, size))
        }
        if limit >= width - 1e-6 && best.is_none_or(|(v, _)| limit < v) {
            best = Some((limit, size))
        }
    }
    if let Some((_, name)) = best.or(largest) {
        return stock_index(name).unwrap_or(5);
    }
    DEFAULT_HEADERS
        .iter()
        .find(|&&(up_to, _)| width <= up_to + 1e-6)
        .map_or(5, |&(_, i)| i)
}

/// # Safety
/// The plan must be readable. The result belongs to the read-only stock table.
#[no_mangle]
pub unsafe extern "C" fn header_stock(p: *mut Json, width: f64) -> *mut Lumber {
    FramingStock::header(unsafe { PlanRef::from_raw(p) }, width).native()
}

fn group_name(group: i32) -> &'static CStr {
    match group {
        FRAME_FLOOR => c"floor",
        FRAME_CEILING => c"ceiling",
        FRAME_ROOF => c"roof",
        FRAME_WALL => c"wall",
        _ => c"general",
    }
}

#[no_mangle]
pub extern "C" fn frame_group(group: i32) -> *mut i8 {
    group_name(group).as_ptr().cast_mut()
}

fn frame_category(key: &CStr) -> i32 {
    match key.to_bytes().split(|&b| b == b':').next() {
        Some(b"floor") => FRAME_FLOOR,
        Some(b"ceiling") => FRAME_CEILING,
        Some(b"roof") => FRAME_ROOF,
        Some(b"wall") => FRAME_WALL,
        _ => FRAME_OTHER,
    }
}

/// # Safety
/// A supplied name must be terminated.
#[no_mangle]
pub unsafe extern "C" fn group_id(name: *mut i8) -> i32 {
    if name.is_null() {
        return FRAME_OTHER;
    }
    frame_category(unsafe { CStr::from_ptr(name) })
}

fn owner_name(group: i32, parent: PlanRef<'_>) -> CString {
    if parent.is_null() {
        CString::default()
    } else {
        bounded_label(&[group_name(group), c":", parent.id()], 511)
    }
}

fn frame_collection(group: i32) -> Option<&'static CStr> {
    match group {
        FRAME_ROOF => Some(c"roofPlanes"),
        FRAME_WALL => Some(c"walls"),
        FRAME_FLOOR | FRAME_CEILING => Some(c"levels"),
        _ => None,
    }
}

fn frame_parent<'a>(plan: PlanRef<'a>, key: &CStr) -> PlanRef<'a> {
    let Some(group) = frame_collection(frame_category(key)) else {
        return PlanRef::empty();
    };
    // Imported IDs can contain additional colons.
    let Some(split) = key.to_bytes().iter().position(|&b| b == b':') else {
        return PlanRef::empty();
    };
    let Ok(id) = CStr::from_bytes_with_nul(&key.to_bytes_with_nul()[split + 1..]) else {
        return PlanRef::empty();
    };
    if id.is_empty() {
        return PlanRef::empty();
    }
    plan.field(group).find_id(id)
}

unsafe fn parent_object(p: *mut Json, key: *mut i8) -> *mut Json {
    if key.is_null() {
        return null_mut();
    }
    unsafe { frame_parent(PlanRef::from_raw(p), CStr::from_ptr(key)) }
        .as_ptr()
        .cast_mut()
}

fn automatic_frame(plan: PlanRef<'_>, group: i32) -> bool {
    plan.settings()
        .field(c"framingAuto")
        .option(group_name(group), true)
}

pub(crate) fn retained_frame(plan: PlanRef<'_>, group: i32, parent: PlanRef<'_>) -> bool {
    if parent.is_null() {
        return false;
    }
    if group == FRAME_WALL {
        return parent.flag(c"retainFraming");
    }
    let held = plan.field(c"framingRetained");
    if held.count() == 0 {
        return false;
    }
    let key = owner_name(group, parent);
    held.children().any(|s| s.as_text() == key.as_c_str())
}

/// # Safety
/// The plan is null or readable.
#[no_mangle]
pub unsafe extern "C" fn frame_auto(p: *mut Json, group: i32) -> bool {
    automatic_frame(unsafe { PlanRef::from_raw(p) }, group)
}

/// # Safety
/// The plan and optional owner are readable.
#[no_mangle]
pub unsafe extern "C" fn frame_retained(p: *mut Json, group: i32, parent: *mut Json) -> bool {
    unsafe { retained_frame(PlanRef::from_raw(p), group, PlanRef::from_raw(parent)) }
}

pub(crate) fn member_length(m: &Timber) -> f64 {
    let d = plus(m.b, times(m.a, -1.));
    sqrt(dot3(d, d))
}

/// # Safety
/// The caller supplies an initialized timber.
#[no_mangle]
pub unsafe extern "C" fn timber_length(m: *mut Timber) -> f64 {
    unsafe { m.as_ref() }.map_or(0., member_length)
}

const MAX_MEMBERS: i32 = 65_536;
const MAX_NOTES: i32 = 4_096;
const MAX_NOTE_POINTS: i32 = 65_536;

fn checked_timber(mut m: Timber) -> Option<Timber> {
    let length = member_length(&m);
    if !(length + m.width + m.depth).is_finite()
        || length < 0.01
        || m.depth <= 0.
        || m.width <= 0.
        || m.level.is_null()
    {
        return None;
    }
    if dot3(m.axis, m.axis) < 0.01 {
        m.axis = vertical_axis();
    }
    Some(m)
}

fn note_region(ring: PlanRef<'_>, total: i32) -> Vec<V> {
    if (3..=2048).contains(&ring.count()) && (0..=MAX_NOTE_POINTS - ring.count()).contains(&total) {
        ring.children().map(|point| point.xy()).collect()
    } else {
        Vec::new()
    }
}

struct FrameCaption {
    note: FrameNote,
    outline: Vec<V>,
}

/// Generation borrows a single output buffer. No array addresses survive
/// a push, and trimming a note also drops its outline.
#[derive(Default)]
pub(crate) struct FrameDraft {
    items: Vec<Timber>,
    notes: Vec<FrameCaption>,
    prior_notes: usize,
    note_points: i32,
    pub(crate) limited: bool,
    pub(crate) subfloor: f64,
    pub(crate) sheathing: f64,
}

impl FrameDraft {
    pub(crate) fn len(&self) -> i32 {
        self.items.len() as i32
    }
    pub(crate) fn timbers(&self) -> &[Timber] {
        &self.items
    }
    pub(crate) fn add(&mut self, m: Timber) -> bool {
        if self.limited || self.len() >= MAX_MEMBERS {
            self.limited = true;
            return false;
        }
        let Some(m) = checked_timber(m) else {
            return false;
        };
        self.items.push(m);
        true
    }

    pub(crate) fn note_points(&mut self, note: FrameNote, ring: &[V]) {
        let outline = if (3..=2048).contains(&ring.len())
            && self.note_points <= MAX_NOTE_POINTS - ring.len() as i32
        {
            ring.to_vec()
        } else {
            Vec::new()
        };
        self.add_note(note, outline);
    }

    pub(crate) fn note(&mut self, note: FrameNote, ring: PlanRef<'_>) {
        self.add_note(note, note_region(ring, self.note_points));
    }

    fn add_note(&mut self, mut note: FrameNote, outline: Vec<V>) {
        if self.prior_notes + self.notes.len() >= MAX_NOTES as usize {
            self.limited = true;
            return;
        }
        note.region = null_mut();
        note.points = outline.len() as i32;
        self.note_points += note.points;
        self.notes.push(FrameCaption { note, outline });
    }

    /// # Safety
    /// The input is an exclusive native frame with its initialized prefixes
    /// and CRT allocations intact. Native callers retain the old note regions.
    pub(crate) unsafe fn extend_native(raw: *mut HouseFrame, generate: impl FnOnce(&mut Self)) {
        let Some(out) = (unsafe { raw.as_mut() }) else {
            return;
        };
        if !(0..=MAX_MEMBERS).contains(&out.n)
            || out.n > out.cap
            || (out.cap > 0 && out.items.is_null())
            || !(0..=MAX_NOTES).contains(&out.count)
            || out.count > out.capacity
            || (out.capacity > 0 && out.notes.is_null())
            || !(0..=MAX_NOTE_POINTS).contains(&out.note_points)
        {
            out.limited = true;
            return;
        }
        let mut draft = Self {
            prior_notes: out.count as usize,
            note_points: out.note_points,
            limited: out.limited,
            subfloor: out.subfloor,
            sheathing: out.sheathing,
            ..Self::default()
        };
        // Blocking can refer to members already present in the C frame.
        // The copy ends the array borrow before any CRT allocation can move.
        if out.n > 0 {
            draft.items.extend_from_slice(unsafe {
                std::slice::from_raw_parts(out.items, out.n as usize)
            });
        }
        generate(&mut draft);
        unsafe { draft.transfer(out) }
    }

    /// # Safety
    /// The destination has the valid native prefix used to seed this draft,
    /// or is empty for a complete frame.
    unsafe fn transfer(self, out: &mut HouseFrame) {
        out.subfloor = self.subfloor;
        out.sheathing = self.sheathing;
        out.limited = self.limited;
        for m in self.items.into_iter().skip(out.n as usize) {
            if !unsafe {
                json::crt_append(
                    &mut out.items,
                    &mut out.n,
                    &mut out.cap,
                    m,
                    256,
                    MAX_MEMBERS,
                )
            } {
                out.limited = true;
                break;
            }
        }
        for FrameCaption { mut note, outline } in self.notes {
            note.region = json::crt_copy(&outline);
            if !unsafe {
                json::crt_append(
                    &mut out.notes,
                    &mut out.count,
                    &mut out.capacity,
                    note,
                    16,
                    MAX_NOTES,
                )
            } {
                unsafe { free(note.region.cast()) };
                out.limited = true;
                break;
            }
        }
        out.note_points = self.note_points;
    }
}

/// # Safety
/// The native frame uniquely owns its CRT arrays. The member's linked
/// rows and strings must remain readable for the lifetime of the frame.
#[no_mangle]
pub unsafe extern "C" fn frame_add(f: *mut HouseFrame, m: Timber) -> bool {
    let Some(f) = (unsafe { f.as_mut() }) else {
        return false;
    };
    if f.limited || f.n >= MAX_MEMBERS {
        f.limited = true;
        return false;
    }
    let Some(m) = checked_timber(m) else {
        return false;
    };
    let added =
        unsafe { json::crt_append(&mut f.items, &mut f.n, &mut f.cap, m, 256, MAX_MEMBERS) };
    f.limited = !added;
    added
}

/// # Safety
/// The frame exclusively owns its arrays. The optional ring is readable.
/// With no copied ring, an accepted note transfers any CRT region it owns.
#[no_mangle]
pub unsafe extern "C" fn frame_note(f: *mut HouseFrame, mut note: FrameNote, region: *mut Json) {
    let Some(f) = (unsafe { f.as_mut() }) else {
        return;
    };
    if f.count >= MAX_NOTES {
        f.limited = true;
        return;
    }
    let outline = note_region(unsafe { PlanRef::from_raw(region) }, f.note_points);
    if !outline.is_empty() {
        note.points = outline.len() as i32;
        note.region = json::crt_copy(&outline);
    }
    if unsafe {
        json::crt_append(
            &mut f.notes,
            &mut f.count,
            &mut f.capacity,
            note,
            16,
            MAX_NOTES,
        )
    } {
        f.note_points += outline.len() as i32;
    } else {
        if !outline.is_empty() {
            unsafe { free(note.region.cast()) }
        }
        f.limited = true;
    }
}

fn empty_frame() -> HouseFrame {
    // SAFETY: the native layout contains only numbers, booleans and
    // nullable pointers. All zeroes is the ABI's empty value.
    unsafe { zeroed() }
}

/// # Safety
/// The frame still owns the distinct CRT allocations returned by the
/// native frame API. No other caller may be using them.
#[no_mangle]
pub unsafe extern "C" fn free_frame(f: *mut HouseFrame) {
    let Some(out) = (unsafe { f.as_mut() }) else {
        return;
    };
    let f = std::mem::replace(out, empty_frame());
    if !f.notes.is_null() && f.count > 0 && f.count <= f.capacity {
        // SAFETY: the count covers the initialized prefix only.
        for note in unsafe { std::slice::from_raw_parts(f.notes, f.count as usize) } {
            unsafe { free(note.region.cast()) }
        }
    }
    unsafe {
        free(f.notes.cast());
        free(f.items.cast());
    }
}

fn geometry_point(g: PlanRef<'_>, index: i32) -> V3 {
    V3 {
        x: g.at(index).as_number(0.),
        y: g.at(index + 1).as_number(0.),
        z: g.at(index + 2).as_number(0.),
    }
}

pub(crate) fn member_ends(item: PlanRef<'_>) -> Option<(V, V)> {
    let g = item.field(c"g");
    if g.count() < 8 || item.field(c"role").is_null() {
        return None;
    }
    let a = geometry_point(g, 0);
    let b = geometry_point(g, 3);
    Some((v(a.x, a.z), v(b.x, b.z)))
}

pub(crate) fn set_member_ends(mut item: PlanEdit<'_>, a: V, b: V) {
    let mut g = item.field(c"g");
    if g.view().count() < 8 {
        return;
    }
    for (i, n) in [(0, a.x), (2, a.y), (3, b.x), (5, b.y)] {
        g.at(i).update_scalar(round(n * 1000.) / 1000.);
    }
}

/// # Safety
/// The row is readable. The two result slots are writable on success.
#[no_mangle]
pub unsafe extern "C" fn frame_endpoints(o: *mut Json, a: *mut V, b: *mut V) -> bool {
    let Some((start, end)) = member_ends(unsafe { PlanRef::from_raw(o) }) else {
        return false;
    };
    if a.is_null() || b.is_null() {
        return false;
    }
    unsafe {
        a.write(start);
        b.write(end);
    }
    true
}

/// # Safety
/// The member is editable, including its coordinates.
#[no_mangle]
pub unsafe extern "C" fn frame_set_ends(o: *mut Json, a: V, b: V) {
    set_member_ends(unsafe { PlanEdit::from_raw(o) }, a, b)
}

fn vertical_axis() -> V3 {
    V3 {
        x: 0.,
        y: 1.,
        z: 0.,
    }
}

fn set_axis(m: &mut Timber, role: &CStr) {
    let d = normalized(plus(m.b, times(m.a, -1.)));
    if role == c"roof-beam" {
        m.axis = vertical_axis()
    } else if hypot(d.x, d.z) > 1e-8 {
        m.axis = normalized(plus(vertical_axis(), times(d, -d.y)))
    }
}

/// Readable assembly links and text live as long as the borrowed plan.
/// The geometry does not require any native pointer access.
pub(crate) struct FrameMember<'a> {
    geometry: Timber,
    item: PlanRef<'a>,
    level: PlanRef<'a>,
    parent: PlanRef<'a>,
    role: &'a CStr,
    size: &'a CStr,
    chord: &'a CStr,
}

impl<'a> FrameMember<'a> {
    fn decode(plan: PlanRef<'a>, item: PlanRef<'a>) -> Option<Self> {
        let g = item.field(c"g");
        let levels = plan.field(c"levels");
        let level = levels.find_id(item.text(c"levelId"));
        let role = item.text(c"role");
        if level.is_null() || g.kind() != ARRAY || g.count() < 8 || role.is_empty() {
            return None;
        }
        let index = stock_index(item.text(c"size")).unwrap_or(1);
        let stock = &sizes[index];
        let draw = levels.find_id(item.text(c"planLevelId"));
        let mut geometry = Timber {
            a: geometry_point(g, 0),
            b: geometry_point(g, 3),
            axis: geometry_point(g, 8),
            width: g.at(6).as_number(stock.width),
            depth: g.at(7).as_number(stock.depth),
            precut: item.num(c"studFor"),
            span: item.field(c"truss").num(c"span"),
            group: frame_category(item.text(c"group")),
            plies: clamp(item.num(c"plies"), 0., 16.) as i32,
            plumb: item.flag(c"plumb"),
            ..Timber::default()
        };
        if dot3(geometry.axis, geometry.axis) < 0.25 {
            geometry.axis = vertical_axis()
        }
        let label = item.text(c"label");
        let label = if label.is_empty() {
            item.field(c"truss").text(c"label")
        } else {
            label
        };
        copy_label(&mut geometry.label, label);
        Some(Self {
            geometry,
            item,
            level: if draw.is_null() { level } else { draw },
            parent: frame_parent(plan, item.text(c"owner")),
            role,
            size: STOCK_NAMES[index],
            chord: item.text(c"chord"),
        })
    }
    fn valid(&self) -> bool {
        let m = &self.geometry;
        let length = member_length(m);
        length.is_finite() && length > 0.01 && m.width > 0. && m.depth > 0.
    }

    pub(crate) fn read(plan: PlanRef<'a>, item: PlanRef<'a>) -> Option<Self> {
        Self::decode(plan, item).filter(Self::valid)
    }

    fn follow(&mut self, library: PlanRef<'_>, plan: PlanRef<'_>) {
        if self.parent.is_null() {
            if let Some(name) = follow_member(
                library,
                plan,
                self.level,
                &mut self.geometry,
                self.role,
                self.item.text(c"follow"),
            ) {
                self.role = name;
            }
        }
    }

    // Legacy callers borrow the strings and rows only until the next
    // drawing change. Keep native fields out of the calculations above.
    pub(crate) fn native(&self) -> Timber {
        Timber {
            level: self.level.as_ptr().cast_mut(),
            parent: self.parent.as_ptr().cast_mut(),
            source: self.item.as_ptr().cast_mut(),
            role: self.role.as_ptr().cast_mut(),
            size: self.size.as_ptr().cast_mut(),
            chord: self.chord.as_ptr().cast_mut(),
            ..self.geometry
        }
    }

    pub(crate) fn move_end(mut self, first: bool, dest: V) -> Option<MemberRecord> {
        let m = &mut self.geometry;
        let endpoint = if first { &mut m.a } else { &mut m.b };
        endpoint.x = dest.x;
        endpoint.z = dest.y;
        if member_length(m) < 1. {
            return None;
        }
        set_axis(m, self.role);
        Some(MemberRecord::read(
            m,
            self.level,
            self.parent,
            self.role,
            self.size,
            self.chord,
        ))
    }
}

/// # Safety
/// The trees remain unchanged while using any borrowed pointer in the
/// result. The output must have room for a complete timber.
#[no_mangle]
pub unsafe extern "C" fn read_timber(p: *mut Json, o: *mut Json, m: *mut Timber) -> bool {
    if m.is_null() {
        return false;
    }
    let Some(member) = (unsafe { FrameMember::decode(PlanRef::from_raw(p), PlanRef::from_raw(o)) })
    else {
        return false;
    };
    // Native readers also inspect decoded geometry on validation failure.
    unsafe { m.write(member.native()) }
    member.valid()
}

/// A complete independent record, including the fields which may be
/// owned by the very member being overwritten.
pub(crate) struct MemberRecord {
    level: CString,
    owner: CString,
    group: i32,
    role: CString,
    size: CString,
    chord: CString,
    label: CString,
    values: [f64; 11],
    plumb: bool,
    span: f64,
    plies: i32,
    precut: f64,
}

impl MemberRecord {
    pub(crate) fn read(
        m: &Timber,
        level: PlanRef<'_>,
        parent: PlanRef<'_>,
        role: &CStr,
        size: &CStr,
        chord: &CStr,
    ) -> Self {
        let values = [
            m.a.x, m.a.y, m.a.z, m.b.x, m.b.y, m.b.z, m.width, m.depth, m.axis.x, m.axis.y,
            m.axis.z,
        ]
        .map(|x| round(x * 1000.) / 1000.);
        Self {
            level: level.id().to_owned(),
            owner: owner_name(m.group, parent),
            group: m.group,
            role: role.to_owned(),
            size: size.to_owned(),
            chord: chord.to_owned(),
            label: fixed_cstr(&m.label).to_owned(),
            values,
            plumb: m.plumb,
            span: m.span,
            plies: m.plies,
            precut: m.precut,
        }
    }

    /// # Safety
    /// Row links and optional terminated strings in this timber are
    /// readable during the copy. Nothing is borrowed by the result.
    pub(crate) unsafe fn capture(m: &Timber) -> Self {
        // SAFETY: the three supplied strings are optional and valid
        // for the duration of this call. Copy them into the record.
        unsafe fn text<'a>(s: *mut i8) -> &'a CStr {
            if s.is_null() {
                c""
            } else {
                unsafe { CStr::from_ptr(s) }
            }
        }
        unsafe {
            Self::read(
                m,
                PlanRef::from_raw(m.level),
                PlanRef::from_raw(m.parent),
                text(m.role),
                text(m.size),
                text(m.chord),
            )
        }
    }

    pub(crate) fn update(&self, mut target: PlanEdit<'_>) {
        if self.owner.is_empty() {
            target.unset(c"owner")
        } else {
            target.set_text(c"owner", &self.owner)
        }
        target.set_numbers(c"g", &self.values);
        target.set_text(c"group", group_name(self.group));
        target.set_text(c"role", &self.role);
        target.set_text(c"size", &self.size);
        if self.plumb {
            target.set_flag(c"plumb", true)
        } else {
            target.unset(c"plumb")
        }
        for (key, value) in [(c"chord", &self.chord), (c"label", &self.label)] {
            if value.is_empty() {
                target.unset(key)
            } else {
                target.set_text(key, value)
            }
        }
        if self.span > 0. {
            let mut truss = target.ensure_object(c"truss");
            truss.set_text(c"label", &self.label);
            truss.set_number(c"span", self.span)
        } else {
            target.unset(c"truss")
        }
        if self.plies == 0 {
            target.unset(c"plies")
        } else {
            target.set_number(c"plies", f64::from(self.plies))
        }
        if self.precut == 0. {
            target.unset(c"studFor")
        } else {
            target.set_number(c"studFor", self.precut)
        }
    }

    fn new_row(&self) -> json::Owned {
        let mut target = json::Owned::empty_object();
        target.edit().set_text(c"id", &entity_name(b'f'));
        target.edit().set_text(c"levelId", &self.level);
        self.update(target.edit());
        target
    }
    pub(crate) fn append(&self, mut plan: PlanEdit<'_>) -> Option<i32> {
        let n = plan.view().field(c"framingMembers").count();
        if n >= 24000 {
            return None;
        }
        plan.default_array(c"framingMembers");
        plan.field(c"framingMembers")
            .append_owned(self.new_row())
            .then_some(n)
    }
}

/// # Safety
/// The timber and its links are readable. The supplied target, or the
/// plan if inserting, is editable after the snapshot. The returned row
/// belongs to its original owner.
#[no_mangle]
pub unsafe extern "C" fn write_timber(
    p: *mut Json,
    m: *mut Timber,
    target: *mut Json,
) -> *mut Json {
    let Some(m) = (unsafe { m.as_ref() }) else {
        return null_mut();
    };
    let record = unsafe { MemberRecord::capture(m) };
    if !target.is_null() {
        record.update(unsafe { PlanEdit::from_raw(target) });
        return target;
    }
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let Some(i) = record.append(plan.reborrow()) else {
        return null_mut();
    };
    plan.field(c"framingMembers").at(i).as_mut_ptr()
}

fn ensure_framing_plan(plan: &mut PlanEdit<'_>) {
    if !matches!(plan.view().field(c"layerSets").kind(), ARRAY | NIL) {
        return;
    }
    let mut sets = plan.require_array(c"layerSets");
    let index = sets
        .view()
        .children()
        .position(|set| set.is(c"id", c"framing-plan"));
    let mut set = if let Some(index) = index {
        sets.at(index as i32)
    } else {
        let mut set = sets.append_object();
        set.set_text(c"id", c"framing-plan");
        set.set_text(c"name", c"Framing Plan");
        let mut layers = set.ensure_object(c"overrides");
        layers.set_flag(c"framing", true);
        layers.set_flag(c"framing-labels", true);
        layers.set_flag(c"rooms", false);
        layers.set_flag(c"room-labels", false);
        layers.set_flag(c"objects", false);
        set
    };
    let mut layers = set.ensure_object(c"overrides");
    if layers.view().field(c"framing-lines").is_null() {
        layers.set_flag(c"framing-lines", true);
    }
}

fn normalize_assemblies(mut plan: PlanEdit<'_>, loading: bool) {
    if loading {
        ensure_framing_plan(&mut plan);
        let mut settings = plan.field(c"settings");
        for (key, fallback, lo, hi, integer) in [
            (c"studSpacing", 16., 8., 48., false),
            (c"joistSpacing", 16., 8., 48., false),
            (c"rafterSpacing", 24., 8., 48., false),
            (c"lookoutSpacing", 24., 12., 48., false),
            (c"topPlates", 2., 1., 3., true),
            (c"bottomPlates", 1., 1., 2., true),
            (c"headerPlies", 2., 1., 4., true),
            (c"roofBeamPlies", 2., 1., 4., true),
        ] {
            if !settings.view().field(key).is_null() {
                let x = clamp(settings.view().number(key, fallback), lo, hi);
                settings.set_number(key, if integer { round(x) } else { x });
            }
        }
        if plan.view().field(c"framingRetained").kind() != ARRAY {
            plan.unset(c"framingRetained")
        }
    }
    let drawing = plan.view();
    let levels = drawing.field(c"levels");
    let lines: Vec<_> = drawing
        .field(c"framingLines")
        .children()
        .map(|line| {
            !levels.find_id(line.text(c"levelId")).is_null()
                && !line.field(c"a").is_null()
                && !line.field(c"b").is_null()
        })
        .collect();
    let members: Vec<_> = drawing
        .field(c"framingMembers")
        .children()
        .map(|item| {
            FrameMember::read(drawing, item)
                .is_some_and(|member| item.text(c"owner").is_empty() || !member.parent.is_null())
        })
        .collect();
    let retained: Vec<_> = drawing
        .field(c"framingRetained")
        .children()
        .map(|key| !frame_parent(drawing, key.as_text()).is_null())
        .collect();
    keep_frame_rows(&mut plan, c"framingLines", &lines);
    keep_frame_rows(&mut plan, c"framingMembers", &members);
    plan.field(c"framingRetained").retain_slots(&retained);
}

/// # Safety
/// The drawing must be exclusively editable during normalization.
#[no_mangle]
pub unsafe extern "C" fn normalize_frames(p: *mut Json, loading: bool) {
    normalize_assemblies(unsafe { PlanEdit::from_raw(p) }, loading)
}

struct WallTransfer {
    from: CString,
    to: CString,
    split: Option<(V, V)>,
    retain: bool,
}

impl WallTransfer {
    fn read(from: PlanRef<'_>, to: PlanRef<'_>, split: bool) -> Option<Self> {
        if from.is_null() || to.is_null() || from.same_node(to) {
            return None;
        }
        Some(Self {
            from: owner_name(FRAME_WALL, from),
            to: owner_name(FRAME_WALL, to),
            split: split.then(|| (from.point(c"b"), unit(from.direction()))),
            retain: from.flag(c"retainFraming"),
        })
    }
    fn apply(&self, mut members: PlanEdit<'_>) {
        for i in 0..members.view().count() {
            let mut item = members.at(i);
            if !item.view().is(c"owner", &self.from) {
                continue;
            }
            if let Some((cut, dir)) = self.split {
                let Some((a, b)) = member_ends(item.view()) else {
                    continue;
                };
                let center = mul(add(a, b), 0.5);
                if dot(sub(center, cut), dir) <= 0.0001 {
                    continue;
                }
            }
            item.set_text(c"owner", &self.to)
        }
    }
}

pub(crate) fn transfer_wall_frame(plan: &mut PlanEdit<'_>, from: i32, to: i32, split: bool) {
    let walls = plan.view().field(c"walls");
    let Some(transfer) = WallTransfer::read(walls.at(from), walls.at(to), split) else {
        return;
    };
    transfer.apply(plan.field(c"framingMembers"));
    if transfer.retain {
        plan.field(c"walls").at(to).set_flag(c"retainFraming", true);
    }
}

/// # Safety
/// The walls and plan are live. Members and the destination wall are
/// editable in sequence. The destination may be a wall in the plan.
#[no_mangle]
pub unsafe extern "C" fn frame_transfer(p: *mut Json, from: *mut Json, to: *mut Json, split: bool) {
    let Some(transfer) =
        (unsafe { WallTransfer::read(PlanRef::from_raw(from), PlanRef::from_raw(to), split) })
    else {
        return;
    };
    transfer.apply(unsafe { PlanEdit::from_raw(p) }.field(c"framingMembers"));
    if transfer.retain {
        unsafe { PlanEdit::from_raw(to) }.set_flag(c"retainFraming", true)
    }
}

/// Generated geometry and labels borrow the source drawing. All member
/// slots and note outlines are Rust allocations until an explicit ABI export.
pub(crate) struct FrameParts<'a> {
    _plan: PlanRef<'a>,
    draft: FrameDraft,
    areas: [HouseFramePart0; 256],
}

fn live_in_plan(plan: PlanRef<'_>, group: i32, parent: PlanRef<'_>) -> bool {
    parent.is_null() || (automatic_frame(plan, group) && !retained_frame(plan, group, parent))
}

impl<'a> FrameParts<'a> {
    /// # Safety
    /// The drawing and current scene must stay available for frame assembly.
    pub(crate) unsafe fn for_level(plan: PlanRef<'a>, level: &CStr) -> Self {
        // SAFETY: assembly reads the level ID synchronously. Members only
        // retain links into the plan or static stock tables.
        unsafe { Self::build(plan, FRAME_EVERY as u32, false, Some(level)) }
    }

    pub(crate) fn timbers(&self) -> &[Timber] {
        self.draft.timbers()
    }
    pub(crate) fn notes(&self) -> impl Iterator<Item = (&FrameNote, &[V])> {
        self.draft
            .notes
            .iter()
            .map(|caption| (&caption.note, caption.outline.as_slice()))
    }
    pub(crate) fn limited(&self) -> bool {
        self.draft.limited
    }
    pub(crate) fn areas(&self) -> &[HouseFramePart0] {
        &self.areas
    }
    pub(crate) fn total(&self) -> HouseFramePart0 {
        HouseFramePart0 {
            subfloor: self.draft.subfloor,
            sheathing: self.draft.sheathing,
        }
    }

    /// # Safety
    /// Native assembly routines require the current drawing context. The
    /// plan, its linked rows and the catalog must remain stable throughout.
    pub(crate) unsafe fn build(
        plan: PlanRef<'a>,
        mask: u32,
        derived: bool,
        level: Option<&CStr>,
    ) -> Self {
        let mut f = FrameDraft::default();
        let mut areas = [HouseFramePart0::default(); 256];
        let p = plan.as_ptr().cast_mut();
        let levels = plan.field(c"levels");
        for (index, l) in levels.children().enumerate() {
            if let Some(wanted) = level {
                let below = levels.at(index as i32 - 1);
                if l.id() != wanted && (below.is_null() || below.id() != wanted) {
                    continue;
                }
            }
            let mut faces = DetectedFaces::new(plan, l.id());
            if faces.limited() {
                f.limited = true;
                break;
            }
            let top = f.sheathing;
            let base = f.subfloor;
            // SAFETY: the faces and plan outlive the synchronous generator.
            // It retains only links into the plan or static stock tables.
            unsafe {
                generate_auto_frame(
                    &mut f,
                    p,
                    l.as_ptr().cast_mut(),
                    faces.as_ptr_for_read(),
                    index as i32,
                    mask,
                )
            }
            if let Some(area) = areas.get_mut(index) {
                area.subfloor = f.subfloor - base;
                area.sheathing = f.sheathing - top;
            }
            if f.limited {
                break;
            }
        }
        if !derived {
            f.items.retain(|m| {
                // SAFETY: generated owners are null or live rows of plan.
                live_in_plan(plan, m.group, unsafe { PlanRef::from_raw(m.parent) })
            });
            // SAFETY: generation holds the active scene's catalog.
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            for item in plan.field(c"framingMembers").children() {
                let Some(mut member) = FrameMember::read(plan, item) else {
                    continue;
                };
                let group = member.geometry.group;
                if mask & group as u32 == 0
                    || !member.parent.is_null() && live_in_plan(plan, group, member.parent)
                {
                    continue;
                }
                member.follow(library, plan);
                f.add(member.native());
            }
            for l in levels.children() {
                if level.is_none_or(|wanted| wanted == l.id()) {
                    unsafe { generate_manual_frame(&mut f, library, plan, l) }
                }
            }
        }
        let keep = |group: i32, l: *mut Json| {
            // SAFETY: levels are borrowed from the same plan as the owners.
            mask & group as u32 != 0
                && level.is_none_or(|wanted| unsafe { PlanRef::from_raw(l) }.id() == wanted)
        };
        f.items.retain(|m| keep(m.group, m.level));
        f.notes
            .retain(|caption| keep(caption.note.group, caption.note.level));
        Self {
            _plan: plan,
            draft: f,
            areas,
        }
    }

    fn into_raw(self) -> HouseFrame {
        let mut out = empty_frame();
        out.areas = self.areas;
        // SAFETY: fresh zeroed allocation descriptors. Ownership of the
        // result passes to the caller, who releases it with free_frame.
        unsafe { self.draft.transfer(&mut out) };
        out
    }
}

/// # Safety
/// Supply the current readable drawing and a null or terminated level ID.
/// Keep the drawing alive while using any member links in the result.
#[no_mangle]
pub unsafe extern "C" fn build_frame(
    p: *mut Json,
    mask: u32,
    derived: bool,
    level: *mut i8,
) -> HouseFrame {
    let level = (!level.is_null()).then(|| unsafe { CStr::from_ptr(level) });
    unsafe { FrameParts::build(PlanRef::from_raw(p), mask, derived, level) }.into_raw()
}

const FRAME_GROUPS: [i32; 4] = [FRAME_WALL, FRAME_FLOOR, FRAME_CEILING, FRAME_ROOF];

/// Only an identity. Resolve a target through the current drawing before
/// reading or editing it. No target owns or dereferences the address.
#[derive(Clone, Copy, Default)]
struct FrameTarget {
    parent: *const Json,
    mask: u32,
    have: u32,
    build: u32,
}

fn target_index(items: &[FrameTarget], parent: *const Json) -> Option<usize> {
    if parent.is_null() {
        return None;
    }
    items
        .binary_search_by_key(&parent.addr(), |t| t.parent.addr())
        .ok()
}

fn combine_targets(items: &mut Vec<FrameTarget>) {
    items.sort_unstable_by_key(|target| target.parent.addr());
    items.dedup_by(|next, previous| {
        if next.parent != previous.parent {
            return false;
        }
        previous.mask |= next.mask;
        true
    });
}

#[derive(Default)]
struct Rebuild<'a> {
    mask: u32,
    owner: *const Json,
    force: bool,
    selected: Option<&'a [FrameTarget]>,
}

impl Rebuild<'_> {
    fn replaces(&self, plan: PlanRef<'_>, group: i32, owner: PlanRef<'_>) -> bool {
        if group as u32 & self.mask == 0
            || owner.is_null()
            || !self.owner.is_null() && owner.as_ptr() != self.owner
        {
            return false;
        }
        if let Some(items) = self.selected {
            return target_index(items, owner.as_ptr())
                .is_some_and(|i| items[i].build & group as u32 != 0);
        }
        self.force || !retained_frame(plan, group, owner)
    }
}

fn keep_frame_rows(plan: &mut PlanEdit<'_>, collection: &CStr, keep: &[bool]) {
    let rows = plan.view().field(collection);
    if rows.kind() != ARRAY || rows.count() as usize != keep.len() {
        return;
    }
    for (index, &preserve) in keep.iter().enumerate() {
        if !preserve {
            clear_row_bindings(plan, collection, index as i32)
        }
    }
    plan.field(collection).retain_slots(keep);
}

struct FrameUpdates {
    keep: Vec<bool>,
    fresh: Vec<MemberRecord>,
}

impl FrameUpdates {
    fn prepare(plan: PlanRef<'_>, request: &Rebuild<'_>, frame: &FrameParts<'_>) -> Option<Self> {
        let rows = plan.field(c"framingMembers");
        if frame.limited() || (!rows.is_null() && rows.kind() != ARRAY) {
            return None;
        }
        let keep: Vec<_> = rows
            .children()
            .map(|row| {
                let key = row.text(c"owner");
                let group = frame_category(key);
                group as u32 & request.mask == 0
                    || !request.replaces(plan, group, frame_parent(plan, key))
            })
            .collect();
        let mut left = 24_000usize.checked_sub(keep.iter().filter(|&&v| v).count())?;
        let mut fresh = Vec::new();
        for m in frame.members() {
            if request.replaces(plan, m.timber.group, m.parent) {
                left = left.checked_sub(1)?;
                fresh.push(MemberRecord::read(
                    m.timber, m.level, m.parent, m.role, m.size, m.chord,
                ));
            }
        }
        Some(Self { keep, fresh })
    }

    fn apply(self, plan: &mut PlanEdit<'_>) -> Option<i32> {
        if plan.view().field(c"framingMembers").count() as usize != self.keep.len() {
            return None;
        }
        keep_frame_rows(plan, c"framingMembers", &self.keep);
        let built = self.fresh.len() as i32;
        if built > 0 {
            plan.default_array(c"framingMembers");
            let mut rows = plan.field(c"framingMembers");
            for record in self.fresh {
                if !rows.append_owned(record.new_row()) {
                    return None;
                }
            }
        }
        Some(built)
    }
}

/// # Safety
/// The current drawing and catalog stay available for generation.
/// All linked fields are copied before any previous row is released.
unsafe fn store_targets(plan: &mut PlanEdit<'_>, request: Rebuild<'_>) -> Option<i32> {
    let updates = {
        let view = plan.view();
        let frame = unsafe { FrameParts::build(view, request.mask, true, None) };
        FrameUpdates::prepare(view, &request, &frame)?
    };
    updates.apply(plan)
}

/// # Safety
/// Supply the editable drawing in the current drawing context.
/// A non-null owner is compared by identity only.
#[no_mangle]
pub unsafe extern "C" fn store_frame(
    p: *mut Json,
    mask: u32,
    parent: *mut Json,
    force: bool,
) -> bool {
    if p.is_null() {
        return false;
    }
    let request = Rebuild {
        mask,
        owner: parent,
        force,
        selected: None,
    };
    unsafe { store_targets(&mut PlanEdit::from_raw(p), request) }.is_some()
}

fn remove_auto_copies(plan: &mut PlanEdit<'_>, mask: u32, parent: *const Json) {
    let view = plan.view();
    let keep: Vec<_> = view
        .field(c"framingMembers")
        .children()
        .map(|item| {
            let key = item.text(c"owner");
            let group = frame_category(key);
            if group as u32 & mask == 0 {
                return true;
            }
            let owner = frame_parent(view, key);
            owner.is_null()
                || (!parent.is_null() && parent != owner.as_ptr())
                || retained_frame(view, group, owner)
        })
        .collect();
    keep_frame_rows(plan, c"framingMembers", &keep);
}

fn set_retained(plan: &mut PlanEdit<'_>, group: i32, parent: *const Json, retain: bool) -> bool {
    let Some(collection) = frame_collection(group) else {
        return false;
    };
    let owners = plan.view().field(collection);
    let Some(index) = owners.child_index(parent.cast_mut()) else {
        return false;
    };
    if group == FRAME_WALL {
        let mut wall = plan.field(collection).into_at(index);
        if retain {
            wall.set_flag(c"retainFraming", true)
        } else {
            wall.unset(c"retainFraming")
        }
        return true;
    }
    let key = owner_name(group, owners.at(index));
    if !matches!(plan.view().field(c"framingRetained").kind(), ARRAY | NIL) {
        return false;
    }
    let mut held = plan.require_array(c"framingRetained");
    held.retain_rows(|item| item.as_text() != key.as_c_str());
    if retain {
        return held.append_owned(json::Owned::text(&key));
    }
    if held.view().count() == 0 {
        plan.unset(c"framingRetained")
    }
    true
}

/// # Safety
/// The current drawing and catalog stay available for generation.
pub(crate) unsafe fn retain_assembly(
    plan: &mut PlanEdit<'_>,
    group: i32,
    parent: *const Json,
    retain: bool,
) -> bool {
    let Some(collection) = frame_collection(group) else {
        return false;
    };
    let owner = plan
        .view()
        .field(collection)
        .resolve_child(parent.cast_mut());
    if owner.is_null() {
        return false;
    }
    let key = owner_name(group, owner);
    if retain
        && !plan
            .view()
            .field(c"framingMembers")
            .children()
            .any(|item| item.is(c"owner", &key))
    {
        let request = Rebuild {
            mask: group as u32,
            owner: parent,
            force: true,
            selected: None,
        };
        if unsafe { store_targets(plan, request) }.is_none() {
            return false;
        }
    }
    if !set_retained(plan, group, parent, retain) {
        return false;
    }
    if !retain && automatic_frame(plan.view(), group) {
        remove_auto_copies(plan, group as u32, parent)
    }
    true
}

/// # Safety
/// The drawing is exclusively editable in the current assembly context.
#[no_mangle]
pub unsafe extern "C" fn retain_frame(
    p: *mut Json,
    group: i32,
    parent: *mut Json,
    retain: bool,
) -> bool {
    unsafe { retain_assembly(&mut PlanEdit::from_raw(p), group, parent, retain) }
}

/// A generated member is identified by its assembly, role and both ends.
/// The parent is compared only against live rows. Its address is never read.
struct RetainMember {
    group: i32,
    parent: *const Json,
    role: CString,
    a: V3,
    b: V3,
}

impl RetainMember {
    fn new(member: &FrameMember<'_>) -> Self {
        Self {
            group: member.geometry.group,
            parent: member.parent.as_ptr(),
            role: member.role.to_owned(),
            a: member.geometry.a,
            b: member.geometry.b,
        }
    }

    fn matches(&self, a: V3, b: V3) -> bool {
        close_ends(self.a, self.b, a, b)
    }

    /// # Safety
    /// Generation uses the active drawing's catalog and scene context.
    unsafe fn resolve(&self, plan: &mut PlanEdit<'_>) -> Option<i32> {
        let view = plan.view();
        let parent = view
            .field(frame_collection(self.group)?)
            .resolve_child(self.parent.cast_mut());
        if parent.is_null() || self.role.is_empty() {
            return None;
        }
        let key = owner_name(self.group, parent);
        if !frame_parent(view, &key).same_node(parent) {
            return None;
        }
        let members = view.field(c"framingMembers");
        let index = if members.children().any(|row| row.is(c"owner", &key)) {
            members.children().position(|item| {
                item.is(c"role", &self.role)
                    && FrameMember::read(view, item).is_some_and(|stored| {
                        stored.parent.same_node(parent)
                            && self.matches(stored.geometry.a, stored.geometry.b)
                    })
            })?
        } else {
            if self.group != FRAME_WALL
                && !matches!(view.field(c"framingRetained").kind(), NIL | ARRAY)
            {
                return None;
            }
            // Prepare the full assembly first. A stale preview must not retain
            // an unrelated assembly or change the plan on a failed lookup.
            let request = Rebuild {
                mask: self.group as u32,
                owner: self.parent,
                force: true,
                selected: None,
            };
            let updates = {
                // SAFETY: the scene and drawing remain readable until all
                // generated geometry and names have been copied.
                let frame = unsafe { FrameParts::build(view, request.mask, true, None) };
                FrameUpdates::prepare(view, &request, &frame)?
            };
            let position = updates.fresh.iter().position(|m| {
                let [ax, ay, az, bx, by, bz, ..] = m.values;
                m.role == self.role
                    && m.owner == key
                    && self.matches(
                        V3 {
                            x: ax,
                            y: ay,
                            z: az,
                        },
                        V3 {
                            x: bx,
                            y: by,
                            z: bz,
                        },
                    )
            })?;
            let index = updates.keep.iter().filter(|&&v| v).count() + position;
            updates.apply(plan)?;
            index
        };
        let index = i32::try_from(index).ok()?;
        set_retained(plan, self.group, self.parent, true).then_some(index)
    }
}

/// # Safety
/// Generation must have the current editor's live catalog and scene
/// context. The preview is an independent copy outside the trial drawing.
pub(crate) unsafe fn retain_trial_member(
    plan: &mut PlanEdit<'_>,
    preview: PlanRef<'_>,
) -> Option<i32> {
    let request = RetainMember::new(&FrameMember::read(plan.view(), preview)?);
    // SAFETY: the request owns its role and resolves its parent through
    // the same drawing before generating the assembly.
    unsafe { request.resolve(plan) }
}

/// # Safety
/// The timber and its optional role are readable. The drawing is editable
/// in the active scene context and existing source links stay caller-owned.
#[no_mangle]
pub unsafe extern "C" fn retain_timber(p: *mut Json, m: *mut Timber) -> *mut Json {
    let Some(m) = (unsafe { m.as_ref() }).copied() else {
        return null_mut();
    };
    if !m.source.is_null() {
        return m.source;
    }
    if m.parent.is_null() || m.role.is_null() {
        return null_mut();
    }
    let request = RetainMember {
        group: m.group,
        parent: m.parent,
        role: unsafe { CStr::from_ptr(m.role) }.to_owned(),
        a: m.a,
        b: m.b,
    };
    // SAFETY: no references to the drawing are retained by the request.
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = (unsafe { request.resolve(&mut plan) }) else {
        return null_mut();
    };
    plan.field(c"framingMembers").at(index).as_mut_ptr()
}

fn member_corners(m: &Timber) -> [V3; 8] {
    let axis = normalized(plus(m.b, times(m.a, -1.)));
    let mut depth = normalized(m.axis);
    let mut w = normalized(normal3(axis, depth));
    if dot3(w, w) < 0.25 {
        let reference = if fabs(axis.y) < 0.9 {
            vertical_axis()
        } else {
            V3 {
                x: 1.,
                y: 0.,
                z: 0.,
            }
        };
        w = normalized(normal3(axis, reference));
        depth = normalized(normal3(w, axis));
    }
    let h = normalized(V3 {
        x: axis.x,
        y: 0.,
        z: axis.z,
    });
    let c = dot3(h, axis);
    std::array::from_fn(|i| {
        let half = |bit: usize| if i & bit != 0 { 0.5 } else { -0.5 };
        let mut delta = plus(times(w, half(2) * m.width), times(depth, half(1) * m.depth));
        if m.plumb && c > 0.05 {
            delta = plus(delta, times(axis, -dot3(delta, h) / c))
        }
        plus(if i & 4 != 0 { m.b } else { m.a }, delta)
    })
}

/// # Safety
/// The timber is readable. The destination has eight writable points.
#[no_mangle]
pub unsafe extern "C" fn timber_corners(m: *mut Timber, q: *mut V3) {
    if m.is_null() || q.is_null() {
        return;
    }
    let corners = member_corners(unsafe { &*m });
    unsafe { q.cast::<[V3; 8]>().write(corners) }
}

pub(crate) struct TimberOutline {
    vertices: [V; 16],
    len: usize,
}

impl TimberOutline {
    pub(crate) fn project(m: &Timber) -> Self {
        let mut points = member_corners(m).map(|p| v(p.x, p.z));
        points.sort_unstable_by(compare_vec);
        let mut vertices = [V::default(); 16];
        let mut len = 0;
        // Each half of the hull sees eight points. The shared endpoint
        // is excluded before starting the other half.
        for _ in 0..2 {
            let start = len;
            for point in points {
                while len >= start + 2
                    && cross(
                        sub(vertices[len - 1], vertices[len - 2]),
                        sub(point, vertices[len - 2]),
                    ) < 1e-9
                {
                    len -= 1;
                }
                vertices[len] = point;
                len += 1;
            }
            len -= 1;
            points.reverse();
        }
        Self {
            vertices,
            len: if len <= 8 { len } else { 0 },
        }
    }
    pub(crate) fn points(&self) -> &[V] {
        &self.vertices[..self.len]
    }
}

/// # Safety
/// The input is readable and the caller supplies room for up to eight points.
#[no_mangle]
pub unsafe extern "C" fn timber_outline(m: *mut Timber, q: *mut V) -> i32 {
    if m.is_null() || q.is_null() {
        return 0;
    }
    let outline = TimberOutline::project(unsafe { &*m });
    let points = outline.points();
    unsafe { std::ptr::copy_nonoverlapping(points.as_ptr(), q, points.len()) }
    points.len() as i32
}

/// Orders points by x, then y. Adding 0.0 folds -0.0 into 0.0 so ties match
/// the old C comparator, while `total_cmp` keeps the order total.
fn compare_vec(a: &V, b: &V) -> core::cmp::Ordering {
    (a.x + 0.0)
        .total_cmp(&(b.x + 0.0))
        .then((a.y + 0.0).total_cmp(&(b.y + 0.0)))
}

/// Links on a generated member are valid for the life of the drawing
/// borrowed by its frame. Only the builder can produce these views.
#[derive(Clone, Copy)]
pub(crate) struct BuiltMember<'a> {
    pub(crate) timber: &'a Timber,
    pub(crate) role: &'a CStr,
    pub(crate) size: &'a CStr,
    pub(crate) level: PlanRef<'a>,
    pub(crate) parent: PlanRef<'a>,
    pub(crate) source: PlanRef<'a>,
    chord: &'a CStr,
}

impl<'a> BuiltMember<'a> {
    pub(crate) fn order_stock(self) -> (&'static str, &'static str, i32) {
        let i = stock_index(self.size).unwrap_or(1);
        let nominal = sizes[i].nominal;
        let stock = STOCK_NAMES[i];
        let label = if nominal == 0 {
            beam_label(sizes[i].depth)
        } else {
            stock
        };
        (stock.to_str().unwrap(), label.to_str().unwrap(), nominal)
    }
    pub(crate) fn size_label(self) -> &'a CStr {
        let Some(i) = stock_index(self.size) else {
            return self.size;
        };
        if sizes[i].nominal == 0 {
            beam_label(sizes[i].depth)
        } else {
            self.size
        }
    }
    pub(crate) fn on_plan(self) -> bool {
        shown_on_plan(self.source, self.timber.group, self.role, self.chord)
    }
    pub(crate) fn visible(self, plan: PlanRef<'_>, plan_view: bool) -> bool {
        member_visible(plan, self.source, plan_view)
    }
    pub(crate) fn matches(self, other: &FrameMember<'_>) -> bool {
        self.role == other.role
            && self.parent.same_node(other.parent)
            && matching_geometry(self.timber, &other.geometry)
    }
}

impl FrameParts<'_> {
    pub(crate) fn members(&self) -> impl Iterator<Item = BuiltMember<'_>> {
        self.timbers().iter().map(|m| {
            // SAFETY: only the assembly generators and decoded drawing
            // members populate this sealed frame. They borrow static or
            // plan strings and rows. The frame keeps that plan borrowed.
            unsafe {
                BuiltMember {
                    timber: m,
                    role: if m.role.is_null() {
                        c""
                    } else {
                        CStr::from_ptr(m.role)
                    },
                    size: if m.size.is_null() {
                        c""
                    } else {
                        CStr::from_ptr(m.size)
                    },
                    chord: if m.chord.is_null() {
                        c""
                    } else {
                        CStr::from_ptr(m.chord)
                    },
                    source: PlanRef::from_raw(m.source),
                    parent: PlanRef::from_raw(m.parent),
                    level: PlanRef::from_raw(m.level),
                }
            }
        })
    }
}

fn shown_on_plan(source: PlanRef<'_>, group: i32, role: &CStr, chord: &CStr) -> bool {
    if !source.field(c"g").is_null() {
        return true;
    }
    if role == c"truss-web" || (chord == c"bottom" && group == FRAME_ROOF) {
        return false;
    }
    group != FRAME_WALL
        || matches!(
            role.to_bytes(),
            b"stud" | b"end-stud" | b"corner-stud" | b"king" | b"jack" | b"header"
        )
}

fn member_visible(plan: PlanRef<'_>, source: PlanRef<'_>, plan_view: bool) -> bool {
    if !source.is_null() && plan.field(c"objectLayers").count() > 0 {
        if let Some((group, _)) = entity_location(plan, source) {
            if let Some(name) = assigned_layer(plan, group, source, None) {
                return layer_visible(plan, name, !plan_view);
            }
        }
    }
    !plan_view || layer_visible(plan, c"framing", false)
}

/// # Safety
/// The member and any source row, role and chord text must be readable.
#[no_mangle]
pub unsafe extern "C" fn frame_plan_member(m: *mut Timber) -> bool {
    let Some(m) = (unsafe { m.as_ref() }) else {
        return false;
    };
    let role = if m.role.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(m.role) }
    };
    let chord = if m.chord.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(m.chord) }
    };
    shown_on_plan(unsafe { PlanRef::from_raw(m.source) }, m.group, role, chord)
}

/// # Safety
/// The drawing, member and linked source row must be readable.
#[no_mangle]
pub unsafe extern "C" fn frame_visible(p: *mut Json, m: *mut Timber, plan_view: bool) -> bool {
    let Some(m) = (unsafe { m.as_ref() }) else {
        return false;
    };
    unsafe { member_visible(PlanRef::from_raw(p), PlanRef::from_raw(m.source), plan_view) }
}

fn matching_geometry(a: &Timber, b: &Timber) -> bool {
    a.group == b.group && same_ends(a, b)
}
fn same_ends(a: &Timber, b: &Timber) -> bool {
    close_ends(a.a, a.b, b.a, b.b)
}

fn close_ends(a: V3, b: V3, other_a: V3, other_b: V3) -> bool {
    let u = plus(a, times(other_a, -1.));
    let v = plus(b, times(other_b, -1.));
    dot3(u, u) + dot3(v, v) < 1e-5
}

/// # Safety
/// Both members and any role strings are readable.
#[no_mangle]
pub unsafe extern "C" fn timber_matches(a: *mut Timber, b: *mut Timber) -> bool {
    let (Some(a), Some(b)) = (unsafe { a.as_ref() }, unsafe { b.as_ref() }) else {
        return false;
    };
    a.parent == b.parent
        && !a.role.is_null()
        && !b.role.is_null()
        && unsafe { CStr::from_ptr(a.role) == CStr::from_ptr(b.role) }
        && matching_geometry(a, b)
}

unsafe fn wood_block(s: *mut Scene, m: &Timber, color0: u32) {
    (*s).cut_index += 1;
    const faces: &[[i32; 4]; 6] = &[
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [1, 3, 7, 5],
        [0, 4, 6, 2],
    ];
    let q = member_corners(m);
    for &[a, b, c, d] in faces {
        let [a, b, c, d] = [a, b, c, d].map(|index| q[index as usize]);
        (*s).triangle.emit((*s).user, a, b, c, color0);
        (*s).triangle.emit((*s).user, c, d, a, color0);
    }
}

/// # Safety
/// The scene and drawing are valid throughout generation. The callbacks
/// consume the current member synchronously and do not edit its drawing.
#[no_mangle]
pub unsafe extern "C" fn framing_model(s: *mut Scene) {
    if s.is_null() {
        return;
    }
    // SAFETY: copy scene inputs before entering any part or triangle callback.
    let (plan, top, mask, level, before) = unsafe {
        let scene = &*s;
        (
            PlanRef::from_raw(scene.plan),
            PlanRef::from_raw(scene.top_level),
            if scene.omit_roofs {
                FRAME_EVERY & !FRAME_ROOF
            } else {
                FRAME_EVERY
            },
            (!scene.only_level.is_null()).then(|| CStr::from_ptr(scene.only_level)),
            scene.section_solid,
        )
    };
    let f = unsafe { FrameParts::build(plan, mask as u32, false, level) };
    unsafe { (*s).section_solid = true };
    for member in f.members() {
        let m = member.timber;
        if (!top.is_null() && member.level.num(c"elevation") > top.num(c"elevation"))
            || !member.visible(plan, false)
        {
            continue;
        }
        // SAFETY: preserve the surrounding callback's member on reentry.
        // The temporary pointer is never retained after the last triangle.
        let mut current = *m;
        let (slot, prior) = unsafe {
            if let Some(part) = (*s).part {
                let layer = if m.group == FRAME_ROOF {
                    c"roof-framing"
                } else {
                    c"framing"
                };
                part((*s).user, m.level, null_mut(), layer.as_ptr().cast_mut());
            }
            let slot = (*s).drawing_member;
            let prior = if slot.is_null() {
                null_mut()
            } else {
                slot.replace(&raw mut current)
            };
            (slot, prior)
        };
        let color = match m.group {
            FRAME_FLOOR => 13609598,
            FRAME_CEILING => 14860694,
            FRAME_ROOF => 13673846,
            FRAME_WALL => 14727047,
            _ => 13079650,
        };
        if member.size.to_bytes().starts_with(b"I") && m.depth > 4. {
            let web = Timber {
                width: 0.375,
                depth: m.depth - 3.,
                ..*m
            };
            unsafe { wood_block(s, &web, 11635298) };
            for side in [-1., 1.] {
                let shift = times(normalized(m.axis), side * (m.depth * 0.5 - 0.75));
                let flange = Timber {
                    a: plus(m.a, shift),
                    b: plus(m.b, shift),
                    depth: 1.5,
                    ..*m
                };
                unsafe { wood_block(s, &flange, color) }
            }
        } else {
            unsafe { wood_block(s, m, color) }
        }
        if !slot.is_null() {
            unsafe { slot.write(prior) }
        }
    }
    unsafe { (*s).section_solid = before }
}

fn toggle_overlay(mut plan: PlanEdit<'_>, enable: bool, previous: &mut [i8; 512]) {
    if enable == plan.view().is(c"activeLayerSet", c"framing-plan") {
        return;
    }
    if enable {
        ensure_framing_plan(&mut plan);
        copy_label(previous, plan.view().text(c"activeLayerSet"));
        plan.set_text(c"activeLayerSet", c"framing-plan");
        return;
    }
    let sets = plan.view().field(c"layerSets");
    let original = sets.find_id(fixed_cstr(previous));
    let old = if original.is_null() {
        sets.children().find(|set| !set.is(c"id", c"framing-plan"))
    } else {
        Some(original)
    };
    if let Some(set) = old {
        let id = set.id().to_owned();
        plan.set_text(c"activeLayerSet", &id)
    }
}

/// # Safety
/// Called by the editor when its drawing is exclusively editable.
#[no_mangle]
pub unsafe extern "C" fn frame_overlay(enable: bool) {
    thread_local! {
        static PREVIOUS:std::cell::Cell<Option<(u32,[i8;512])>>=const{std::cell::Cell::new(None)};
    }
    if !on_editor_thread() {
        return;
    }
    let doc = app().doc.get();
    let mut previous = PREVIOUS
        .get()
        .filter(|(instance, _)| *instance == doc.instance)
        .map_or([0; 512], |(_, id)| id);
    toggle_overlay(
        unsafe { PlanEdit::from_raw(doc.plan) },
        enable,
        &mut previous,
    );
    PREVIOUS.set(Some((doc.instance, previous)));
}

pub(crate) fn framing_line_name(command: i32) -> Option<&'static CStr> {
    match command {
        FRAME_BLOCK => Some(c"blocking"),
        FRAME_BEARING => Some(c"bearing-line"),
        FRAME_DIRECTION => Some(c"joist-direction"),
        FRAME_TRUSS => Some(c"roof-truss"),
        FRAME_FLOOR_TRUSS => Some(c"floor-truss"),
        FRAME_GIRDER => Some(c"girder-truss"),
        FRAME_REF => Some(c"reference-marker"),
        _ => None,
    }
}

#[no_mangle]
pub extern "C" fn frame_line_kind(cmd: i32) -> *mut i8 {
    framing_line_name(cmd).map_or(null_mut(), |kind| kind.as_ptr().cast_mut())
}

pub(crate) fn framing_layer_for(line: PlanRef<'_>) -> &'static CStr {
    if matches!(
        line.text(c"kind").to_bytes(),
        b"bearing-line" | b"joist-direction" | b"reference-marker"
    ) {
        c"framing-lines"
    } else {
        c"framing"
    }
}

/// # Safety
/// The line is null or readable. The layer name has static storage.
#[no_mangle]
pub unsafe extern "C" fn framing_line_layer(line: *mut Json) -> *mut i8 {
    framing_layer_for(unsafe { PlanRef::from_raw(line) })
        .as_ptr()
        .cast_mut()
}

fn add_framing(
    mut plan: PlanEdit<'_>,
    library: PlanRef<'_>,
    floor: i32,
    kind: i32,
    a: V,
    b: V,
) -> bool {
    let level = plan.view().field(c"levels").at(floor);
    if level.is_null() {
        return false;
    }
    if let Some(name) = framing_line_name(kind) {
        let id = level.id().to_owned();
        let existing = if kind == FRAME_REF {
            plan.view()
                .field(c"framingLines")
                .children()
                .position(|o| o.is(c"kind", name) && o.is(c"levelId", &id))
        } else {
            None
        };
        if !matches!(plan.view().field(c"framingLines").kind(), NIL | ARRAY) {
            return false;
        }
        let mut rows = plan.require_array(c"framingLines");
        let mut line = if let Some(index) = existing {
            rows.at(index as i32)
        } else {
            let mut row = rows.append_object();
            row.set_text(c"id", &entity_name(b'f'));
            row.set_text(c"levelId", &id);
            row
        };
        line.set_text(c"kind", name);
        line.set_point(c"a", a);
        line.set_point(c"b", b);
        if kind == FRAME_GIRDER {
            line.set_number(c"plies", 2.)
        }
    } else {
        let Some(member) = DrawnMember::new(library, plan.view(), level, kind, a, b) else {
            return false;
        };
        if member.append(plan.reborrow()).is_none() {
            return false;
        }
    }
    let current = plan.view().text(c"activeLayerSet");
    let index = plan
        .view()
        .field(c"layerSets")
        .children()
        .position(|set| set.is(c"id", current));
    if let Some(index) = index {
        let mut layers = plan
            .into_field(c"layerSets")
            .into_at(index as i32)
            .into_field(c"overrides");
        // For a line the overrides are created in line-first order.
        if framing_line_name(kind).is_some() {
            layers.set_flag(c"framing-lines", true)
        }
        if !matches!(kind, FRAME_REF | FRAME_DIRECTION | FRAME_BEARING) {
            layers.set_flag(c"framing", true);
            layers.set_flag(c"framing-lines", true);
        }
    }
    true
}

/// # Safety
/// The editor has an active editable drawing on this thread.
#[no_mangle]
pub unsafe extern "C" fn frame_draw(a: V, b: V) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let kind = app().variant.get();
    if !(FRAME_JOIST..=FRAME_REF).contains(&kind) {
        return false;
    }
    if kind != FRAME_REF && dist(a, b) < 6. {
        return true;
    }
    // SAFETY: the editor exclusively owns the drawing during insertion.
    // All borrows end before the notification or error prompt can reenter.
    let added = unsafe {
        add_framing(
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            app().level.get(),
            kind,
            a,
            b,
        )
    };
    if added {
        unsafe { changed(true) }
    } else {
        unsafe {
            notice(if kind == FRAME_BEAM || kind == FRAME_RAFTER {
                wide_ptr!("Draw the member within a roof plane.")
            } else {
                wide_ptr!("The plan cannot store another framing member.")
            })
        }
    }
    true
}

/// # Safety
/// The same editor requirements apply as for frame_draw.
#[no_mangle]
pub unsafe extern "C" fn frame_click(pos: V) -> bool {
    on_editor_thread() && app().variant.get() == FRAME_REF && unsafe { frame_draw(pos, pos) }
}

/* Turning off auto rebuild captures the current model for every owner.
Subsequent one-time builds may target just one floor or ceiling. */

/// # Safety
/// The editable drawing is available in the current assembly context.
/// The two optional settings trees are readable and may belong to the plan.
#[no_mangle]
pub unsafe extern "C" fn configure_framing(
    p: *mut Json,
    changes: *mut Json,
    once: *mut Json,
) -> bool {
    // SAFETY: take both snapshots before a merge can invalidate either.
    let (changes, once) = unsafe {
        (
            PlanRef::from_raw(changes).duplicate(),
            PlanRef::from_raw(once).duplicate(),
        )
    };
    let once = once.as_ref().map_or(PlanRef::empty(), json::Owned::view);
    unsafe { apply_framing(PlanEdit::from_raw(p), changes, once) }
}

fn build_level<'a>(once: PlanRef<'a>, group: i32) -> &'a CStr {
    match group {
        FRAME_FLOOR => once.text(c"floorLevel"),
        FRAME_CEILING => once.text(c"ceilingLevel"),
        _ => c"",
    }
}

unsafe fn apply_framing(
    mut drawing: PlanEdit<'_>,
    changes: Option<json::Owned>,
    once: PlanRef<'_>,
) -> bool {
    let before = FRAME_GROUPS.map(|g| automatic_frame(drawing.view(), g));
    if let Some(changes) = changes {
        drawing.field(c"settings").merge(changes)
    }
    let mut all = 0;
    for (group, was) in FRAME_GROUPS.into_iter().zip(before) {
        if automatic_frame(drawing.view(), group) {
            if !was {
                remove_auto_copies(&mut drawing, group as u32, null_mut())
            }
        } else if was {
            all |= group as u32;
        } else if once.flag(group_name(group)) {
            let target = build_level(once, group);
            if target.is_empty() || target == c"all" {
                all |= group as u32;
            } else {
                let owner = drawing.view().field(c"levels").find_id(target).as_ptr();
                let request = Rebuild {
                    mask: group as u32,
                    owner,
                    ..Rebuild::default()
                };
                if owner.is_null() || unsafe { store_targets(&mut drawing, request) }.is_none() {
                    return false;
                }
            }
        }
    }
    let request = Rebuild {
        mask: all,
        ..Rebuild::default()
    };
    all == 0 || unsafe { store_targets(&mut drawing, request) }.is_some()
}

struct FrameEdit {
    mark: DrawingMark,
    settings: json::Owned,
    levels: json::Owned,
    revisions: RefCell<json::Owned>,
    busy: std::cell::Cell<bool>,
}

impl FrameEdit {
    fn new(mark: DrawingMark, plan: PlanRef<'_>) -> Option<Self> {
        Some(Self {
            mark,
            settings: plan.settings().duplicate()?,
            levels: plan.field(c"levels").duplicate()?,
            revisions: RefCell::new(json::Owned::empty_object()),
            busy: std::cell::Cell::new(false),
        })
    }

    fn unchanged(&self, plan: PlanRef<'_>) -> bool {
        self.mark.matches(plan)
            && self.settings.view().stamp(0) == plan.settings().stamp(0)
            && self.levels.view().stamp(0) == plan.field(c"levels").stamp(0)
    }

    fn floor_options(&self, plan: PlanRef<'_>, changes: PlanRef<'_>) -> Option<FloorSettings> {
        let level = if changes.field(c"_floor").is_null() {
            self.levels.view().at(app().level.get())
        } else {
            self.levels.view().find_id(changes.text(c"_floor"))
        };
        if level.is_null() {
            return None;
        }
        let mut temp = self.settings.view().duplicate()?;
        for value in changes.children() {
            if let Some(key) = value.key().filter(|key| !key.to_bytes().starts_with(b"_")) {
                temp.edit().copy_property(key, value);
            }
        }
        let revisions = self.revisions.try_borrow().ok()?;
        let prior = revisions.view().field(level.id());
        let prior = if prior.is_null() {
            level.field(c"framing")
        } else {
            prior
        };
        Some(FloorSettings::new(plan, level, temp.view(), prior))
    }

    fn apply_floors(&self, mut levels: PlanEdit<'_>) {
        for result in self.revisions.borrow().view().children() {
            let Some(id) = result.key() else { continue };
            let index = levels
                .view()
                .children()
                .position(|level| level.is(c"id", id));
            if let Some(i) = index {
                apply_level_framing(levels.at(i as i32), result);
            }
        }
    }
}

/// # Safety
/// Run on the registered inspector's thread. A nested editor can close
/// the outer window or replace its drawing while processing messages.
unsafe extern "C" fn edit_framing(h: *mut c_void, edits: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<FrameEdit>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, token) else {
        return;
    };
    if !state.mark.current() || state.busy.get() {
        return;
    }
    let _busy = TemporaryCell::new(&state.busy, true);
    let Some((enabled, lookouts, headers, floor)) = ui.edit(|changes| {
        let changes = changes.view();
        let settings = state.settings.view();
        let auto = settings.field(c"framingAuto");
        let enabled = [
            (c"wall", c"framingAuto.wall", c"_once.wall", None),
            (
                c"floor",
                c"framingAuto.floor",
                c"_once.floor",
                Some(c"_once.floorLevel"),
            ),
            (
                c"ceiling",
                c"framingAuto.ceiling",
                c"_once.ceiling",
                Some(c"_once.ceilingLevel"),
            ),
            (c"roof", c"framingAuto.roof", c"_once.roof", None),
        ]
        .map(|(key, path, once, level)| {
            let manual = !changes.option(path, auto.option(key, true));
            (once, manual, level, manual && changes.flag(once))
        });
        (
            enabled,
            changes.option(c"lookouts", settings.option(c"lookouts", true)),
            changes.flag(c"_headers"),
            changes.flag(c"_editLevel"),
        )
    }) else {
        return;
    };
    for (once, manual, level, selected) in enabled {
        ui.enable(once, manual);
        if let Some(key) = level {
            ui.enable(key, selected)
        }
    }
    ui.enable(c"lookoutSpacing", lookouts);
    if headers && ui.active() && state.mark.current() {
        let Some(table) = ui.edit(|changes| {
            let initial = changes.view().field(c"headerTable");
            let initial = if initial.is_null() {
                state.settings.view().field(c"headerTable")
            } else {
                initial
            };
            // SAFETY: the active drawing is used only to copy opening widths.
            HeaderTable::new(
                initial,
                unsafe { PlanRef::from_raw(plan()) }.field(c"openings"),
            )
        }) else {
            return;
        };
        if let Some(result) = unsafe { header_table(h, table) } {
            if !state.mark.current() {
                return;
            }
            ui.edit(|mut changes| changes.replace(c"headerTable", result));
        }
    }
    if floor && ui.active() && state.mark.current() {
        // SAFETY: no native calls until the dialog owns its fields.
        let Some(dialog) = ui
            .edit(|changes| {
                state.floor_options(unsafe { PlanRef::from_raw(plan()) }, changes.view())
            })
            .flatten()
        else {
            return;
        };
        if let Some((id, result)) = unsafe { dialog.show(h) } {
            if ui.active() && state.mark.current() {
                state.revisions.borrow_mut().edit().replace(&id, result);
            }
        }
    }
}

fn framing_choices(levels: PlanRef<'_>, all: bool) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    let mut list = rows.edit();
    let mut add = |id: &CStr, name: &CStr| {
        let mut row = list.append_object();
        row.set_text(c"label", name);
        row.set_text(c"id", id);
    };
    if all {
        add(c"all", c"All floors")
    }
    for l in levels.children() {
        add(l.id(), l.text(c"name"))
    }
    rows
}

fn framing_options(levels: PlanRef<'_>, total: &CStr, stored: &CStr) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Automatic rebuild"),
            c"framingAuto.wall",
            wide_str!("Wall framing"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Automatic rebuild"),
            c"framingAuto.floor",
            wide_str!("Floor framing"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Automatic rebuild"),
            c"framingAuto.ceiling",
            wide_str!("Ceiling framing"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Automatic rebuild"),
            c"framingAuto.roof",
            wide_str!("Roof framing"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Automatic rebuild"),
            c"_count",
            wide_str!("Current members"),
            READ_FIELD,
        )
        .options(total);
    fields
        .add(
            wide_str!("Automatic rebuild"),
            c"_stored",
            wide_str!("Stored members"),
            READ_FIELD,
        )
        .options(stored);
    fields
        .add(
            wide_str!("Automatic rebuild"),
            c"_floor",
            wide_str!("Floor"),
            CHOICE,
        )
        .items(framing_choices(levels, false));
    fields
        .add(
            wide_str!("Automatic rebuild"),
            c"_editLevel",
            wide_str!("Floor and ceiling"),
            ACTION_FIELD,
        )
        .options(c"Edit Framing...");
    fields
        .add(
            wide_str!("Build framing once"),
            c"_once.info",
            wide_str!("Applies to"),
            READ_FIELD,
        )
        .options(c"Framing with automatic rebuild off");
    fields.add(
        wide_str!("Build framing once"),
        c"_once.wall",
        wide_str!("Wall framing"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Build framing once"),
        c"_once.floor",
        wide_str!("Floor framing"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Build framing once"),
            c"_once.floorLevel",
            wide_str!("Floor"),
            CHOICE,
        )
        .items(framing_choices(levels, true));
    fields.add(
        wide_str!("Build framing once"),
        c"_once.ceiling",
        wide_str!("Ceiling framing"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Build framing once"),
            c"_once.ceilingLevel",
            wide_str!("Ceiling"),
            CHOICE,
        )
        .items(framing_choices(levels, true));
    fields.add(
        wide_str!("Build framing once"),
        c"_once.roof",
        wide_str!("Roof framing"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Walls"),
            c"studSpacing",
            wide_str!("Stud spacing"),
            POSITIVE,
        )
        .range(16., 8., 48.);
    fields
        .add(
            wide_str!("Walls"),
            c"exteriorStudSize",
            wide_str!("Exterior studs"),
            CHOICE,
        )
        .options(c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12");
    fields
        .add(
            wide_str!("Walls"),
            c"interiorStudSize",
            wide_str!("Interior studs"),
            CHOICE,
        )
        .options(c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12");
    fields
        .add(
            wide_str!("Walls"),
            c"topPlates",
            wide_str!("Top plates"),
            INTEGER,
        )
        .range(2., 1., 3.);
    fields
        .add(
            wide_str!("Walls"),
            c"bottomPlates",
            wide_str!("Bottom plates"),
            INTEGER,
        )
        .range(1., 1., 2.);
    fields
        .add(
            wide_str!("Walls"),
            c"headerPlies",
            wide_str!("Header plies"),
            INTEGER,
        )
        .range(2., 1., 4.);
    fields
        .add(
            wide_str!("Walls"),
            c"_headers",
            wide_str!("Opening widths"),
            ACTION_FIELD,
        )
        .options(c"Header Sizes...");
    fields
        .add(
            wide_str!("Connections"),
            c"wallCorners",
            wide_str!("Corners"),
            CHOICE,
        )
        .options(c"standard=Standard (3 studs)|reduced=Reduced (2 studs)");
    fields
        .add(
            wide_str!("Connections"),
            c"wallIntersections",
            wide_str!("Intersections"),
            CHOICE,
        )
        .options(c"standard=Standard (3 studs)|reduced=Reduced (2 studs)");
    fields.add(
        wide_str!("Connections"),
        c"wallBlockingExt",
        wide_str!("Exterior blocking"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Connections"),
        c"wallBlockingInt",
        wide_str!("Interior blocking"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Floors and ceilings"),
            c"frameFirstFloor",
            wide_str!("Frame first floor"),
            CHOICE,
        )
        .options(c"auto=Automatic|yes=Yes|no=No");
    fields
        .add(
            wide_str!("Floors and ceilings"),
            c"joistSize",
            wide_str!("Floor joists"),
            CHOICE,
        )
        .options(c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16");
    fields
        .add(
            wide_str!("Floors and ceilings"),
            c"ceilingJoistSize",
            wide_str!("Ceiling joists"),
            CHOICE,
        )
        .initial(2.)
        .options(c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16");
    fields
        .add(
            wide_str!("Floors and ceilings"),
            c"joistSpacing",
            wide_str!("Joist spacing"),
            POSITIVE,
        )
        .range(16., 8., 48.);
    fields
        .add(
            wide_str!("Floors and ceilings"),
            c"bearJoists",
            wide_str!("At supports"),
            CHOICE,
        )
        .options(c"lap=Lap 8 inches|butt=Butt ends");
    fields.add(
        wide_str!("Floors and ceilings"),
        c"floorFramingRef",
        wide_str!("Use reference marker"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Floors and ceilings"),
            c"rimJoists",
            wide_str!("Rim joists"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Floors and ceilings"),
            c"midspanBlocking",
            wide_str!("Midspan blocking"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Roof"),
            c"rafterSpacing",
            wide_str!("Rafter spacing"),
            POSITIVE,
        )
        .range(24., 8., 48.);
    fields
        .add(
            wide_str!("Roof"),
            c"trussChord",
            wide_str!("Truss chords"),
            CHOICE,
        )
        .initial(1.)
        .options(c"2x3|2x4|2x6|2x8|2x10|2x12");
    fields.add(
        wide_str!("Roof"),
        c"roofFramingRef",
        wide_str!("Use reference marker"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Roof"),
            c"collarTies",
            wide_str!("Collar ties"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Roof"),
            c"ridgeBoard",
            wide_str!("Ridge board"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Roof"),
            c"subfascia",
            wide_str!("Subfascia"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Roof"),
            c"lookouts",
            wide_str!("Lookouts"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Roof"),
            c"lookoutSpacing",
            wide_str!("Lookout spacing"),
            POSITIVE,
        )
        .range(24., 12., 48.);
    fields
        .add(
            wide_str!("Drawn members"),
            c"generalFramingSize",
            wide_str!("General framing"),
            CHOICE,
        )
        .initial(2.)
        .options(c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16");
    fields
        .add(
            wide_str!("Drawn members"),
            c"roofBeamSize",
            wide_str!("Roof beam"),
            CHOICE,
        )
        .initial(4.)
        .options(c"2x3|2x4|2x6|2x8|2x10|2x12");
    fields
        .add(
            wide_str!("Drawn members"),
            c"roofBeamPlies",
            wide_str!("Roof beam plies"),
            INTEGER,
        )
        .range(2., 1., 4.);
    fields
        .add(
            wide_str!("Drawn members"),
            c"blockingStyle",
            wide_str!("Blocking pattern"),
            CHOICE,
        )
        .initial(1.)
        .options(c"inline=In line|stagger=Staggered");
    fields
}

fn built_on_request(plan: PlanRef<'_>, once: PlanRef<'_>) -> bool {
    plan.field(c"framingMembers").children().any(|member| {
        let key = member.text(c"owner");
        let group = frame_category(key);
        if group >= FRAME_OTHER || !once.flag(group_name(group)) || automatic_frame(plan, group) {
            return false;
        }
        let parent = frame_parent(plan, key);
        if parent.is_null() || retained_frame(plan, group, parent) {
            return false;
        }
        let level = build_level(once, group);
        level.is_empty() || level == c"all" || level == parent.id()
    })
}

unsafe fn framing_defaults() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let p = plan();
    let (state, mut draft, mut fields) = {
        // SAFETY: the editor owns the plan. No native view leaves this scope.
        let drawing = unsafe { PlanRef::from_raw(p) };
        let Some(state) = FrameEdit::new(mark, drawing).map(Rc::new) else {
            return;
        };
        let Some(mut draft) = state.settings.view().duplicate() else {
            return;
        };
        let levels = state.levels.view();
        draft
            .edit()
            .set_text(c"_floor", levels.at(app().level.get()).id());
        let (total, stored) = if visiting_specs() {
            (CString::default(), CString::default())
        } else {
            let frame = unsafe { FrameParts::build(drawing, FRAME_EVERY as u32, false, None) };
            let members = drawing.field(c"framingMembers");
            let drawn = members
                .children()
                .filter(|item| item.text(c"owner").is_empty())
                .count();
            let frozen = members.count() as usize - drawn;
            let suffix = if frame.limited() { " (partial)" } else { "" };
            let count = frame.timbers().len();
            (
                CString::new(format!("{count}{suffix}")).unwrap(),
                CString::new(format!("{frozen} built or retained, {drawn} drawn")).unwrap(),
            )
        };
        let fields = framing_options(levels, &total, &stored);
        (state, draft, fields)
    };
    let Some(context) = InspectorContext::register(state.clone()) else {
        return;
    };
    let options=Inspector{
        context:context.token(),on_edit:Some(edit_framing),
        help:wide_ptr!("Choose which parts to rebuild automatically as you work. Use a one-time build to replace framing on demand. Retain Framing protects edited assemblies.\n\nJoists normally span the shorter distance between supports. Draw a Joist Direction line to set their direction."),
        ..Inspector::default()
    };
    if !unsafe { fields.edit_using(wide_str!("Build Framing"), &mut draft, options) }
        || !mark.current()
    {
        return;
    }
    if !state.unchanged(unsafe { PlanRef::from_raw(p) }) {
        return;
    }
    let once = draft.view().field(c"_once").duplicate();
    draft.edit().unset(c"_once");
    draft.edit().unset(c"_floor");
    let once = once.as_ref().map_or(PlanRef::empty(), json::Owned::view);
    // SAFETY: the original drawing is still current. Clear selection
    // before replacing any members, then end the edit before prompting.
    let ok = unsafe {
        select_one(null_mut());
        let mut drawing = PlanEdit::from_raw(p);
        state.apply_floors(drawing.field(c"levels"));
        apply_framing(drawing, Some(draft), once)
    };
    let three = app().view.get() != PLAN_VIEW;
    let prompt = ok && once.count() != 0 && !visiting_specs() && {
        let drawing = unsafe { PlanRef::from_raw(p) };
        built_on_request(drawing, once) && !layer_visible(drawing, c"framing", three)
    };
    if prompt {
        let answer = unsafe {
            native_prompt(
                app().main.get(),
                wide_ptr!("Framing is hidden in this view. Turn on the framing layers?"),
                wide_ptr!("Build Framing"),
                36,
            )
        };
        if !mark.current() {
            return;
        }
        if answer == 6 {
            if three {
                unsafe { PlanEdit::from_raw(p) }
                    .ensure_object(c"layers3d")
                    .set_flag(c"framing", true)
            } else {
                unsafe { frame_overlay(true) }
            }
        }
    }
    unsafe { changed(ok) }
}

/// All fields of a floor edit are independent of the drawing before
/// Windows receives the dialog, including the inherited choice strings.
struct FloorSettings {
    id: CString,
    title: Vec<u16>,
    fields: InspectorFields,
    defaults: json::Owned,
    initial: [(&'static CStr, f64); 6],
    draft: json::Owned,
}

impl FloorSettings {
    fn new(plan: PlanRef<'_>, level: PlanRef<'_>, s: PlanRef<'_>, prior: PlanRef<'_>) -> Self {
        let draft = if prior.kind() == OBJECT {
            prior.duplicate().unwrap()
        } else {
            json::Owned::empty_object()
        };
        let mut defaults = json::Owned::empty_object();
        for (key, source, fallback) in [
            (c"floorSize", c"joistSize", c"auto"),
            (c"ceilingSize", c"ceilingJoistSize", c"2x6"),
            (c"floorBear", c"bearJoists", c"lap"),
            (c"ceilingBear", c"bearJoists", c"lap"),
        ] {
            let value = s.text(source);
            defaults
                .edit()
                .set_text(key, if value.is_empty() { fallback } else { value });
        }
        let mut name = [0u16; 160];
        write_wide(&mut name, level.text(c"name"));
        let title = "Framing on This Floor ("
            .encode_utf16()
            .chain(wide_content(&name).iter().copied())
            .chain([b')' as u16, 0])
            .collect();
        let depth = plan_length_text(plan, level.number(c"floorThickness", 12.));
        let stock = automatic_joist(level);
        let size = if sizes[stock].nominal == 0 {
            beam_label(sizes[stock].depth)
        } else {
            STOCK_NAMES[stock]
        };
        let description =
            CString::new(format!("{depth}, automatic {}", size.to_string_lossy())).unwrap();
        let spacing = s.number(c"joistSpacing", 16.);
        let reference = s.flag(c"floorFramingRef");
        let rims = s.option(c"rimJoists", true);
        let blocking = s.option(c"midspanBlocking", true);
        let mut fields = InspectorFields::default();
        fields
            .add(
                wide_str!("Floor"),
                c"floorSize",
                wide_str!("Joists"),
                CHOICE,
            )
            .options(c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16");
        fields
            .add(
                wide_str!("Floor"),
                c"floorSpacing",
                wide_str!("Spacing"),
                POSITIVE,
            )
            .range(spacing, 8., 48.);
        fields
            .add(
                wide_str!("Floor"),
                c"floorBear",
                wide_str!("At supports"),
                CHOICE,
            )
            .options(c"lap=Lap 8 inches|butt=Butt ends");
        fields
            .add(
                wide_str!("Floor"),
                c"floorRef",
                wide_str!("Use reference marker"),
                CHECK_BOX,
            )
            .initial(f64::from(reference));
        fields
            .add(
                wide_str!("Floor"),
                c"rims",
                wide_str!("Rim joists"),
                CHECK_BOX,
            )
            .initial(f64::from(rims));
        fields
            .add(
                wide_str!("Floor"),
                c"blocking",
                wide_str!("Midspan blocking"),
                CHECK_BOX,
            )
            .initial(f64::from(blocking));
        fields
            .add(
                wide_str!("Floor"),
                c"_structure",
                wide_str!("Floor structure"),
                READ_FIELD,
            )
            .options(&description);
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceilingSize",
                wide_str!("Joists"),
                CHOICE,
            )
            .initial(3.)
            .options(c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16");
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceilingSpacing",
                wide_str!("Spacing"),
                POSITIVE,
            )
            .range(spacing, 8., 48.);
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceilingBear",
                wide_str!("At supports"),
                CHOICE,
            )
            .options(c"lap=Lap 8 inches|butt=Butt ends");
        fields
            .add(
                wide_str!("Ceiling"),
                c"ceilingRef",
                wide_str!("Use reference marker"),
                CHECK_BOX,
            )
            .initial(f64::from(reference));
        fields.add(
            wide_str!("Reset"),
            c"reset",
            wide_str!("Use plan defaults"),
            CHECK_BOX,
        );
        let initial = [
            (c"floorSpacing", spacing),
            (c"ceilingSpacing", spacing),
            (c"floorRef", f64::from(reference)),
            (c"ceilingRef", f64::from(reference)),
            (c"rims", f64::from(rims)),
            (c"blocking", f64::from(blocking)),
        ];
        Self {
            id: level.id().to_owned(),
            title,
            fields,
            defaults,
            initial,
            draft,
        }
    }

    fn finish(mut self) -> json::Owned {
        if self.draft.view().flag(c"reset") {
            return json::Owned::empty_object();
        }
        let mut draft = self.draft.edit();
        draft.unset(c"reset");
        for value in self.defaults.view().children() {
            if let Some(key) = value.key() {
                if value.as_text() == draft.view().text(key) {
                    draft.unset(key)
                }
            }
        }
        for (key, initial) in self.initial {
            let item = draft.view().field(key);
            if !item.is_null() && item.scalar_number() == initial {
                draft.unset(key)
            }
        }
        self.draft
    }

    /// # Safety
    /// The current editor owns the parent window for the modal call.
    unsafe fn show(mut self, owner: *mut c_void) -> Option<(CString, json::Owned)> {
        let options = Inspector {
            owner,
            defaults: self.defaults.as_mut_ptr(),
            ..Inspector::default()
        };
        if !unsafe {
            self.fields
                .edit_using(&self.title, &mut self.draft, options)
        } {
            return None;
        }
        let id = std::mem::take(&mut self.id);
        Some((id, self.finish()))
    }
}

fn apply_level_framing(mut level: PlanEdit<'_>, result: PlanRef<'_>) {
    if result.count() == 0 {
        level.unset(c"framing")
    } else {
        level.copy_value(c"framing", result)
    }
}

unsafe fn level_framing() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let index = app().level.get();
    let (dialog, stamp) = {
        // SAFETY: copy the caption, options and values before entering the modal loop.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let level = drawing.field(c"levels").at(index);
        if level.is_null() {
            return;
        }
        (
            FloorSettings::new(drawing, level, drawing.settings(), level.field(c"framing")),
            level.stamp(0),
        )
    };
    let Some((id, result)) = (unsafe { dialog.show(app().main.get()) }) else {
        return;
    };
    if !mark.current() {
        return;
    }
    {
        // SAFETY: the modal editor has returned to its original drawing.
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let level = drawing.field(c"levels").into_at(index);
        if level.view().id() != id.as_c_str() || level.view().stamp(0) != stamp {
            return;
        }
        apply_level_framing(level, result.view());
    }
    unsafe { changed(true) }
}

const HEADER_ROWS: usize = 512;
const DEFAULT_HEADERS: [(f64, usize); 4] = [(36., 2), (48., 3), (72., 4), (9999., 5)];

fn header_row(width: f64, stock: usize) -> json::Owned {
    let mut row = json::Owned::empty_object();
    row.edit().set_number(c"upTo", width);
    row.edit().set_text(c"size", STOCK_NAMES[stock]);
    row
}

fn default_headers() -> Vec<json::Owned> {
    DEFAULT_HEADERS
        .into_iter()
        .map(|(width, i)| header_row(width, i))
        .collect()
}

/// The upper limit is inclusive, within the same tolerance used for framing.
/// The last row also handles openings beyond its nominal limit.
fn header_index(rows: &[json::Owned], width: f64) -> Option<usize> {
    let last = rows.len().checked_sub(1)?;
    Some(
        rows.partition_point(|r| r.view().num(c"upTo") < width - 1e-6)
            .min(last),
    )
}

fn insert_limit(rows: &mut Vec<json::Owned>, row: json::Owned) -> usize {
    let width = row.view().num(c"upTo");
    let index = rows.partition_point(|r| r.view().num(c"upTo") <= width);
    rows.insert(index, row);
    index
}

struct HeaderTable {
    rows: Vec<json::Owned>,
    widths: Vec<f64>,
    manual: usize,
}

impl HeaderTable {
    fn new(initial: PlanRef<'_>, openings: PlanRef<'_>) -> Option<Self> {
        if initial.count() > HEADER_ROWS as i32 {
            return None;
        }
        let mut rows = Vec::new();
        if initial.kind() == ARRAY {
            for item in initial.children() {
                let mut row = if item.kind() == OBJECT {
                    item.duplicate()?
                } else {
                    json::Owned::empty_object()
                };
                row.edit()
                    .set_number(c"upTo", clamp(item.number(c"upTo", 9999.), 1., 9999.));
                if stock_index(item.text(c"size")).is_none() {
                    row.edit().set_text(c"size", c"2x12");
                }
                insert_limit(&mut rows, row);
            }
        }
        if let Some(last) = rows.last_mut() {
            last.edit().set_number(c"upTo", 9999.);
        } else {
            rows = default_headers()
        }
        let mut widths = Vec::new();
        let mut manual = 0;
        for opening in openings.children() {
            if opening.text(c"headerSize").is_empty() {
                widths.push(opening.num(c"width"));
            } else {
                manual += 1
            }
        }
        Some(Self {
            rows,
            widths,
            manual,
        })
    }

    fn into_plan(self) -> json::Owned {
        let mut out = json::Owned::empty_array();
        for row in self.rows {
            out.edit().append_owned(row);
        }
        out
    }

    fn counts(&self) -> Vec<usize> {
        let mut totals = vec![0; self.rows.len()];
        for &width in &self.widths {
            if let Some(i) = header_index(&self.rows, width) {
                totals[i] += 1;
            }
        }
        totals
    }

    fn draft(&self, current: Option<usize>) -> Option<json::Owned> {
        if let Some(i) = current {
            return self.rows.get(i)?.view().duplicate();
        }
        if self.rows.len() >= HEADER_ROWS {
            return None;
        }
        let previous = self
            .rows
            .iter()
            .rev()
            .nth(1)
            .map_or(0., |r| r.view().num(c"upTo"));
        Some(header_row(clamp(previous + 24., 1., 9998.), 4))
    }

    fn conflict(&self, current: Option<usize>, width: f64) -> bool {
        self.rows
            .iter()
            .enumerate()
            .any(|(i, row)| Some(i) != current && (row.view().num(c"upTo") - width).abs() <= 1e-6)
    }

    fn erase(&mut self, index: usize) -> bool {
        if index >= self.rows.len().saturating_sub(1) {
            return false;
        }
        self.rows.remove(index);
        true
    }
}

struct HeaderEdit {
    table: HeaderTable,
    grid: *mut c_void,
    layout: DialogFrame,
    generation: u32,
}

impl HeaderEdit {
    fn valid_selection(&self, tag: i64) -> Option<usize> {
        control_index(tag, self.generation, self.table.rows.len())
    }

    /// # Safety
    /// The dialog owns a live list view. Use the generation as well as
    /// the index, since a refresh can reuse a row's former position.
    unsafe fn selected(&self, window: DialogWindow<'_>) -> Option<usize> {
        if !window.is_live() || self.grid.is_null() {
            return None;
        }
        let position = SendMessageW(self.grid, 4096 + 12, u64::MAX, 2) as i32;
        if !window.is_live() || position < 0 {
            return None;
        }
        let tag = list_item_tag(self.grid, position)?;
        self.valid_selection(tag)
    }

    unsafe fn enable_actions(&self, window: DialogWindow<'_>) {
        let current = self.selected(window);
        let n = self.table.rows.len();
        for (cmd, enabled) in [
            (12, n < HEADER_ROWS),
            (13, current.is_some()),
            (14, current.is_some_and(|i| i + 1 < n)),
        ] {
            if !window.is_live() {
                return;
            }
            EnableWindow(GetDlgItem(window.handle, cmd), i32::from(enabled));
        }
    }

    unsafe fn columns(&self) {
        list_columns(
            self.grid,
            [
                wide_str!("Opening width"),
                wide_str!("Header"),
                wide_str!("Openings"),
            ],
            [47, 31, 22],
        );
    }

    fn labels(&self, plan: PlanRef<'_>) -> Vec<[Vec<u16>; 3]> {
        let totals = self.table.counts();
        self.table
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let span = if i + 1 == self.table.rows.len() {
                    if i == 0 {
                        "All openings".to_owned()
                    } else {
                        "Wider openings".to_owned()
                    }
                } else {
                    format!("Up to {}", plan_length_text(plan, row.view().num(c"upTo")))
                };
                let stock = stock_index(row.view().text(c"size")).unwrap_or(1);
                let label = if stock < 6 {
                    STOCK_NAMES[stock]
                } else {
                    beam_label(sizes[stock].depth)
                };
                [
                    span.encode_utf16().chain([0]).collect(),
                    windows_units(label).chain([0]).collect(),
                    totals[i].to_string().encode_utf16().chain([0]).collect(),
                ]
            })
            .collect()
    }

    /// # Safety
    /// Run only on the registered dialog thread. No plan references are
    /// retained across list messages, which can close the window.
    unsafe fn fill(&mut self, window: DialogWindow<'_>, focus: usize) {
        let grid = self.grid;
        let cells = self.labels(PlanRef::from_raw(plan()));
        let mut info = [0u16; 192];
        append_wide(
            &mut info,
            &format!(
                "{} openings use this table. {} have a custom size.",
                self.table.widths.len(),
                self.table.manual
            ),
        );
        let Some(next) = self.generation.checked_add(1) else {
            EndDialog(window.handle, 0);
            return;
        };
        self.generation = next;
        SendMessageW(grid, 11, 0, 0);
        if !window.is_live() {
            return;
        }
        SendMessageW(grid, 4096 + 9, 0, 0);
        for (i, [span, label, qty]) in cells.iter().enumerate() {
            if !window.is_live() {
                return;
            }
            let Some(tag) = control_tag(self.generation, i) else {
                break;
            };
            insert_tagged_row(grid, [span, label, qty], tag);
        }
        if !window.is_live() {
            return;
        }
        SetDlgItemTextW(window.handle, 16, info.as_mut_ptr());
        if !window.is_live() {
            return;
        }
        let mut selection = tagLVITEMW {
            stateMask: 3,
            state: 3,
            ..Default::default()
        };
        SendMessageW(grid, 4096 + 43, focus as u64, &raw mut selection as i64);
        if !window.is_live() {
            return;
        }
        SendMessageW(grid, 4096 + 67, 0, focus as i64);
        if !window.is_live() {
            return;
        }
        SendMessageW(grid, 4096 + 19, focus as u64, 0);
        if !window.is_live() {
            return;
        }
        SendMessageW(grid, 11, 1, 0);
        if window.is_live() {
            InvalidateRect(grid, null_mut(), 1);
            self.enable_actions(window);
        }
    }

    unsafe fn action(&mut self, window: DialogWindow<'_>, cmd: i32) {
        if cmd == 15 {
            self.table.rows = default_headers();
            self.fill(window, 0);
            return;
        }
        let current = if cmd == 12 {
            None
        } else {
            let Some(i) = self.selected(window) else {
                return;
            };
            Some(i)
        };
        if !window.is_live() {
            return;
        }
        if cmd == 14 {
            if let Some(i) = current.filter(|&i| self.table.erase(i)) {
                self.fill(window, i);
            }
            return;
        }
        let Some(mut row) = self.table.draft(current) else {
            return;
        };
        let wide_row = current.is_some_and(|i| i + 1 == self.table.rows.len());
        let mut settings = [
            Setting {
                page: wide_ptr!("Header"),
                path: c"upTo".as_ptr().cast_mut(),
                label: wide_ptr!("Opening width up to"),
                type_: POSITIVE,
                initial: 96.,
                min: 1.,
                max: 9998.,
                ..Setting::EMPTY
            },
            Setting {
                page: wide_ptr!("Header"),
                path: c"size".as_ptr().cast_mut(),
                label: if wide_row {
                    wide_ptr!("Wider openings")
                } else {
                    wide_ptr!("Header size")
                },
                type_: CHOICE,
                initial: 4.,
                options: c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                    .as_ptr()
                    .cast_mut(),
                ..Setting::EMPTY
            },
        ];
        let fields = &mut settings[usize::from(wide_row)..];
        let mut form = Inspector {
            title: wide_ptr!("Header Specification"),
            target: row.as_mut_ptr(),
            fields: fields.as_mut_ptr(),
            count: fields.len() as i32,
            owner: window.handle,
            ..Default::default()
        };
        // Only the detached draft is exposed to the nested inspector.
        while window.is_live() && inspect_settings(&mut form) {
            if !window.is_live() {
                return;
            }
            if self.table.conflict(current, row.view().num(c"upTo")) {
                native_prompt(
                    window.handle,
                    wide_ptr!("This width is already in the table. Choose a different width."),
                    wide_ptr!("Header Sizes"),
                    64,
                );
                continue;
            }
            if let Some(i) = current {
                self.table.rows.remove(i);
            }
            let i = insert_limit(&mut self.table.rows, row);
            self.fill(window, i);
            break;
        }
    }

    /// # Safety
    /// Dispatch only from the registered resource. For WM_NOTIFY, Windows
    /// lends the originating list's payload for this message.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        let h = window.handle;
        if msg == 272 {
            static ANCHORS: [DialogAnchor; 8] = [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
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
                    flags: GROW_X | MOVE_Y,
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
            self.grid = GetDlgItem(h, 10);
            if self.grid.is_null() {
                EndDialog(h, 0);
                return 0;
            }
            self.layout = dialog_layout(h, &ANCHORS);
            if !window.is_live() {
                return 0;
            }
            SendMessageW(self.grid, 4096 + 54, 0, 1 | 32 | 65536 | 16384);
            if window.is_live() {
                self.columns()
            }
            if window.is_live() {
                self.fill(window, 0)
            }
            if window.is_live() {
                SetFocus(self.grid);
            }
            return 0;
        }
        if self.grid.is_null() {
            return 0;
        }
        if resize_dialog(h, self.layout, msg, wp, lp) {
            if msg == 5 && window.is_live() {
                self.columns()
            }
            return 1;
        }
        if msg == 78 && wp == 10 && lp != 0 {
            let note = lp as *const tagNMHDR;
            if (*note).hwndFrom != self.grid || (*note).idFrom != 10 {
                return 0;
            }
            match (*note).code as i32 {
                -101 => self.enable_actions(window),
                -3 => {
                    // Copy the event values before querying a control which may dispatch again.
                    let click = lp as *const tagNMITEMACTIVATE;
                    let index = (*click).iItem as usize;
                    let tag = (*click).lParam;
                    if index < self.table.rows.len()
                        && (tag == 0 || self.valid_selection(tag) == Some(index))
                        && self.selected(window) == Some(index)
                        && window.is_live()
                    {
                        self.action(window, 13);
                    }
                }
                -155 => match (*(lp as *const tagLVKEYDOWN)).wVKey {
                    113 => self.action(window, 13),
                    45 => self.action(window, 12),
                    46 => self.action(window, 14),
                    _ => {}
                },
                _ => {}
            }
            return 0;
        }
        if msg != 273 {
            return 0;
        }
        match wp as u16 as i32 {
            1 => {
                EndDialog(h, 1);
            }
            2 => {
                EndDialog(h, 0);
            }
            cmd @ 12..=15 => self.action(window, cmd),
            _ => return 0,
        }
        1
    }
}

unsafe fn header_table(owner: *mut c_void, prepared: Option<HeaderTable>) -> Option<json::Owned> {
    let _guard = EditorGuard::enter();
    let mark = DrawingMark::capture()?;
    let Some(table) = prepared else {
        native_prompt(
            owner,
            wide_ptr!("This table has too many width limits to edit."),
            wide_ptr!("Header Sizes"),
            64,
        );
        return None;
    };
    let state = Rc::new(RefCell::new(HeaderEdit {
        table,
        grid: null_mut(),
        layout: DialogFrame::default(),
        generation: 0,
    }));
    let callback = state.clone();
    // The registration pins this private draft. A nested row editor may
    // pump commands for its parent. Ignore them until the edit completes.
    let accepted = run_dialog(owner, 228, move |window, msg, wp, lp| {
        if !window.is_live() {
            return 0;
        }
        let Ok(mut state) = callback.try_borrow_mut() else {
            return i64::from(msg == 273);
        };
        state.message(window, msg, wp, lp)
    });
    if accepted != 1 || !mark.current() {
        return None;
    }
    Some(Rc::try_unwrap(state).ok()?.into_inner().table.into_plan())
}

unsafe fn edit_headers() {
    let (stamp, prepared) = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let current = drawing.settings().field(c"headerTable");
        (
            current.stamp(0),
            HeaderTable::new(current, drawing.field(c"openings")),
        )
    };
    let Some(table) = (unsafe { header_table(app().main.get(), prepared) }) else {
        return;
    };
    let mut active = unsafe { PlanEdit::from_raw(plan()) };
    let mut settings = active.field(c"settings");
    if settings.view().field(c"headerTable").stamp(0) == stamp {
        settings.replace(c"headerTable", table);
        unsafe { changed(true) }
    }
}

#[cfg(test)]
mod header_tests {
    use super::*;

    #[test]
    fn headers_sort_preserve_custom_fields_and_count_openings_once() {
        let rows = json::Owned::from_bytes(
            br#"[{"size":"bad","upTo":70,"label":"kept"},{"size":"I-9.5","upTo":36}]"#,
        )
        .unwrap();
        let ops=json::Owned::from_bytes(br#"[{"width":36},{"width":36.0000009},{"width":36.01},{"width":72,"headerSize":"2x6"},{"width":10001}]"#).unwrap();
        let mut table = HeaderTable::new(rows.view(), ops.view()).unwrap();
        assert_eq!(table.manual, 1);
        assert_eq!(table.counts(), [2, 2]);
        assert_eq!(table.rows[0].view().text(c"size"), c"I-9.5");
        assert_eq!(table.rows[1].view().text(c"size"), c"2x12");
        assert_eq!(table.rows[1].view().num(c"upTo"), 9999.);
        assert!(table.conflict(None, 36.0000005));
        assert!(!table.conflict(Some(0), 36.));
        assert!(!table.erase(1));
        assert!(!table.erase(usize::MAX));
        assert!(table.erase(0));
        let out = table.into_plan();
        assert_eq!(out.view().at(0).text(c"label"), c"kept");
        assert_eq!(rows.view().at(0).num(c"upTo"), 70.);
    }

    #[test]
    fn missing_limits_and_delayed_header_notifications_are_rejected() {
        let mut source = json::Owned::empty_array();
        for i in 0..HEADER_ROWS {
            source.edit().append_owned(header_row(i as f64 + 1., 3));
        }
        let table = HeaderTable::new(source.view(), PlanRef::empty()).unwrap();
        assert!(table.draft(None).is_none());
        assert!(table.draft(Some(HEADER_ROWS)).is_none());
        source.edit().append_owned(header_row(1000., 2));
        assert!(HeaderTable::new(source.view(), PlanRef::empty()).is_none());
        let state = HeaderEdit {
            table,
            grid: null_mut(),
            layout: DialogFrame::default(),
            generation: 2,
        };
        assert_eq!(state.valid_selection(control_tag(2, 0).unwrap()), Some(0));
        assert_eq!(state.valid_selection(control_tag(1, 0).unwrap()), None);
        assert_eq!(
            state.valid_selection(control_tag(2, HEADER_ROWS).unwrap()),
            None
        );
        assert_eq!(state.valid_selection(0), None);
    }
}

fn can_rebuild(plan: PlanRef<'_>, member: PlanRef<'_>) -> bool {
    let key = member.text(c"owner");
    let owner = frame_parent(plan, key);
    !owner.is_null() && !retained_frame(plan, frame_category(key), owner)
}

/// # Safety
/// The drawing and optional member are readable.
#[no_mangle]
pub unsafe extern "C" fn rebuildable_parent(p: *mut Json, member: *mut Json) -> bool {
    unsafe { can_rebuild(PlanRef::from_raw(p), PlanRef::from_raw(member)) }
}

fn assembly_target(
    plan: PlanRef<'_>,
    rooms: PlanRef<'_>,
    preview: PlanRef<'_>,
    identity: *mut Json,
    cmd: i32,
) -> Option<FrameTarget> {
    if identity.is_null() {
        return None;
    }
    let member = if preview.as_ptr() == identity {
        preview
    } else {
        plan.field(c"framingMembers").resolve_child(identity)
    };
    let (owner, mask) = if !member.is_null() {
        if cmd == FRAME_PARENT && !can_rebuild(plan, member) {
            return None;
        }
        let key = member.text(c"owner");
        (frame_parent(plan, key), frame_category(key))
    } else if cmd == FRAME_PARENT {
        return None;
    } else if let Some(i) = plan.field(c"walls").child_index(identity) {
        (plan.field(c"walls").at(i), FRAME_WALL)
    } else if let Some(i) = plan.field(c"roofPlanes").child_index(identity) {
        (plan.field(c"roofPlanes").at(i), FRAME_ROOF)
    } else {
        let stored = plan.field(c"roomTags").resolve_child(identity);
        let room = if stored.is_null() {
            rooms.resolve_child(identity)
        } else {
            stored
        };
        if room.is_null() {
            return None;
        }
        (
            plan.field(c"levels").find_id(room.text(c"levelId")),
            FRAME_FLOOR | FRAME_CEILING,
        )
    };
    (!owner.is_null()).then_some(FrameTarget {
        parent: owner.as_ptr(),
        mask: mask as u32,
        ..FrameTarget::default()
    })
}

struct AssemblyEdit {
    items: Vec<FrameTarget>,
    build: u32,
    release: u32,
    retention: Vec<(i32, *const Json, bool)>,
}

impl AssemblyEdit {
    fn prepare(plan: PlanRef<'_>, cmd: i32, mut items: Vec<FrameTarget>) -> Self {
        combine_targets(&mut items);
        if cmd == FRAME_KEEP {
            for member in plan.field(c"framingMembers").children() {
                let key = member.text(c"owner");
                let parent = frame_parent(plan, key);
                if let Some(i) = target_index(&items, parent.as_ptr()) {
                    items[i].have |= frame_category(key) as u32;
                }
            }
        }
        let (mut build, mut release) = (0, 0);
        let mut retention = Vec::new();
        for target in &mut items {
            for group in FRAME_GROUPS {
                let bit = group as u32;
                if target.mask & bit == 0 {
                    continue;
                }
                let Some(collection) = frame_collection(group) else {
                    continue;
                };
                let owner = plan
                    .field(collection)
                    .resolve_child(target.parent.cast_mut());
                if owner.is_null() {
                    continue;
                }
                let retained = retained_frame(plan, group, owner);
                if cmd == FRAME_KEEP {
                    if !retained && target.have & bit == 0 {
                        target.build |= bit
                    }
                    if retained && automatic_frame(plan, group) {
                        release |= bit
                    }
                    retention.push((group, target.parent, !retained));
                } else if !retained && (cmd == FRAME_PARENT || !automatic_frame(plan, group)) {
                    target.build |= bit;
                }
            }
            build |= target.build;
        }
        Self {
            items,
            build,
            release,
            retention,
        }
    }

    /// # Safety
    /// The drawing and catalog are live on the editor thread. Nothing
    /// invokes a window callback between preparation and the final write.
    unsafe fn apply(self, mut plan: PlanEdit<'_>) -> Option<i32> {
        for (group, owner, retain) in self.retention {
            if !set_retained(&mut plan, group, owner, retain) {
                return None;
            }
        }
        if self.release != 0 {
            remove_auto_copies(&mut plan, self.release, null_mut())
        }
        if self.build == 0 {
            return Some(0);
        }
        let request = Rebuild {
            mask: self.build,
            selected: Some(&self.items),
            ..Rebuild::default()
        };
        unsafe { store_targets(&mut plan, request) }
    }
}

unsafe fn selected_frame(cmd: i32) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let p = plan();
    let edit = {
        // SAFETY: these are the live drawing and editor-owned transient
        // rows. Resolve each selected identity before reading its fields.
        let (drawing, rooms, preview) = unsafe {
            (
                PlanRef::from_raw(p),
                PlanRef::from_raw(app().room_refs.get()).field(c"roomTags"),
                PlanRef::from_raw(app().preview_member.get()),
            )
        };
        let targets = (0..selection_count())
            .filter_map(|i| assembly_target(drawing, rooms, preview, selected_at(i), cmd))
            .collect();
        AssemblyEdit::prepare(drawing, cmd, targets)
    };
    if edit.items.is_empty() {
        let message = if cmd == FRAME_PARENT {
            wide_ptr!("Select stored framing whose parent is not retained.")
        } else {
            wide_ptr!("Select a wall, room, roof plane or stored framing member first.")
        };
        unsafe { notice(message) }
        return;
    }
    if edit.build == 0 && cmd != FRAME_KEEP {
        let status = app().status.get();
        if !status.is_null() {
            unsafe {
                SetWindowTextW(
                    status,
                    wide_ptr!("Selected framing is automatic or retained. No rebuild is needed."),
                );
            }
        }
        return;
    }
    // SAFETY: selection clearing only updates local editor fields. It
    // happens before replacing any selected row. End the plan edit before
    // changed can run a modal prompt, undo the change or load another plan.
    let result = unsafe {
        select_one(null_mut());
        edit.apply(PlanEdit::from_raw(p))
    };
    unsafe { changed(result.is_some()) }
    if let Some(built) = result.filter(|_| cmd != FRAME_KEEP && mark.same_drawing()) {
        let status = app().status.get();
        if !status.is_null() {
            let suffix = if built == 1 { "" } else { "s" };
            let label: Vec<_> = format!("Rebuilt {built} framing member{suffix}.")
                .encode_utf16()
                .chain([0])
                .collect();
            unsafe {
                SetWindowTextW(status, label.as_ptr().cast_mut());
            }
        }
    }
}

// Earlier plans temporarily hid the building's 3D layers in a framing
// overview. Restore the recorded overrides without hiding layers the user
// has turned back on since. New views isolate framing inside their own tab.

fn restore_overview(mut plan: PlanEdit<'_>, show: bool) -> bool {
    let stash = plan.view().field(c"framingOverview");
    if stash.field(c"layers").kind() != OBJECT || plan.view().field(c"layers3d").kind() != OBJECT {
        return false;
    }
    let old = stash
        .field(c"layers")
        .children()
        .filter_map(|item| {
            let name = item.key()?.to_owned();
            let value = match item.kind() {
                NIL => None,
                J_BOOL => Some(item.scalar_number() != 0.),
                _ => return None,
            };
            Some((name, value))
        })
        .collect::<Vec<_>>();
    let before = stash.field(c"framing");
    let framing = if !show {
        Some(false)
    } else if before.kind() == J_BOOL {
        Some(before.scalar_number() != 0.)
    } else {
        None
    };
    let mut layers = plan.field(c"layers3d");
    for (name, value) in old {
        let live = layers.view().field(&name);
        if live.kind() != J_BOOL || live.scalar_number() != 0. {
            continue;
        }
        if let Some(value) = value {
            layers.set_flag(&name, value)
        } else {
            layers.unset(&name)
        }
    }
    if let Some(value) = framing {
        layers.set_flag(c"framing", value)
    } else {
        layers.unset(c"framing")
    }
    plan.unset(c"framingOverview");
    true
}

unsafe fn framing_overview(ortho: bool) {
    if restore_overview(PlanEdit::from_raw(plan()), true) {
        changed(true);
        if app().view.get() == PLAN_VIEW || app().view.get() == FRAME_VIEW {
            show_view(ORBIT_VIEW);
        }
        return;
    }
    if app().view.get() == FRAME_VIEW
        && (orthographic_view() as i32) == (ortho as i32)
        && current_camera().is_null()
    {
        view_command(VIEW_CLOSE);
        return;
    }
    if !open_overview(FRAME_VIEW, ortho) {
        return;
    }
    if !app().fit_box.get().has_frame
        && !app().main.get().is_null()
        && native_prompt(
            app().main.get(),
            wide_ptr!("No framing members are visible. Open Build Framing?"),
            wide_ptr!("Build Framing"),
            (32 | 4) as u32,
        ) == 6
    {
        framing_defaults();
        fit_overview();
        redraw();
    }
}

#[no_mangle]
pub unsafe extern "C" fn frame_command(cmd: i32) -> bool {
    if cmd >= FRAME_JOIST && cmd <= FRAME_REF {
        begin_variant(LINE_TOOL, cmd, None);
        return true;
    }
    let p: *mut Json = plan();
    'cases1: {
        match cmd {
            FRAMING_DEFAULTS => {
                framing_defaults();
            }
            FRAME_LEVEL => {
                level_framing();
            }
            FRAME_HEADERS => {
                edit_headers();
            }
            FRAME_SELECTED | FRAME_PARENT | FRAME_KEEP => {
                selected_frame(cmd);
            }
            FRAME_ALL => {
                let mut mask: u32 = 0u32;
                {
                    let mut i: i32 = 1;
                    while i <= FRAME_ROOF {
                        if !frame_auto(p, i) {
                            mask |= i as u32;
                        }
                        i *= 2;
                    }
                }
                select_one(null_mut::<Json>());
                changed(
                    (mask == 0 || (store_frame(p, mask, null_mut::<Json>(), false) as i32) != 0),
                );
                break 'cases1;
            }
            FRAME_PLAN => {
                frame_overlay(!is(
                    p,
                    c"activeLayerSet".as_ptr().cast_mut(),
                    c"framing-plan".as_ptr().cast_mut(),
                ));
                select_one(null_mut::<Json>());
                changed(true);
                show_view(PLAN_VIEW);
            }
            FRAME_VIEW | FRAME_ORTHO => {
                framing_overview(cmd == FRAME_ORTHO);
            }
            SHOW_FRAME => {
                let on: bool = app().view.get() != FRAME_VIEW
                    && !visible(p, c"framing".as_ptr().cast_mut(), true);
                if (on as i32) != 0 || !restore_overview(PlanEdit::from_raw(p), false) {
                    setbool(
                        ensure(p, c"layers3d".as_ptr().cast_mut(), OBJECT),
                        c"framing".as_ptr().cast_mut(),
                        on,
                    );
                }
                changed(true);
                if app().view.get() == PLAN_VIEW || app().view.get() == FRAME_VIEW {
                    show_view(ORBIT_VIEW);
                }
                break 'cases1;
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

/* A hit on a live assembly is transient. Its first edit makes a retained copy. */

/// # Safety
/// On the editor thread, the previous proxy must be detached, owned by
/// the editor and no longer borrowed. Replacing it ends its native lifetime.
unsafe fn install_preview(record: MemberRecord) -> *mut Json {
    let mut proxy = json::Owned::empty_object();
    record.update(proxy.edit());
    proxy.edit().set_text(c"id", c"auto:member");
    proxy.edit().set_text(c"levelId", &record.level);
    let editor = app();
    let old = editor.preview_member.get();
    if editor.contains_item(old) {
        editor.context_selection.set(false);
        editor.dim_extensions.set(false);
        if !editor.toggle_item(old) {
            return null_mut();
        }
    }
    let raw = proxy.into_raw();
    editor.preview_member.set(raw);
    // SAFETY: the editor transferred its detached proxy after deselection.
    std::mem::drop(unsafe { json::Owned::take_root(old) });
    raw
}

/// # Safety
/// The member and its source links must be readable. A generated member
/// replaces the previous unborrowed proxy on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn timber_pick(m: *mut Timber) -> *mut Json {
    if !on_editor_thread() {
        return null_mut();
    }
    let Some(member) = (unsafe { m.as_ref() }) else {
        return null_mut();
    };
    if !member.source.is_null() {
        return if unsafe { item_locked(member.source) } {
            null_mut()
        } else {
            member.source
        };
    }
    if member.parent.is_null()
        || unsafe { PlanRef::from_raw(plan()) }
            .field(c"layerLocks")
            .flag(c"framing")
    {
        return null_mut();
    }
    // SAFETY: copy all identifiers and strings before changing the selection.
    let record = unsafe { MemberRecord::capture(member) };
    unsafe { install_preview(record) }
}

fn nearest_member(
    frame: &FrameParts<'_>,
    plan: PlanRef<'_>,
    pos: V,
    zoom: f64,
) -> Option<MemberRecord> {
    let mut best = None;
    let mut score = f64::INFINITY;
    for member in frame.members() {
        if !member.source.is_null()
            || member.parent.is_null()
            || !member.on_plan()
            || !member.visible(plan, true)
        {
            continue;
        }
        let m = member.timber;
        let a = v(m.a.x, m.a.z);
        let b = v(m.b.x, m.b.z);
        let distance = dist(pos, closest(pos, a, b));
        if distance > fmax(m.width, m.depth) * 0.5 + 3. / zoom {
            continue;
        }
        let outline = TimberOutline::project(m);
        let within = contains(outline.points(), pos);
        if !within && distance * zoom > 3. {
            continue;
        }
        let mut value = if within { 0. } else { 10. }
            + distance * zoom
            + if dist(a, b) > 0.1 { 1. } else { 0. };
        if matches!(member.role.to_bytes(), b"top-plate" | b"bottom-plate") {
            value += 20.
        }
        if value < score {
            best = Some(member);
            score = value;
        }
    }
    best.map(|m| MemberRecord::read(m.timber, m.level, m.parent, m.role, m.size, m.chord))
}

/// # Safety
/// The active drawing, its scene and fallback are readable during picking.
/// The caller releases any borrow of the previous proxy before picking.
#[no_mangle]
pub unsafe extern "C" fn pick_frame_member(pos: V, fallback: *mut Json) -> *mut Json {
    if !on_editor_thread() {
        return fallback;
    }
    let (drawing, item) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(fallback)) };
    if drawing.field(c"layerLocks").flag(c"framing")
        || !layer_visible(drawing, c"framing", false)
        || !item.field(c"g").is_null()
        || drawing
            .field(c"framingLines")
            .child_index(fallback)
            .is_some()
    {
        return fallback;
    }
    let record = {
        let level = drawing.field(c"levels").at(app().level.get());
        let f = unsafe { FrameParts::for_level(drawing, level.id()) };
        nearest_member(&f, drawing, pos, tool_zoom())
    };
    record.map_or(fallback, |r| unsafe { install_preview(r) })
}

fn replace_preview_selection(preview: *mut Json, stored: *mut Json) {
    let editor = app();
    if editor.sel.get() == preview {
        editor.sel.set(stored);
    }
    for slot in &editor.others.as_array_of_cells()[..editor.secondary_count()] {
        if slot.get() == preview {
            slot.set(stored);
        }
    }
}

/// # Safety
/// Resolve a live preview into the editor's writable drawing. All prior
/// borrows of the framing arrays must have ended before this call.
unsafe fn retain_preview(preview: *mut Json, request: &RetainMember) -> Option<i32> {
    if preview.is_null() || preview != app().preview_member.get() || !selected(preview) {
        return None;
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let index = unsafe { request.resolve(&mut drawing) }?;
    let stored = drawing.field(c"framingMembers").at(index).as_mut_ptr();
    replace_preview_selection(preview, stored);
    Some(index)
}

/// # Safety
/// On the editor thread the plan is writable and the preview is live.
#[no_mangle]
pub unsafe extern "C" fn resolve_frame_edit() -> bool {
    if !on_editor_thread() {
        return false;
    }
    let preview = app().preview_member.get();
    if !selected(preview) {
        return true;
    }
    let request = {
        let (drawing, item) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(preview)) };
        let Some(member) = FrameMember::read(drawing, item) else {
            return false;
        };
        RetainMember::new(&member)
    };
    unsafe { retain_preview(preview, &request) }.is_some()
}

/// # Safety
/// The timber is editable and its role is null or terminated.
#[no_mangle]
pub unsafe extern "C" fn change_member_axis(m: *mut Timber) {
    let Some(m) = (unsafe { m.as_mut() }) else {
        return;
    };
    let role = if m.role.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(m.role) }
    };
    set_axis(m, role)
}

#[derive(Clone, Copy)]
pub(crate) struct JoistDefaults {
    spacing: f64,
    size: &'static CStr,
}

impl JoistDefaults {
    pub(crate) fn read(plan: PlanRef<'_>, index: i32) -> Self {
        let levels = plan.field(c"levels");
        let above = levels.at(index.saturating_add(1));
        let ceiling = above.is_null();
        let floor = if ceiling { levels.at(index) } else { above };
        let key = if ceiling {
            c"ceilingSpacing"
        } else {
            c"floorSpacing"
        };
        let default = plan.settings().number(c"joistSpacing", 16.);
        Self {
            spacing: clamp(floor.field(c"framing").number(key, default), 8., 48.),
            size: STOCK_NAMES[joist_index(plan, floor, ceiling)],
        }
    }

    fn spacing(self, line: PlanRef<'_>) -> f64 {
        let value = line.num(c"spacing");
        if value >= 4. {
            clamp(value, 4., 96.)
        } else {
            self.spacing
        }
    }

    pub(crate) fn label(self, line: PlanRef<'_>) -> CString {
        let size = line.text(c"size");
        let size = if size.is_empty() || size == c"auto" {
            self.size
        } else {
            size
        };
        bounded_label(
            &[
                size,
                c" @ ",
                &units::six_digits(self.spacing(line)),
                c"\" O.C.",
            ],
            87,
        )
    }
}

/// # Safety
/// The current drawing and line are readable. Supply 88 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn joist_line_label(line: *mut Json, label: *mut i8) {
    if label.is_null() || !on_editor_thread() {
        return;
    }
    let defaults = JoistDefaults::read(unsafe { PlanRef::from_raw(plan()) }, app().level.get());
    let text = defaults.label(unsafe { PlanRef::from_raw(line) });
    // SAFETY: the label is bounded to 87 bytes plus its terminator.
    unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), label, text.to_bytes_with_nul().len()) }
}

fn line_dimensions(mut draft: PlanEdit<'_>) {
    let delta = draft.view().direction();
    draft.set_number(c"_length", length(delta));
    draft.set_number(c"_angle", -atan2(delta.y, delta.x));
}

fn frame_line_values(mut draft: PlanEdit<'_>, previous: PlanRef<'_>, defaults: JoistDefaults) {
    let line = draft.view();
    let a = line.point(c"a");
    if line.is(c"kind", c"reference-marker") {
        draft.set_point(c"b", a);
        return;
    }
    if moved_field(line, previous, c"_length") || moved_field(line, previous, c"_angle") {
        let delta = rotate(v(line.num(c"_length"), 0.), -line.num(c"_angle"));
        draft.set_point(c"b", add(a, delta));
    } else {
        line_dimensions(draft.reborrow());
    }
    let line = draft.view();
    if line.is(c"kind", c"joist-direction") && !line.flag(c"_custom") {
        if !previous.flag(c"_custom") && moved_field(line, previous, c"spacing") {
            draft.set_flag(c"_custom", true);
        } else {
            draft.set_number(c"spacing", defaults.spacing)
        }
    }
}

fn apply_frame_line(mut line: PlanEdit<'_>, mut draft: json::Owned) {
    let inherited = line.view().is(c"kind", c"joist-direction") && !draft.view().flag(c"_custom");
    for key in [c"_length", c"_angle", c"_custom"] {
        draft.edit().unset(key)
    }
    line.merge(draft);
    if inherited {
        line.unset(c"spacing")
    }
    for key in [c"size", c"style"] {
        if line.view().text(key).is_empty() {
            line.unset(key)
        }
    }
}

fn line_fields(mut draft: PlanEdit<'_>, defaults: JoistDefaults) -> InspectorFields {
    let line = draft.view();
    let marker = line.is(c"kind", c"reference-marker");
    let bearing = line.is(c"kind", c"bearing-line");
    let joist = line.is(c"kind", c"joist-direction");
    let block = line.is(c"kind", c"blocking");
    let girder = line.is(c"kind", c"girder-truss");
    let mut fields = InspectorFields::default();

    fields
        .add(
            wide_str!("Line"),
            c"a.x",
            if marker {
                wide_str!("X")
            } else {
                wide_str!("Start X")
            },
            DISTANCE,
        )
        .range(0., -10000000., 10000000.);
    fields
        .add(
            wide_str!("Line"),
            c"a.y",
            if marker {
                wide_str!("Y")
            } else {
                wide_str!("Start Y")
            },
            DISTANCE,
        )
        .range(0., -10000000., 10000000.);
    if !marker {
        line_dimensions(draft.reborrow());
        fields
            .add(wide_str!("Line"), c"b.x", wide_str!("End X"), DISTANCE)
            .range(0., -10000000., 10000000.);
        fields
            .add(wide_str!("Line"), c"b.y", wide_str!("End Y"), DISTANCE)
            .range(0., -10000000., 10000000.);
        fields
            .add(wide_str!("Line"), c"_length", wide_str!("Length"), POSITIVE)
            .range(0., 1., 10000000.);
        fields
            .add(
                wide_str!("Line"),
                c"_angle",
                wide_str!("Angle (degrees)"),
                DEGREES,
            )
            .range(0., -360., 360.);
    }
    if marker || bearing {
        fields
            .add(
                wide_str!("Line"),
                c"_guide",
                wide_str!("Effect"),
                READ_FIELD,
            )
            .options(if marker {
                c"Reference for joists and rafters."
            } else {
                c"Joists lap or butt at this line."
            });
    } else {
        fields
            .add(
                wide_str!("Framing"),
                c"size",
                if joist {
                    wide_str!("Joists")
                } else if block {
                    wide_str!("Block size")
                } else {
                    wide_str!("Chords")
                },
                CHOICE,
            )
            .options(if joist {
                c"=Use defaults|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
            } else if block {
                c"=Use defaults|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
            } else {
                c"=Use defaults|2x4|2x6"
            });
        if joist {
            draft.set_flag(c"_custom", !draft.view().field(c"spacing").is_null());
            draft.set_number(c"spacing", defaults.spacing(draft.view()));
            fields.add(
                wide_str!("Framing"),
                c"_custom",
                wide_str!("Custom spacing"),
                CHECK_BOX,
            );
            fields
                .add(
                    wide_str!("Framing"),
                    c"spacing",
                    wide_str!("Spacing on center"),
                    POSITIVE,
                )
                .range(0., 8., 48.);
        }
        if girder {
            fields
                .add(wide_str!("Framing"), c"plies", wide_str!("Plies"), INTEGER)
                .range(2., 1., 4.);
        }
        if block {
            fields
                .add(wide_str!("Framing"), c"style", wide_str!("Pattern"), CHOICE)
                .options(c"=Use defaults|inline=In line|stagger=Staggered");
        }
        fields
            .add(
                wide_str!("Framing"),
                c"_info",
                if joist {
                    wide_str!("Label")
                } else if block {
                    wide_str!("Blocks")
                } else {
                    wide_str!("Truss")
                },
                READ_FIELD,
            )
            .options(c"");
        if joist {
            fields
                .add(
                    wide_str!("Framing"),
                    c"_effect",
                    wide_str!("Effect"),
                    READ_FIELD,
                )
                .options(c"Joists run parallel to the line.");
        }
    }

    fields
}

struct LinePreview {
    model: json::Owned,
    index: i32,
    level: CString,
}

impl LinePreview {
    fn new(plan: PlanRef<'_>, line: PlanRef<'_>, floor: i32) -> Option<Self> {
        let mut model = json::Owned::empty_object();
        for key in [
            c"levels",
            c"layerSets",
            c"activeLayerSet",
            c"framingMembers",
            c"framingLines",
            c"framingRetained",
            c"walls",
            c"openings",
            c"wallTypes",
            c"beams",
            c"roofPlanes",
            c"skylights",
            c"dormers",
            c"roomTags",
            c"stairs",
            c"ceilingPlanes",
            c"settings",
            c"decks",
            c"roomTypes",
            c"roomTypeEdits",
            c"foundation",
        ] {
            model.edit().copy_field(plan, key)
        }
        let index = plan
            .field(c"framingLines")
            .child_index(line.as_ptr().cast_mut())?;
        let active = plan.text(c"activeLayerSet");
        let sets = model.view().field(c"layerSets");
        let position = sets.children().position(|set| set.is(c"id", active));
        if let Some(i) = position {
            let mut visibility = model
                .edit()
                .into_field(c"layerSets")
                .into_at(i as i32)
                .into_field(c"overrides");
            visibility.set_flag(c"framing", true);
            visibility.set_flag(c"framing-lines", true);
            visibility.set_flag(c"framing-labels", false);
        }
        Some(Self {
            model,
            index,
            level: plan.field(c"levels").at(floor).id().to_owned(),
        })
    }

    /// # Safety
    /// The editor catalog is available to the preview generator.
    unsafe fn feedback(&mut self, draft: PlanRef<'_>, defaults: JoistDefaults) -> Option<CString> {
        let item = self
            .model
            .edit()
            .into_field(c"framingLines")
            .into_at(self.index);
        apply_frame_line(item, draft.duplicate()?);
        match draft.text(c"kind").to_bytes() {
            b"joist-direction" => return Some(defaults.label(draft)),
            b"reference-marker" | b"bearing-line" => return None,
            _ => (),
        }
        let drawing = self.model.view();
        let line = drawing.field(c"framingLines").at(self.index);
        let frame =
            unsafe { FrameParts::build(drawing, FRAME_EVERY as u32, false, Some(&self.level)) };
        if frame.limited() {
            return Some(c"Framing limit reached.".to_owned());
        }
        let mut count = 0;
        let mut label = c"";
        for m in frame.members().filter(|m| m.source.same_node(line)) {
            let text = fixed_cstr(&m.timber.label);
            if !text.is_empty() {
                label = text
            }
            count += 1;
        }
        let text = if draft.is(c"kind", c"blocking") {
            return CString::new(count.to_string()).ok();
        } else if !label.is_empty() {
            label
        } else if length(draft.direction()) < 24. {
            c"Trusses need at least 24 inches."
        } else if draft.is(c"kind", c"floor-truss") {
            c"Place inside a floor or ceiling."
        } else {
            c"Draw across roof planes."
        };
        Some(text.to_owned())
    }
}

struct FrameLineEdit {
    mark: DrawingMark,
    defaults: JoistDefaults,
    initial: json::Owned,
    previous: RefCell<json::Owned>,
    preview: RefCell<Option<LinePreview>>,
    stamp: std::cell::Cell<Option<u64>>,
    busy: std::cell::Cell<bool>,
}

/// # Safety
/// The inspector lends its paint DC and a readable temporary draft.
unsafe extern "C" fn framing_example(
    dc: *mut c_void,
    r: tagRECT,
    draft: *mut Json,
    token: *mut c_void,
) {
    let Some(state) = InspectorContext::<FrameLineEdit>::lookup(token) else {
        return;
    };
    if !state.mark.current() || dc.is_null() {
        return;
    }
    // A nested paint sees no preview while this one is in use.
    let Some(mut preview) = state.preview.take() else {
        return;
    };
    let mut pv = SpecPreview {
        plan: preview.model.as_mut_ptr(),
        scale: 1.,
        technique: 3,
        ..SpecPreview::default()
    };
    let line = unsafe { PlanRef::from_raw(draft) };
    // SAFETY: the local preview exclusively owns its model. Painting is
    // synchronous and restores the editor's drawing before returning.
    unsafe {
        pv.flat = drawing_extent(
            PlanRef::from_raw(scene_library().data),
            preview.model.view(),
            Some(&preview.level),
        );
        include(&raw mut pv.flat, line.point(c"a"));
        include(&raw mut pv.flat, line.point(c"b"));
        preview_paint(&raw mut pv, dc, r);
    }
    state.preview.replace(Some(preview));
}

unsafe extern "C" fn framing_line_edits(h: *mut c_void, edits: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<FrameLineEdit>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, token) else {
        return;
    };
    if state.busy.get() || !state.mark.current() {
        return;
    }
    let _busy = TemporaryCell::new(&state.busy, true);
    let Some(mut draft) = ui.draft(state.initial.view()) else {
        return;
    };
    frame_line_values(draft.edit(), state.previous.borrow().view(), state.defaults);
    let line = draft.view();
    let marker = line.is(c"kind", c"reference-marker");
    if !marker && length(line.direction()) < 1. - 1e-7 {
        ui.validation(Some(wide_str!(
            "The endpoints must be at least one inch apart."
        )));
        return;
    }
    ui.validation(None);
    if !marker {
        for key in [
            c"b.x", c"b.y", c"_length", c"_angle", c"_custom", c"spacing",
        ] {
            ui.sync(state.initial.view(), line, key);
        }
        ui.enable(c"spacing", line.flag(c"_custom"));
    }
    let stamp = line.stamp(0);
    if state.stamp.get() != Some(stamp) && ui.active() && state.mark.current() {
        if let Some(mut model) = state.preview.take() {
            // SAFETY: no UI callback holds the private model or its drawing.
            let text = unsafe { model.feedback(line, state.defaults) };
            state.preview.replace(Some(model));
            state.stamp.set(Some(stamp));
            if let Some(text) = text {
                ui.readout(c"_info", &text)
            }
        }
    }
    state.previous.replace(draft);
}

unsafe fn line_specification(o: *mut Json) -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    let (row, mut draft, mut fields, state, marker) = {
        // SAFETY: resolve the selected line before copying it. No plan
        // references or pointers into its arrays are used after dispatch.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let Some(row) = DrawingRow::capture(drawing, c"framingLines", o) else {
            return false;
        };
        let line = drawing.field(c"framingLines").resolve_child(o);
        let Some(mut draft) = line.duplicate() else {
            return false;
        };
        let floor = app().level.get();
        let defaults = JoistDefaults::read(drawing, floor);
        let fields = line_fields(draft.edit(), defaults);
        let preview = if visiting_specs() {
            None
        } else {
            LinePreview::new(drawing, line, floor)
        };
        let state = Rc::new(FrameLineEdit {
            mark,
            defaults,
            initial: draft.view().duplicate().unwrap(),
            previous: RefCell::new(draft.view().duplicate().unwrap()),
            preview: RefCell::new(preview),
            busy: std::cell::Cell::new(false),
            stamp: std::cell::Cell::new(None),
        });
        (
            row,
            draft,
            fields,
            state,
            line.is(c"kind", c"reference-marker"),
        )
    };
    let Some(context) = InspectorContext::register(state.clone()) else {
        return true;
    };
    let options = Inspector {
        diagram: Some(framing_example),
        context: context.token(),
        on_edit: Some(framing_line_edits),
        ..Inspector::default()
    };
    if !unsafe { fields.edit_using(wide_str!("Framing Line Specification"), &mut draft, options) } {
        return true;
    }
    let Some(i) = row.locate(unsafe { PlanRef::from_raw(plan()) }) else {
        return true;
    };
    if visiting_specs() || marker {
        frame_line_values(draft.edit(), state.previous.borrow().view(), state.defaults)
    }
    let ok = marker || length(draft.view().direction()) >= 1. - 1e-7;
    if ok {
        let item = unsafe { PlanEdit::from_raw(plan()) }
            .into_field(c"framingLines")
            .into_at(i);
        apply_frame_line(item, draft);
    }
    unsafe { changed(ok) }
    true
}

fn top_offset(m: &Timber) -> f64 {
    (m.depth * 0.5) / fmax(0.2, m.axis.y.abs())
}

fn moved_field(o: PlanRef<'_>, prev: PlanRef<'_>, key: &CStr) -> bool {
    (o.num(key) - prev.num(key)).abs() > 1e-7
}

fn member_roles(names: PlanRef<'_>, role: &CStr) -> json::Owned {
    let mut list = json::Owned::empty_array();
    let mut add = |key: &CStr, label: &CStr| {
        let mut row = json::Owned::empty_object();
        row.edit().set_text(c"label", label);
        row.edit().set_text(c"id", key);
        list.edit().append_owned(row);
    };
    for name in names.children() {
        if let Some(key) = name.key() {
            add(key, name.as_text());
        }
    }
    if names.field(role).is_null() {
        add(role, role);
    }
    list
}

fn member_source(group: i32, parent: PlanRef<'_>) -> CString {
    match group {
        FRAME_FLOOR | FRAME_CEILING => {
            let name = bounded_label(&[parent.text(c"name")], 400);
            let which = if group == FRAME_FLOOR {
                c"Floor"
            } else {
                c"Ceiling"
            };
            bounded_label(&[which, c" platform of ", &name], 511)
        }
        FRAME_WALL => c"Wall framing".to_owned(),
        _ => c"Roof plane framing".to_owned(),
    }
}

fn vertical_member(m: &Timber) -> bool {
    hypot(m.b.x - m.a.x, m.b.z - m.a.z) < 1. && (m.a.y - m.b.y).abs() >= 0.1
}

fn member_fields(
    mut draft: PlanEdit<'_>,
    library: PlanRef<'_>,
    member: &FrameMember<'_>,
    keep: bool,
    automatic: bool,
    live: bool,
) -> InspectorFields {
    let m = &member.geometry;
    let vertical = vertical_member(m);
    let roles = member_roles(library.field(c"timberRoles"), member.role);
    draft.set_text(c"role", member.role);
    draft.set_text(c"size", member.size);
    draft.set_text(c"label", fixed_cstr(&m.label));
    draft.set_text(c"follow", member.item.text(c"follow"));
    draft.set_flag(c"plumb", m.plumb);
    draft.set_number(c"plies", f64::from(m.plies.max(1)));
    let base = member.level.num(c"elevation");
    for (key, value) in [
        (c"ax", m.a.x),
        (c"az", m.a.z),
        (c"ay", m.a.y + top_offset(m) - base),
        (c"bx", m.b.x),
        (c"bz", m.b.z),
        (c"by", m.b.y + top_offset(m) - base),
        (c"width", m.width),
        (c"depth", m.depth),
    ] {
        draft.set_number(key, value);
    }
    let mut fields = InspectorFields::default();

    fields
        .add(wide_str!("Member"), c"role", wide_str!("Role"), CHOICE)
        .items(roles);
    fields
        .add(wide_str!("Member"), c"size", wide_str!("Stock"), CHOICE)
        .options(c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16");
    fields
        .add(
            wide_str!("Member"),
            c"width",
            wide_str!("Actual width"),
            POSITIVE,
        )
        .range(m.width, 0.01f64, 1200.);
    fields
        .add(
            wide_str!("Member"),
            c"depth",
            wide_str!("Actual depth"),
            POSITIVE,
        )
        .range(m.depth, 0.01f64, 1200.);
    fields
        .add(wide_str!("Member"), c"plies", wide_str!("Plies"), INTEGER)
        .range(fmax(1., m.plies as f64), 1., 12.);
    fields
        .add(
            wide_str!("Member"),
            c"plumb",
            wide_str!("Plumb cuts"),
            CHECK_BOX,
        )
        .initial(f64::from(m.plumb));
    fields.add(
        wide_str!("Member"),
        c"label",
        wide_str!("Plan label"),
        LABEL,
    );
    if !member.parent.is_null() {
        let owner = member_source(m.group, member.parent);
        draft.set_flag(c"_retainAssembly", keep);
        fields
            .add(
                wide_str!("Member"),
                c"_source",
                wide_str!("Built from"),
                READ_FIELD,
            )
            .options(&owner);
        fields.add(
            wide_str!("Member"),
            c"_retainAssembly",
            wide_str!("Retain Framing"),
            CHECK_BOX,
        );
    }
    fields.add(
        wide_str!("Position"),
        c"ax",
        if vertical {
            wide_str!("X")
        } else {
            wide_str!("Start X")
        },
        DISTANCE,
    );
    fields.add(
        wide_str!("Position"),
        c"az",
        if vertical {
            wide_str!("Y")
        } else {
            wide_str!("Start Y")
        },
        DISTANCE,
    );
    if vertical {
        draft.set_number(c"bottom", fmin(m.a.y, m.b.y) - base);
        draft.set_number(c"_height", (m.b.y - m.a.y).abs());
        fields.add(
            wide_str!("Position"),
            c"bottom",
            wide_str!("Bottom above floor"),
            DISTANCE,
        );
        fields
            .add(
                wide_str!("Position"),
                c"_height",
                wide_str!("Height"),
                POSITIVE,
            )
            .range(0., 0.1f64, 1000000.);
    } else {
        draft.set_number(c"_length", hypot(m.b.x - m.a.x, m.b.z - m.a.z));
        fields.add(
            wide_str!("Position"),
            c"ay",
            wide_str!("Start top above floor"),
            DISTANCE,
        );
        fields.add(wide_str!("Position"), c"bx", wide_str!("End X"), DISTANCE);
        fields.add(wide_str!("Position"), c"bz", wide_str!("End Y"), DISTANCE);
        fields.add(
            wide_str!("Position"),
            c"by",
            wide_str!("End top above floor"),
            DISTANCE,
        );
        fields
            .add(
                wide_str!("Position"),
                c"_length",
                wide_str!("Plan length"),
                POSITIVE,
            )
            .range(0., 1., 1000000.);
        if member.parent.is_null() {
            fields
                .add(
                    wide_str!("Position"),
                    c"follow",
                    wide_str!("Follow"),
                    CHOICE,
                )
                .options(c"=Fixed|platform=Floor or ceiling|roof=Roof");
        }
    }
    if !member.parent.is_null() {
        let note = if keep && automatic {
            c"Uncheck Retain Framing to restore automatic framing."
        } else if keep {
            c"Kept during rebuilds"
        } else if live {
            c"Editing retains the assembly"
        } else {
            c"Rebuilding replaces this member unless retained."
        };
        fields
            .add(
                wide_str!("Position"),
                c"_state",
                wide_str!("Framing"),
                READ_FIELD,
            )
            .options(note);
    }
    fields
}

/// Heights in the dialog refer to the top edge. Stored geometry follows
/// the centerline. Rebuild from the same starting shape on each keystroke.
fn member_values(
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    member: &FrameMember<'_>,
    mut draft: PlanEdit<'_>,
    previous: PlanRef<'_>,
) -> Option<MemberRecord> {
    let original = &member.geometry;
    let mut m = *original;
    let base = member.level.num(c"elevation");
    let stock = FramingStock::named(draft.view().text(c"size"));
    let mut role = draft.view().text(c"role").to_owned();
    m.plies = clamp(draft.view().num(c"plies"), 1., 12.) as i32;
    let beam = role.as_c_str() == c"roof-beam";
    let stock_change = !previous.is(c"size", stock.name());
    if (stock_change
        || beam != previous.is(c"role", c"roof-beam")
        || (beam && moved_field(draft.view(), previous, c"plies")))
        && !moved_field(draft.view(), previous, c"width")
    {
        draft.set_number(
            c"width",
            stock.width() * if beam { f64::from(m.plies) } else { 1. },
        );
    }
    if stock_change && !moved_field(draft.view(), previous, c"depth") {
        draft.set_number(c"depth", stock.depth());
    }
    let input = draft.view();
    m.width = input.num(c"width");
    m.depth = input.num(c"depth");
    m.plumb = input.flag(c"plumb");
    if !(m.width > 0. && m.depth > 0. && m.width.is_finite() && m.depth.is_finite())
        || role.is_empty()
    {
        return None;
    }
    copy_label(&mut m.label, input.text(c"label"));
    let a = v(input.num(c"ax"), input.num(c"az"));
    let mut b = v(input.num(c"bx"), input.num(c"bz"));
    if vertical_member(original) {
        let bottom = base + input.num(c"bottom");
        let height = input.num(c"_height");
        if height < 0.1 {
            return None;
        }
        if (height - (m.b.y - m.a.y).abs()).abs() > 1e-7 {
            m.precut = 0.;
        }
        let up = m.a.y <= m.b.y;
        m.a = V3 {
            x: a.x,
            y: bottom + if up { 0. } else { height },
            z: a.y,
        };
        m.b = V3 {
            x: (a.x + b.x) - original.a.x,
            y: bottom + if up { height } else { 0. },
            z: (a.y + b.y) - original.a.z,
        };
    } else {
        if moved_field(input, previous, c"_length") {
            let mut dir = unit(sub(b, a));
            if length(dir) < 0.5 {
                dir = v(1., 0.);
            }
            b = add(a, mul(dir, input.num(c"_length")));
            draft.set_number(c"bx", b.x);
            draft.set_number(c"bz", b.y);
        }
        let run = dist(a, b);
        if run < 1. - 1e-7 {
            return None;
        }
        draft.set_number(c"_length", run);
        let input = draft.view();
        let height = moved_field(input, previous, c"ay") || moved_field(input, previous, c"by");
        if height && previous.is(c"follow", input.text(c"follow")) {
            draft.set_text(c"follow", c"");
        }
        let input = draft.view();
        m.a = V3 {
            x: a.x,
            y: base + input.num(c"ay"),
            z: a.y,
        };
        m.b = V3 {
            x: b.x,
            y: base + input.num(c"by"),
            z: b.y,
        };
        if (m.b.y - m.a.y - (original.b.y - original.a.y)).abs() > 1e-7
            || dist(a, v(original.a.x, original.a.z)) > 1e-5
            || dist(b, v(original.b.x, original.b.z)) > 1e-5
            || beam != (member.role == c"roof-beam")
        {
            set_axis(&mut m, &role);
        }
        let offset = top_offset(&m);
        m.a.y -= offset;
        m.b.y -= offset;
        let follow = input.text(c"follow");
        if member.parent.is_null() && !follow.is_empty() {
            if let Some(name) = follow_member(library, plan, member.level, &mut m, &role, follow) {
                role = name.to_owned();
            }
            draft.set_number(c"ay", m.a.y + top_offset(&m) - base);
            draft.set_number(c"by", m.b.y + top_offset(&m) - base);
            draft.set_flag(c"plumb", m.plumb);
        }
    }
    let length = member_length(&m);
    if length < 0.1 || !length.is_finite() {
        return None;
    }
    Some(MemberRecord::read(
        &m,
        member.level,
        member.parent,
        &role,
        stock.name(),
        member.chord,
    ))
}

#[derive(Clone, Copy)]
enum MemberTarget {
    Stored(DrawingRow),
    Preview { identity: *mut Json, stamp: u64 },
}

/// Identifiers and change checks only. No borrowed plan row, native
/// inspector, or borrowed label survives a dialog message.
struct MemberEdit {
    mark: DrawingMark,
    target: MemberTarget,
    floor: DrawingRow,
    parent: Option<DrawingRow>,
    keep: bool,
    automatic: bool,
    initial: json::Owned,
    previous: RefCell<json::Owned>,
    busy: std::cell::Cell<bool>,
}

enum MemberDestination {
    Stored(i32),
    Preview(*mut Json, RetainMember),
}

struct MemberChange {
    record: MemberRecord,
    destination: MemberDestination,
    parent: *const Json,
    group: i32,
}

impl MemberEdit {
    fn begin(
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        preview: PlanRef<'_>,
        identity: *mut Json,
    ) -> Option<(Self, InspectorFields, json::Owned)> {
        let mark = DrawingMark::capture()?;
        if identity.is_null() || !mark.matches(drawing) {
            return None;
        }
        let live = identity == preview.as_ptr().cast_mut();
        let (target, item) = if live {
            (
                MemberTarget::Preview {
                    identity,
                    stamp: preview.stamp(0),
                },
                preview,
            )
        } else {
            let row = DrawingRow::capture(drawing, c"framingMembers", identity)?;
            (
                MemberTarget::Stored(row),
                drawing.field(c"framingMembers").resolve_child(identity),
            )
        };
        let mut member = FrameMember::read(drawing, item)?;
        member.follow(library, drawing);
        let group = member.geometry.group;
        let floor = DrawingRow::capture(drawing, c"levels", member.level.as_ptr().cast_mut())?;
        let parent = if member.parent.is_null() {
            None
        } else {
            Some(DrawingRow::capture(
                drawing,
                frame_collection(group)?,
                member.parent.as_ptr().cast_mut(),
            )?)
        };
        let keep = retained_frame(drawing, group, member.parent);
        let automatic = automatic_frame(drawing, group);
        let mut draft = json::Owned::empty_object();
        let fields = member_fields(draft.edit(), library, &member, keep, automatic, live);
        let edit = Self {
            mark,
            target,
            floor,
            parent,
            keep,
            automatic,
            initial: draft.view().duplicate()?,
            previous: RefCell::new(draft.view().duplicate()?),
            busy: std::cell::Cell::new(false),
        };
        Some((edit, fields, draft))
    }

    fn resolve<'a>(
        &self,
        library: PlanRef<'a>,
        drawing: PlanRef<'a>,
        preview: PlanRef<'a>,
    ) -> Option<(FrameMember<'a>, MemberDestination)> {
        let floor = drawing.field(c"levels").at(self.floor.locate(drawing)?);
        let (item, index) = match self.target {
            MemberTarget::Stored(row) => {
                let index = row.locate(drawing)?;
                (drawing.field(c"framingMembers").at(index), Some(index))
            }
            MemberTarget::Preview { identity, stamp } => {
                if identity != preview.as_ptr().cast_mut() || stamp != preview.stamp(0) {
                    return None;
                }
                (preview, None)
            }
        };
        let mut member = FrameMember::read(drawing, item)?;
        if !member.level.same_node(floor) {
            return None;
        }
        let destination = match index {
            Some(i) => MemberDestination::Stored(i),
            None => {
                MemberDestination::Preview(item.as_ptr().cast_mut(), RetainMember::new(&member))
            }
        };
        member.follow(library, drawing);
        let group = member.geometry.group;
        let parent = match self.parent {
            Some(row) => drawing
                .field(frame_collection(group)?)
                .at(row.locate(drawing)?),
            None => PlanRef::empty(),
        };
        if !member.parent.same_node(parent)
            || self.keep != retained_frame(drawing, group, parent)
            || self.automatic != automatic_frame(drawing, group)
        {
            return None;
        }
        Some((member, destination))
    }

    /// # Safety
    /// The editor owns the live drawing, library and optional preview.
    /// No window calls occur until all three borrows have ended.
    unsafe fn evaluate(&self, draft: PlanEdit<'_>) -> Result<MemberChange, MemberFailure> {
        if !self.mark.current() {
            return Err(MemberFailure::Stale);
        }
        let (drawing, library, preview) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().preview_member.get()),
            )
        };
        let (member, destination) = self
            .resolve(library, drawing, preview)
            .ok_or(MemberFailure::Stale)?;
        let record = member_values(
            library,
            drawing,
            &member,
            draft,
            self.previous.borrow().view(),
        )
        .ok_or(MemberFailure::Invalid)?;
        Ok(MemberChange {
            record,
            destination,
            parent: member.parent.as_ptr(),
            group: member.geometry.group,
        })
    }
}

enum MemberFailure {
    Invalid,
    Stale,
}

impl MemberChange {
    /// # Safety
    /// Apply immediately after successful evaluation, without dispatching
    /// messages or changing the editor selection in between.
    unsafe fn apply(self, state: &MemberEdit, draft: PlanRef<'_>) -> bool {
        let retain = draft.flag(c"_retainAssembly");
        if state.keep && !retain && state.automatic {
            // SAFETY: clear the selection before releasing its frame rows.
            unsafe {
                select_one(null_mut());
            }
            return unsafe {
                retain_assembly(
                    &mut PlanEdit::from_raw(plan()),
                    self.group,
                    self.parent,
                    false,
                )
            };
        }
        let index = match self.destination {
            MemberDestination::Preview(preview, key) => {
                let Some(index) = (unsafe { retain_preview(preview, &key) }) else {
                    return false;
                };
                index
            }
            MemberDestination::Stored(index) => {
                if !self.parent.is_null()
                    && state.keep != retain
                    && !set_retained(
                        &mut unsafe { PlanEdit::from_raw(plan()) },
                        self.group,
                        self.parent,
                        retain,
                    )
                {
                    return false;
                }
                index
            }
        };
        // SAFETY: no drawing views remain. A preview can be a secondary
        // selection, so use the returned row, never the primary selection.
        let mut row = unsafe { PlanEdit::from_raw(plan()) }
            .into_field(c"framingMembers")
            .into_at(index);
        if row.view().is_null() {
            return false;
        }
        if self.parent.is_null() {
            let follow = draft.text(c"follow");
            if follow.is_empty() {
                row.unset(c"follow");
            } else {
                row.set_text(c"follow", follow);
            }
        }
        self.record.update(row);
        true
    }
}

/// # Safety
/// Called by a registered inspector on its editor thread. The arguments
/// are checked as identities before accessing the private draft.
unsafe extern "C" fn member_edited(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<MemberEdit>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    if state.busy.get() || !state.mark.current() {
        return;
    }
    let _busy = TemporaryCell::new(&state.busy, true);
    let Some(mut draft) = ui.draft(state.initial.view()) else {
        return;
    };
    // SAFETY: re-read the live drawing for this synchronous calculation.
    match unsafe { state.evaluate(draft.edit()) } {
        Err(MemberFailure::Stale) => {
            ui.validation(None);
            return;
        }
        Err(MemberFailure::Invalid) => {
            ui.validation(Some(wide_str!("The member must have a positive length and a horizontal span of at least one inch.")));
            return;
        }
        Ok(_) => ui.validation(None),
    }
    for key in [
        c"width", c"depth", c"_length", c"bx", c"bz", c"ay", c"by", c"follow", c"plumb",
    ] {
        if !ui.active() || !state.mark.current() {
            return;
        }
        ui.sync(state.initial.view(), draft.view(), key);
    }
    state.previous.replace(draft);
}

/// # Safety
/// The editor owns its active drawing, catalog and temporary preview.
/// The target is compared by identity only, then resolved again after
/// Windows returns control to the editor.
#[no_mangle]
pub unsafe extern "C" fn frame_specification(o: *mut Json) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    let (state, mut fields, mut draft) = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        if drawing.field(c"framingLines").child_index(o).is_some() {
            return unsafe { line_specification(o) };
        }
        let (library, preview) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().preview_member.get()),
            )
        };
        let Some(values) = MemberEdit::begin(library, drawing, preview, o) else {
            return false;
        };
        values
    };
    let state = Rc::new(state);
    let Some(context) = InspectorContext::register(state.clone()) else {
        return true;
    };
    let options = Inspector {
        context: context.token(),
        on_edit: Some(member_edited),
        ..Inspector::default()
    };
    // SAFETY: the registration and the owned field table outlive dispatch.
    if !unsafe {
        fields.edit_using(
            wide_str!("Framing Member Specification"),
            &mut draft,
            options,
        )
    } {
        return true;
    }
    std::mem::drop(context);
    // SAFETY: evaluation revalidates both the drawing and the original
    // source. The detached record is applied before the next UI call.
    let ok = match unsafe { state.evaluate(draft.edit()) } {
        Err(MemberFailure::Stale) => return true,
        Err(MemberFailure::Invalid) => false,
        Ok(change) if draft.view().stamp(0) != state.initial.view().stamp(0) => unsafe {
            change.apply(&state, draft.view())
        },
        Ok(_) if visiting_specs() => true,
        Ok(_) => return true,
    };
    unsafe { changed(ok) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_vec_sorts_by_x_then_y() {
        let mut pts = [v(1.0, 2.0), v(0.0, 5.0), v(1.0, -1.0), v(-0.0, 1.0)];
        pts.sort_unstable_by(compare_vec);
        let got: Vec<(f64, f64)> = pts.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(got, vec![(-0.0, 1.0), (0.0, 5.0), (1.0, -1.0), (1.0, 2.0)]);
    }

    #[test]
    fn find_target_searches_sorted_parents() {
        let nodes = [Json::default(), Json::default(), Json::default()];
        let mut items: Vec<_> = nodes
            .iter()
            .enumerate()
            .rev()
            .map(|(i, node)| FrameTarget {
                parent: node,
                mask: 1 << i,
                ..FrameTarget::default()
            })
            .collect();
        items.push(FrameTarget {
            parent: &nodes[1],
            mask: 8,
            ..FrameTarget::default()
        });
        combine_targets(&mut items);
        assert_eq!(items.len(), 3);
        let i = target_index(&items, &nodes[1]).unwrap();
        assert_eq!(items[i].mask, 10);
        assert_eq!(target_index(&items, null_mut()), None);
        assert_eq!(target_index(&items, &Json::default()), None);
        assert_eq!(target_index(&[], &nodes[0]), None);
    }
}

#[test]
fn stored_member_owns_labels_and_projection_after_the_source_changes() {
    let plan =
        json::Owned::from_bytes(br#"{"levels":[{"id":"L"},{"id":"L2"}],"walls":[{"id":"w:2"}]}"#)
            .unwrap();
    let mut item=json::Owned::from_bytes(br#"{"levelId":"L","planLevelId":"L2","owner":"wall:w:2","group":"wall",
        "role":"header","chord":"top","truss":{"label":"From truss","span":48},"g":[1,2,3,45,2,3,null,null]}"#).unwrap();
    let member = FrameMember::read(plan.view(), item.view()).unwrap();
    assert_eq!(member.parent.id(), c"w:2");
    assert_eq!(member.level.id(), c"L2");
    assert_eq!(member.size, c"2x4");
    let native = member.native();
    assert_eq!((native.width, native.depth), (1.5, 3.5));
    assert_eq!(TimberOutline::project(&native).points().len(), 4);
    let record = member.move_end(false, v(51.5558, 3.)).unwrap();
    item.edit().set_text(c"chord", c"changed");
    item.edit().unset(c"truss");
    record.update(item.edit());
    let row = item.view();
    assert_eq!(row.text(c"role"), c"header");
    assert_eq!(row.text(c"label"), c"From truss");
    assert_eq!(row.field(c"truss").num(c"span"), 48.);
    assert_eq!(row.text(c"chord"), c"top");
    assert_eq!(row.field(c"g").count(), 11);
    assert_eq!(member_ends(row).unwrap().1.x, 51.556);
    assert_eq!(frame_category(c"floor:storey"), FRAME_FLOOR);
    assert_eq!(frame_category(c"floors"), FRAME_OTHER);
    assert!(frame_parent(plan.view(), c"wall:").is_null());
}

#[test]
fn member_updates_skip_short_geometry_and_non_numeric_coordinates() {
    let mut member = json::Owned::from_bytes(br#"{"role":"joist","g":[1,2,3]}"#).unwrap();
    let before = member.view().stamp(42);
    set_member_ends(member.edit(), v(1., 1.), v(3., 3.));
    assert_eq!(member.view().stamp(42), before);
    assert!(member_ends(member.view()).is_none());
    let mut member =
        json::Owned::from_bytes(br#"{"role":"stud","g":[1,2,"bad",10,20,30,1,2]}"#).unwrap();
    set_member_ends(member.edit(), v(3.0041, 7.), v(8., -4.3216));
    let g = member.view().field(c"g");
    assert_eq!(g.at(0).scalar_number(), 3.004);
    assert_eq!(g.at(2).as_text(), c"bad");
    assert_eq!(g.at(4).scalar_number(), 20.);
    assert_eq!(g.at(5).scalar_number(), -4.322);
}

#[test]
fn wall_transfer_uses_the_center_of_each_stored_member() {
    let a = json::Owned::from_bytes(br#"{"id":"a","a":{"x":0},"b":{"x":10},"retainFraming":true}"#)
        .unwrap();
    let b = json::Owned::from_bytes(br#"{"id":"b"}"#).unwrap();
    let mut members = json::Owned::from_bytes(
        br#"[
      {"owner":"wall:a","role":"stud","g":[9,0,0,11,0,0,1,1]},
      {"owner":"wall:a","role":"stud","g":[10,0,0,12,0,0,1,1]},
      {"owner":"wall:x","role":"stud","g":[11,0,0,13,0,0,1,1]}]"#,
    )
    .unwrap();
    let transfer = WallTransfer::read(a.view(), b.view(), true).unwrap();
    assert!(transfer.retain);
    transfer.apply(members.edit());
    assert_eq!(members.view().at(0).text(c"owner"), c"wall:a");
    assert_eq!(members.view().at(1).text(c"owner"), c"wall:b");
    assert_eq!(members.view().at(2).text(c"owner"), c"wall:x");
}

#[test]
fn frame_outline_limits_release_filtered_regions_and_keep_the_generation_budget() {
    let mut draft = FrameDraft::default();
    let mut corners = [v(3., 4.); 2048];
    for _ in 0..32 {
        draft.note_points(FrameNote::default(), &corners);
    }
    corners[0] = v(5., 9.);
    draft.note_points(FrameNote::default(), &corners[..3]);
    assert_eq!(draft.note_points, MAX_NOTE_POINTS);
    assert_eq!(draft.notes[0].outline[0].x, 3.);
    assert!(draft.notes[32].outline.is_empty());
    draft.notes.truncate(1);
    draft.note_points(FrameNote::default(), &corners[..3]);
    assert!(draft.notes[1].outline.is_empty());
    assert!(!draft.limited);
    draft.prior_notes = MAX_NOTES as usize - 2;
    draft.note_points(FrameNote::default(), &[]);
    assert!(draft.limited);
    assert_eq!(draft.notes.len(), 2);
}

#[test]
fn framing_layers_and_member_roles_control_visibility() {
    let data=json::Owned::from_bytes(br#"{"objectLayers":{"framingLines:t":"user:x"},"framingLines":[{"id":"t"}],"userLayers":[{"id":"x","visible":true,"visible3d":false}]}"#).unwrap();
    let plan = data.view();
    let line = plan.field(c"framingLines").at(0);
    assert!(member_visible(plan, line, true));
    assert!(!member_visible(plan, line, false));
    assert!(!member_visible(plan, PlanRef::empty(), true));
    assert!(member_visible(plan, PlanRef::empty(), false));
    assert!(!shown_on_plan(line, FRAME_ROOF, c"rafter", c"bottom"));
    assert!(shown_on_plan(line, FRAME_WALL, c"king", c""));
    assert!(!shown_on_plan(line, FRAME_WALL, c"top-plate", c""));
}

#[test]
fn framing_selection_resolves_live_rooms_and_rejects_unknown_addresses() {
    let plan=json::Owned::from_bytes(br#"{"levels":[{"id":"L:1"}],"framingMembers":[{"owner":"floor:L:1"}],"settings":{"framingAuto":{"ceiling":false}}}"#).unwrap();
    let rooms = json::Owned::from_bytes(br#"[{"levelId":"L:1"}]"#).unwrap();
    let plan = plan.view();
    let rooms = rooms.view();
    let target = |identity, cmd| assembly_target(plan, rooms, PlanRef::empty(), identity, cmd);
    assert!(target(std::ptr::dangling_mut(), FRAME_SELECTED).is_none());
    let room = rooms.at(0).as_ptr().cast_mut();
    let member = plan.field(c"framingMembers").at(0).as_ptr().cast_mut();
    assert!(target(room, FRAME_PARENT).is_none());
    let items = vec![
        target(room, FRAME_SELECTED).unwrap(),
        target(member, FRAME_SELECTED).unwrap(),
    ];
    let edited = AssemblyEdit::prepare(plan, FRAME_SELECTED, items.clone());
    assert_eq!(edited.items.len(), 1);
    assert_eq!(edited.build, FRAME_CEILING as u32);
    let keep = AssemblyEdit::prepare(plan, FRAME_KEEP, items);
    assert_eq!(keep.items[0].have, FRAME_FLOOR as u32);
    assert_eq!(keep.build, FRAME_CEILING as u32);
    assert_eq!(keep.retention.len(), 2);
}

#[test]
fn framing_cleanup_keeps_manual_members_and_unrelated_bindings() {
    let mut plan=json::Owned::from_bytes(br#"{
      "levels":[{"id":"L:1"}],"settings":{"studSpacing":0,"bottomPlates":1.7},
      "framingLines":[{"id":"l","levelId":"L:1","a":{},"b":{}},{"id":"del","levelId":"lost","a":{},"b":{}}],
      "framingMembers":[
        {"id":"m","levelId":"L:1","role":"stud","g":[0,0,0,1,0,0,1,1]},
        {"id":"o","levelId":"L:1","role":"stud","owner":"wall:missing","g":[0,0,0,1,0,0,1,1]}],
      "framingRetained":["ceiling:L:1","wall:gone"],
      "materials":{"m:wood":"a","o:wood":"b","del:wood":"b"},
      "objectLayers":{"framingMembers:m":"a","framingMembers:o":"b","framingLines:del":"b"}
    }"#).unwrap();
    normalize_assemblies(plan.edit(), true);
    let view = plan.view();
    assert_eq!(view.field(c"framingLines").count(), 1);
    assert_eq!(view.field(c"framingMembers").at(0).id(), c"m");
    assert_eq!(view.field(c"framingMembers").count(), 1);
    assert_eq!(view.field(c"framingRetained").count(), 1);
    assert_eq!(
        view.field(c"framingRetained").at(0).as_text(),
        c"ceiling:L:1"
    );
    assert_eq!(view.field(c"materials").count(), 1);
    assert_eq!(view.field(c"objectLayers").count(), 1);
    assert_eq!(view.settings().num(c"bottomPlates"), 2.);
    assert_eq!(view.settings().num(c"studSpacing"), 8.);
    let stamp = view.stamp(41);
    assert!(!set_retained(
        &mut plan.edit(),
        FRAME_WALL,
        std::ptr::dangling(),
        true
    ));
    assert_eq!(plan.view().stamp(41), stamp);
}

#[test]
fn past_framing_overview_does_not_hide_reenabled_layers() {
    let mut plan=json::Owned::from_bytes(br#"{"framingOverview":{"layers":{"walls":true,"roof":false,"old":null},"framing":false},"layers3d":{"walls":false,"roof":true,"old":false,"framing":true}}"#).unwrap();
    assert!(restore_overview(plan.edit(), true));
    let layers = plan.view().field(c"layers3d");
    assert!(layers.flag(c"walls"));
    assert!(layers.flag(c"roof"));
    assert!(layers.field(c"old").is_null());
    assert!(!layers.flag(c"framing"));
    assert!(!restore_overview(plan.edit(), false));
}

#[test]
fn custom_joists_and_automatic_stock_follow_the_original_thresholds() {
    let mut home=json::Owned::from_bytes(br#"{"levels":[{"id":"L1","floorThickness":12}],"settings":{"ceilingJoistSize":"2x8","joistSize":"2x4"}}"#).unwrap();
    let l = home.view().field(c"levels").at(0);
    assert_eq!(STOCK_NAMES[automatic_joist(l)], c"I-11.875");
    assert_eq!(STOCK_NAMES[joist_index(home.view(), l, true)], c"2x8");
    assert_eq!(STOCK_NAMES[joist_index(home.view(), l, false)], c"2x4");
    let mut floor = home.edit().into_field(c"levels").into_at(0);
    floor.set_number(c"floorThickness", 10.);
    floor
        .ensure_object(c"framing")
        .set_text(c"floorSize", c"auto");
    let l = home.view().field(c"levels").at(0);
    assert_eq!(STOCK_NAMES[joist_index(home.view(), l, false)], c"2x10");
}

#[test]
fn floor_framing_draft_owns_its_input_and_only_keeps_explicit_overrides() {
    let dialog = {
        let home=json::Owned::from_bytes(br#"{"levels":[{"id":"L1","name":"First","framing":{"floorSize":"2x10","ceilingSize":"2x8","floorSpacing":20,"ceilingSpacing":18,"floorBear":"lap","rims":true,"blocking":false,"reset":false}}],"settings":{"joistSize":"2x10","joistSpacing":20}}"#).unwrap();
        let l = home.view().field(c"levels").at(0);
        FloorSettings::new(home.view(), l, home.view().settings(), l.field(c"framing"))
    };
    let result = dialog.finish();
    let data = result.view();
    assert_eq!(data.count(), 3);
    assert_eq!(data.text(c"ceilingSize"), c"2x8");
    assert_eq!(data.num(c"ceilingSpacing"), 18.);
    assert!(!data.option(c"blocking", true));
}

#[test]
fn once_builds_ignore_automatic_floors_and_retained_assemblies() {
    let mut home=json::Owned::from_bytes(br#"{"levels":[{"id":"L1"}],"framingMembers":[{"owner":"floor:L1"}],"settings":{"framingAuto":{"floor":false}}}"#).unwrap();
    let mut once = json::Owned::from_bytes(br#"{"floor":true,"floorLevel":"L2"}"#).unwrap();
    assert!(!built_on_request(home.view(), once.view()));
    once.edit().set_text(c"floorLevel", c"all");
    assert!(built_on_request(home.view(), once.view()));
    home.edit().set_strings(c"framingRetained", [c"floor:L1"]);
    assert!(!built_on_request(home.view(), once.view()));
    home.edit().unset(c"framingRetained");
    home.edit().field(c"settings").unset(c"framingAuto");
    assert!(!built_on_request(home.view(), once.view()));
}

#[test]
fn framing_reference_keeps_both_endpoints_at_the_same_location() {
    let mut home=json::Owned::from_bytes(br#"{"levels":[{"id":"L1"}],"framingLines":[{"kind":"reference-marker","a":{"x":3,"y":5},"b":{"x":3,"y":5}}]}"#).unwrap();
    let defaults = JoistDefaults::read(home.view(), 0);
    let line = home.view().field(c"framingLines").at(0);
    let mut draft = line.duplicate().unwrap();
    draft.edit().set_point(c"a", v(45., -37.));
    frame_line_values(draft.edit(), line, defaults);
    assert_eq!(length(draft.view().direction()), 0.);
    assert_eq!(draft.view().point(c"b").y, -37.);
    assert_eq!(line.point(c"a").x, 3.);
    apply_frame_line(home.edit().into_field(c"framingLines").into_at(0), draft);
    assert_eq!(home.view().field(c"framingLines").at(0).point(c"b").x, 45.);
}

#[test]
fn line_edits_preserve_direction_and_inherit_the_floor_above() {
    let mut home=json::Owned::from_bytes(br#"{"levels":[{"id":"A"},{"id":"B","framing":{"floorSpacing":20,"floorSize":"2x12"}}],"framingLines":[{"kind":"joist-direction","a":{"x":-2,"y":5},"b":{"x":1,"y":9}}]}"#).unwrap();
    let defaults = JoistDefaults::read(home.view(), 0);
    let line = home.view().field(c"framingLines").at(0);
    let mut draft = line.duplicate().unwrap();
    let _fields = line_fields(draft.edit(), defaults);
    assert_eq!(draft.view().num(c"_length"), 5.);
    assert_eq!(defaults.label(draft.view()).as_c_str(), c"2x12 @ 20\" O.C.");
    let previous = draft.view().duplicate().unwrap();
    draft.edit().set_number(c"_length", 10.);
    draft.edit().set_number(c"spacing", 14.);
    frame_line_values(draft.edit(), previous.view(), defaults);
    assert!(dist(draft.view().point(c"b"), v(4., 13.)) < 1e-10);
    assert!(draft.view().flag(c"_custom"));
    let previous = draft.view().duplicate().unwrap();
    draft.edit().set_flag(c"_custom", false);
    draft.edit().set_point(c"b", v(-2., -10.));
    frame_line_values(draft.edit(), previous.view(), defaults);
    assert_eq!(draft.view().num(c"_length"), 15.);
    assert!((draft.view().num(c"_angle") - std::f64::consts::FRAC_PI_2).abs() < 1e-10);
    assert_eq!(draft.view().num(c"spacing"), 20.);
    apply_frame_line(home.edit().into_field(c"framingLines").into_at(0), draft);
    let saved = home.view().field(c"framingLines").at(0);
    for key in [c"_angle", c"_length", c"_custom", c"spacing"] {
        assert!(saved.field(key).is_null());
    }
}

#[test]
fn rafter_and_edge_boards_stay_inside_the_ordered_stock_table() {
    for (index, name) in STOCK_NAMES.iter().enumerate() {
        let stock = FramingStock::named(name);
        assert_eq!(stock.name(), *name);
        assert_eq!(FramingStock::for_depth(stock.depth()), stock);
        let edge = stock.edge_board(false, 1.);
        assert_eq!(edge.name(), STOCK_NAMES[(index + 1).min(5)]);
        assert_eq!(stock.edge_board(true, 100.).name(), c"2x12");
    }
    assert_eq!(FramingStock::for_depth(4.5).name(), c"2x4");
    assert_eq!(FramingStock::for_depth(11.92).name(), c"I-11.875");
    assert_eq!(FramingStock::for_depth(11.94).name(), c"2x12");
    assert_eq!(FramingStock::rafter(0., 0., 1.).name(), c"2x8");
    assert_eq!(FramingStock::rafter(0., 4., 1.).name(), c"2x6");
    assert_eq!(FramingStock::rafter(0., 8.25, 1.).name(), c"2x8");
    assert_eq!(FramingStock::rafter(0., 8.25, 1.01).name(), c"2x6");
    assert_eq!(FramingStock::rafter(14., 3., 1.).name(), c"I-14");
}

#[test]
fn automatic_and_unrecognized_stock_are_distinct() {
    let home = json::Owned::from_bytes(br#"{"s":"auto","t":"bad","u":"2x12"}"#).unwrap();
    for (key, name) in [
        (c"s", c"2x6"),
        (c"t", c"2x4"),
        (c"u", c"2x12"),
        (c"missing", c"2x6"),
    ] {
        assert_eq!(
            FramingStock::specified(home.view(), key, c"2x6").name(),
            name
        );
    }
}

#[test]
fn framing_reference_updates_only_the_marker_on_its_floor() {
    let mut model=json::Owned::from_bytes(br#"{"levels":[{"id":"a"},{"id":"b"}],"activeLayerSet":"one","layerSets":[{"id":"one","overrides":{}},{"id":"two","overrides":{}}]}"#).unwrap();
    for (i, x) in [(0, 2.), (1, 3.), (0, 4.)] {
        assert!(add_framing(
            model.edit(),
            PlanRef::empty(),
            i,
            FRAME_REF,
            v(x, 1.),
            v(x, 1.)
        ));
    }
    let rows = model.view().field(c"framingLines");
    assert_eq!(rows.count(), 2);
    assert_eq!(rows.at(0).point(c"a").x, 4.);
    assert_eq!(rows.at(1).point(c"a").x, 3.);
    let layers = view_layers(model.view(), false);
    assert!(layers.flag(c"framing-lines"));
    assert!(!layers.flag(c"framing"));
    let before = model.view().stamp(0);
    assert!(!add_framing(
        model.edit(),
        PlanRef::empty(),
        1,
        FRAME_BEAM,
        v(12., 8.),
        v(52., 30.)
    ));
    assert_eq!(before, model.view().stamp(0));
    assert!(add_framing(
        model.edit(),
        PlanRef::empty(),
        1,
        FRAME_GENERAL,
        v(12., 8.),
        v(52., 30.)
    ));
    assert!(view_layers(model.view(), false).flag(c"framing"));
    assert_eq!(
        model
            .view()
            .field(c"layerSets")
            .at(1)
            .field(c"overrides")
            .count(),
        0
    );
}

#[test]
fn member_dimensions_match_stock_until_explicitly_overridden() {
    let plan = json::Owned::from_bytes(br#"{"levels":[{"id":"L","elevation":10}]}"#).unwrap();
    let row = json::Owned::from_bytes(
        br#"{"levelId":"L","role":"rafter","size":"2x4","g":[1,2,3,45,2,3,1.5,3.5]}"#,
    )
    .unwrap();
    let member = FrameMember::read(plan.view(), row.view()).unwrap();
    let mut draft = json::Owned::empty_object();
    member_fields(draft.edit(), PlanRef::empty(), &member, false, false, false);
    let prev = draft.view().duplicate().unwrap();
    let apply = |d: &mut json::Owned| {
        member_values(
            PlanRef::empty(),
            plan.view(),
            &member,
            d.edit(),
            prev.view(),
        )
    };
    draft.edit().set_text(c"size", c"2x10");
    draft.edit().set_text(c"role", c"roof-beam");
    draft.edit().set_number(c"plies", 3.);
    let result = apply(&mut draft).unwrap();
    assert_eq!(&result.values[6..8], &[4.5, 9.25]);
    draft.edit().set_number(c"width", 7.);
    draft.edit().set_number(c"_length", 50.);
    let result = apply(&mut draft).unwrap();
    assert_eq!(result.values[6], 7.);
    assert_eq!(result.values[3], 51.);
    for bad in [0., -1.] {
        draft.edit().set_number(c"width", bad);
        assert!(apply(&mut draft).is_none());
    }
    draft.edit().set_number(c"width", 1.5);
    draft.edit().set_number(c"_length", 0.4);
    assert!(apply(&mut draft).is_none());
}

#[test]
fn member_edit_rechecks_related_rows_before_applying() {
    with_test_editor(|| {
        let mut drawing = json::Owned::from_bytes(br#"{
            "levels":[{"id":"L"}], "walls":[{"id":"w"}],
            "framingMembers":[{"id":"m","levelId":"L","owner":"wall:w","group":"wall","role":"stud","g":[0,96,0,0,0,0,1.5,3.5]}]}"#).unwrap();
        let doc = Document {
            plan: drawing.as_mut_ptr(),
            ..app().doc.get()
        };
        let editor = app();
        let _restore = TemporaryCell::new(&editor.doc, doc);
        let id = drawing
            .view()
            .field(c"framingMembers")
            .at(0)
            .as_ptr()
            .cast_mut();
        for collection in [c"levels", c"walls", c"framingMembers"] {
            let edit = MemberEdit::begin(PlanRef::empty(), drawing.view(), PlanRef::empty(), id)
                .unwrap()
                .0;
            assert!(edit
                .resolve(PlanRef::empty(), drawing.view(), PlanRef::empty())
                .is_some());
            drawing
                .edit()
                .field(collection)
                .at(0)
                .set_text(c"name", c"updated");
            assert!(edit
                .resolve(PlanRef::empty(), drawing.view(), PlanRef::empty())
                .is_none());
        }
    });
}

#[test]
fn stale_member_does_not_retain_other_boards() {
    let mut drawing = json::Owned::from_bytes(br#"{
        "levels":[{"id":"L"}], "walls":[{"id":"w"}],
        "framingMembers":[{"id":"m","levelId":"L","owner":"wall:w","group":"wall","role":"stud","g":[0,96,0,0,0,0,1.5,3.5]}]}"#).unwrap();
    let item = drawing.view().field(c"framingMembers").at(0);
    let mut request = RetainMember::new(&FrameMember::read(drawing.view(), item).unwrap());
    request.a.y = 100.;
    let stamp = drawing.view().stamp(0);
    // SAFETY: this private plan already holds the assembly and needs no scene.
    assert!(unsafe { request.resolve(&mut drawing.edit()) }.is_none());
    assert_eq!(drawing.view().stamp(0), stamp);
}

#[test]
fn member_inspector_ignores_an_unregistered_context() {
    // SAFETY: a closed inspector's token is compared by value only.
    unsafe {
        member_edited(
            null_mut(),
            std::ptr::dangling_mut(),
            std::ptr::dangling_mut(),
        )
    }
}
