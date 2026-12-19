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

fn stock_named(name: &CStr) -> &'static Lumber {
    &sizes[stock_index(name).unwrap_or(1)]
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
    std::ptr::from_ref(stock_named(name)).cast_mut()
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
    let mut best: i32 = 0;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Lumber; 10]>() / size_of::<Lumber>()) as i32)) {
            {
                if (fabs(sizes[i as usize].depth - depth) < 0.06f64) {
                    return std::ptr::from_ref(&sizes[i as usize]).cast_mut();
                }
                if (i < 6
                    && fabs(sizes[i as usize].depth - depth)
                        < fabs(sizes[best as usize].depth - depth))
                {
                    best = i;
                }
            }
            i += 1;
        }
    }
    return std::ptr::from_ref(&sizes[best as usize]).cast_mut();
}

unsafe fn automatic_joist(level: *mut Json) -> *mut Lumber {
    let depth: f64 = number(level, c"floorThickness".as_ptr().cast_mut(), 12.0f64);
    {
        let mut i: i32 = (((size_of::<[Lumber; 10]>() / size_of::<Lumber>()) as i32) - 1);
        while i >= 7 {
            if (sizes[i as usize].depth <= depth + 1e-06f64) {
                return std::ptr::from_ref(&sizes[i as usize]).cast_mut();
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 5;
        while i >= 0 {
            if (sizes[i as usize].depth <= (depth - 0.75f64) + 1e-06f64) {
                return std::ptr::from_ref(&sizes[i as usize]).cast_mut();
            }
            i -= 1;
        }
    }
    return lumber(c"2x4".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn joist_stock(p: *mut Json, level: *mut Json, ceiling: bool) -> *mut Lumber {
    let cfg: *mut Json = get(level, c"framing".as_ptr().cast_mut());
    let mut size: *mut i8 = text(
        cfg,
        if (ceiling as i32) != 0 {
            c"ceilingSize".as_ptr().cast_mut()
        } else {
            c"floorSize".as_ptr().cast_mut()
        },
    );
    if (*size) == 0 {
        size = text(
            settings(p),
            if (ceiling as i32) != 0 {
                c"ceilingJoistSize".as_ptr().cast_mut()
            } else {
                c"joistSize".as_ptr().cast_mut()
            },
        );
    }
    if (*size as i32) != 0
        && !(strcmp(size, c"auto".as_ptr().cast_mut()) == 0)
        && strcmp((*lumber(size)).size, size) == 0
    {
        return lumber(size);
    }
    if ceiling {
        return lumber(c"2x6".as_ptr().cast_mut());
    }
    return automatic_joist(level);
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
    let table = PlanRef::from_raw(p).settings().field(c"headerTable");
    std::ptr::from_ref(&sizes[header_stock_index(table, width)]).cast_mut()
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

fn retained_frame(plan: PlanRef<'_>, group: i32, parent: PlanRef<'_>) -> bool {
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

unsafe fn live_member(p: *mut Json, group: i32, parent: *mut Json) -> bool {
    parent.is_null() || unsafe { frame_auto(p, group) && !frame_retained(p, group, parent) }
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
    fn read(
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

unsafe fn set_range(s: *mut Json, key: *mut i8, fallback: f64, lo: f64, hi: f64, integer: bool) {
    if get(s, key).is_null() {
        return;
    }
    let x: f64 = clamp(number(s, key, fallback), lo, hi);
    setnum(s, key, if (integer as i32) != 0 { round(x) } else { x });
}

unsafe fn ensure_framing_plan(p: *mut Json) {
    let sets: *mut Json = ensure(p, c"layerSets".as_ptr().cast_mut(), ARRAY);
    let mut set: *mut Json = find_id(sets, c"framing-plan".as_ptr().cast_mut());
    if set.is_null() {
        set = push(sets, node(OBJECT));
        setstr(
            set,
            c"id".as_ptr().cast_mut(),
            c"framing-plan".as_ptr().cast_mut(),
        );
        setstr(
            set,
            c"name".as_ptr().cast_mut(),
            c"Framing Plan".as_ptr().cast_mut(),
        );
        let layers: *mut Json = ensure(set, c"overrides".as_ptr().cast_mut(), OBJECT);
        setbool(layers, c"framing".as_ptr().cast_mut(), true);
        setbool(layers, c"framing-labels".as_ptr().cast_mut(), true);
        setbool(layers, c"rooms".as_ptr().cast_mut(), false);
        setbool(layers, c"room-labels".as_ptr().cast_mut(), false);
        setbool(layers, c"objects".as_ptr().cast_mut(), false);
    }
    let layers: *mut Json = ensure(set, c"overrides".as_ptr().cast_mut(), OBJECT);
    if get(layers, c"framing-lines".as_ptr().cast_mut()).is_null() {
        setbool(layers, c"framing-lines".as_ptr().cast_mut(), true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_frames(p: *mut Json, loading: bool) {
    let s: *mut Json = settings(p);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let lines: *mut Json = get(p, c"framingLines".as_ptr().cast_mut());
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    let mut held: *mut Json = get(p, c"framingRetained".as_ptr().cast_mut());
    if loading {
        ensure_framing_plan(p);
        set_range(
            s,
            c"studSpacing".as_ptr().cast_mut(),
            16.0f64,
            8.0f64,
            48.0f64,
            false,
        );
        set_range(
            s,
            c"joistSpacing".as_ptr().cast_mut(),
            16.0f64,
            8.0f64,
            48.0f64,
            false,
        );
        set_range(
            s,
            c"rafterSpacing".as_ptr().cast_mut(),
            24.0f64,
            8.0f64,
            48.0f64,
            false,
        );
        set_range(
            s,
            c"lookoutSpacing".as_ptr().cast_mut(),
            24.0f64,
            12.0f64,
            48.0f64,
            false,
        );
        set_range(
            s,
            c"topPlates".as_ptr().cast_mut(),
            2.0f64,
            1.0f64,
            3.0f64,
            true,
        );
        set_range(
            s,
            c"bottomPlates".as_ptr().cast_mut(),
            1.0f64,
            1.0f64,
            2.0f64,
            true,
        );
        set_range(
            s,
            c"headerPlies".as_ptr().cast_mut(),
            2.0f64,
            1.0f64,
            4.0f64,
            true,
        );
        set_range(
            s,
            c"roofBeamPlies".as_ptr().cast_mut(),
            2.0f64,
            1.0f64,
            4.0f64,
            true,
        );
        if !held.is_null() && (*held).kind != ARRAY {
            unset(p, c"framingRetained".as_ptr().cast_mut());
            held = null_mut::<Json>();
        }
    }
    {
        let mut i: i32 = count(lines) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(lines, i);
                if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                    || get(o, c"a".as_ptr().cast_mut()).is_null()
                    || get(o, c"b".as_ptr().cast_mut()).is_null()
                {
                    erase(p, o);
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(members) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(members, i);
                let mut m: Timber = Timber::default();
                if !read_timber(p, o, &raw mut m)
                    || ((*text(o, c"owner".as_ptr().cast_mut()) as i32) != 0 && m.parent.is_null())
                {
                    erase(p, o);
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(held) - 1;
        while i >= 0 {
            if parent_object(p, str(at(held, i))).is_null() {
                remove_at(held, i);
            }
            i -= 1;
        }
    }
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
    /// The build requirements apply. The optional level ID must be terminated.
    pub(crate) unsafe fn for_level(plan: PlanRef<'a>, level: *mut i8) -> Self {
        let name = (!level.is_null()).then(|| unsafe { CStr::from_ptr(level) });
        unsafe { Self::build(plan, FRAME_EVERY as u32, false, name) }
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
            for item in plan.field(c"framingMembers").children() {
                let Some(member) = FrameMember::read(plan, item) else {
                    continue;
                };
                let group = member.geometry.group;
                if mask & group as u32 == 0
                    || !member.parent.is_null() && live_in_plan(plan, group, member.parent)
                {
                    continue;
                }
                let mut m = member.native();
                if member.parent.is_null() {
                    // SAFETY: only the local copy is adjusted for the drawing.
                    unsafe { drawn_timber(p, &raw mut m, item.as_ptr().cast_mut()) }
                }
                f.add(m);
            }
            for l in levels.children() {
                if level.is_none_or(|wanted| wanted == l.id()) {
                    unsafe { generate_manual_frame(&mut f, p, l.as_ptr().cast_mut()) }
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

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct FrameTarget {
    pub parent: *mut Json,
    pub mask: u32,
    pub have: u32,
    pub build: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct FrameSelection {
    pub items: *mut FrameTarget,
    pub n: i32,
}
/// Orders targets by parent address, as the selection lookup expects.
fn target_key(t: &FrameTarget) -> usize {
    t.parent as usize
}

unsafe fn find_target(selection: *mut FrameSelection, parent: *mut Json) -> *mut FrameTarget {
    if selection.is_null() || parent.is_null() {
        return null_mut::<FrameTarget>();
    }
    let n = usize::try_from((*selection).n).unwrap_or(0);
    if n == 0 || (*selection).items.is_null() {
        return null_mut::<FrameTarget>();
    }
    // SAFETY: a selection owns `n` targets, sorted by `target_key` before
    // any lookup, and nothing else touches them during this call.
    let items = unsafe { core::slice::from_raw_parts_mut((*selection).items, n) };
    match items.binary_search_by_key(&(parent as usize), target_key) {
        Ok(i) => &raw mut items[i],
        Err(_) => null_mut::<FrameTarget>(),
    }
}

unsafe fn replace_member(
    p: *mut Json,
    group: i32,
    owner: *mut Json,
    mask: u32,
    parent: *mut Json,
    force: bool,
    selection: *mut FrameSelection,
) -> bool {
    if ((group as u32) & mask) == 0 || owner.is_null() || (!parent.is_null() && parent != owner) {
        return false;
    }
    if !selection.is_null() {
        let t: *mut FrameTarget = find_target(selection, owner);
        return !t.is_null() && ((*t).build & (group as u32)) != 0;
    }
    return (force as i32) != 0 || !frame_retained(p, group, owner);
}

// Stored members have no dependent geometry. Remove their bindings before
// compacting the array so large rebuilds need only one pass over the members.

unsafe fn discard_members(p: *mut Json, removed: *mut bool) {
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    if members.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < count(members) {
            if *removed.offset(i as isize) {
                clear_entity_bindings(p, at(members, i));
            }
            i += 1;
        }
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(members) {
            {
                let item: *mut Json = at(members, i);
                if *removed.offset(i as isize) {
                    drop(item);
                } else {
                    (*(*members).child.offset({
                        let old = n;
                        n += 1;
                        old
                    } as isize)) = item;
                }
            }
            i += 1;
        }
    }
    (*members).n = n;
}

unsafe fn store_targets(
    p: *mut Json,
    mask: u32,
    parent: *mut Json,
    force: bool,
    selection: *mut FrameSelection,
    built: *mut i32,
) -> bool {
    let mut f: HouseFrame = build_frame(p, mask, true, null_mut::<i8>());
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    let member_count: i32 = count(members);
    let remove: *mut bool = ((if member_count != 0 {
        resize(
            null_mut::<c_void>(),
            ((member_count as usize) * size_of::<bool>()),
        )
    } else {
        null_mut::<c_void>()
    }) as *mut bool);
    let mut fresh: i32 = 0;
    let mut keep: i32 = 0;
    {
        let mut j: i32 = 0;
        while j < f.n {
            {
                let m: Timber = *f.items.offset(j as isize);
                if replace_member(p, m.group, m.parent, mask, parent, force, selection) {
                    (*f.items.offset({
                        let old = fresh;
                        fresh += 1;
                        old
                    } as isize)) = m;
                }
            }
            j += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < member_count {
            {
                let key: *mut i8 = text(at(members, i), c"owner".as_ptr().cast_mut());
                let group: i32 = group_id(key);
                (*remove.offset(i as isize)) = ((group as u32) & mask) != 0
                    && (replace_member(
                        p,
                        group,
                        parent_object(p, key),
                        mask,
                        parent,
                        force,
                        selection,
                    ) as i32)
                        != 0;
                if !(*remove.offset(i as isize)) {
                    keep += 1;
                }
            }
            i += 1;
        }
    }
    let mut ok: bool = !f.limited && fresh + keep <= 24000;
    if ok {
        discard_members(p, remove);
        {
            let mut j: i32 = 0;
            while (j < fresh && (ok as i32) != 0) {
                ok = (write_timber(p, f.items.offset(j as isize), null_mut::<Json>())
                    != (null_mut::<c_void>() as *mut Json));
                j += 1;
            }
        }
    }
    if !built.is_null() {
        (*built) = if (ok as i32) != 0 { fresh } else { 0 };
    }
    free(remove as *mut c_void);
    free_frame(&raw mut f);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn store_frame(
    p: *mut Json,
    mask: u32,
    parent: *mut Json,
    force: bool,
) -> bool {
    return store_targets(
        p,
        mask,
        parent,
        force,
        null_mut::<FrameSelection>(),
        null_mut::<i32>(),
    );
}

unsafe fn remove_auto_copies(p: *mut Json, group: i32, parent: *mut Json) {
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    if count(members) == 0 {
        return;
    }
    let remove: *mut bool = (resize(
        null_mut::<c_void>(),
        ((count(members) as usize) * size_of::<bool>()),
    ) as *mut bool);
    {
        let mut j: i32 = 0;
        while j < count(members) {
            {
                let key: *mut i8 = text(at(members, j), c"owner".as_ptr().cast_mut());
                let obj: *mut Json = if group_id(key) == group {
                    parent_object(p, key)
                } else {
                    null_mut::<Json>()
                };
                (*remove.offset(j as isize)) = !obj.is_null()
                    && (parent.is_null() || parent == obj)
                    && !frame_retained(p, group, obj);
            }
            j += 1;
        }
    }
    discard_members(p, remove);
    free(remove as *mut c_void);
}

unsafe fn set_retained(p: *mut Json, group: i32, parent: *mut Json, retain: bool) -> bool {
    let key = owner_name(group, unsafe { PlanRef::from_raw(parent) });
    if group == FRAME_WALL {
        if retain {
            setbool(parent, c"retainFraming".as_ptr().cast_mut(), true);
        } else {
            unset(parent, c"retainFraming".as_ptr().cast_mut());
        }
    } else {
        let a: *mut Json = ensure(p, c"framingRetained".as_ptr().cast_mut(), ARRAY);
        if a.is_null() {
            return false;
        }
        {
            let mut i: i32 = count(a) - 1;
            while i >= 0 {
                if strcmp(str(at(a, i)), key.as_ptr().cast_mut()) == 0 {
                    remove_at(a, i);
                }
                i -= 1;
            }
        }
        if retain {
            push(a, string_value(key.as_ptr().cast_mut()));
        } else if count(a) == 0 {
            unset(p, c"framingRetained".as_ptr().cast_mut());
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn retain_frame(
    p: *mut Json,
    group: i32,
    parent: *mut Json,
    retain: bool,
) -> bool {
    if parent.is_null() || group == FRAME_OTHER {
        return false;
    }
    let key = owner_name(group, unsafe { PlanRef::from_raw(parent) });
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    let mut found: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(members) {
            if is(
                at(members, i),
                c"owner".as_ptr().cast_mut(),
                key.as_ptr().cast_mut(),
            ) {
                found = true;
                break 'cycle1;
            }
            i += 1;
        }
    }
    if (retain as i32) != 0 && !found && !store_frame(p, group as u32, parent, true) {
        return false;
    }
    if !set_retained(p, group, parent, retain) {
        return false;
    }
    if !retain && (frame_auto(p, group) as i32) != 0 {
        remove_auto_copies(p, group, parent);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn retain_timber(p: *mut Json, m: *mut Timber) -> *mut Json {
    if !(*m).source.is_null() {
        return (*m).source;
    }
    if (*m).parent.is_null() || !retain_frame(p, (*m).group, (*m).parent, true) {
        return null_mut::<Json>();
    }
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(members) {
            {
                let o: *mut Json = at(members, i);
                let mut t: Timber = Timber::default();
                if !is(o, c"role".as_ptr().cast_mut(), (*m).role)
                    || !read_timber(p, o, &raw mut t)
                    || t.parent != (*m).parent
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V3 = plus(t.a, times((*m).a, -1i32 as f64));
                let b: V3 = plus(t.b, times((*m).b, -1i32 as f64));
                if dot3(a, a) + dot3(b, b) < 1e-05f64 {
                    return o;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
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
    let u = plus(a.a, times(b.a, -1.));
    let v = plus(a.b, times(b.b, -1.));
    a.group == b.group && dot3(u, u) + dot3(v, v) < 1e-5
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

#[no_mangle]
pub unsafe extern "C" fn frame_overlay(enable: bool) {
    thread_local! { static PREVIOUS: std::cell::Cell<[i8;512]> = const { std::cell::Cell::new([0;512]) }; }
    let mut previous = PREVIOUS.get();
    let p: *mut Json = plan();
    if (enable as i32)
        == (is(
            p,
            c"activeLayerSet".as_ptr().cast_mut(),
            c"framing-plan".as_ptr().cast_mut(),
        ) as i32)
    {
        return;
    }
    if enable {
        ensure_framing_plan(p);
        snprintf(
            previous.as_mut_ptr(),
            size_of::<[i8; 512]>(),
            c"%s".as_ptr().cast_mut(),
            text(p, c"activeLayerSet".as_ptr().cast_mut()),
        );
        PREVIOUS.set(previous);
        setstr(
            p,
            c"activeLayerSet".as_ptr().cast_mut(),
            c"framing-plan".as_ptr().cast_mut(),
        );
    } else {
        let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
        let mut old: *mut Json = find_id(sets, previous.as_mut_ptr());
        {
            let mut i: i32 = 0;
            while i < count(sets) {
                if old.is_null()
                    && !is(
                        at(sets, i),
                        c"id".as_ptr().cast_mut(),
                        c"framing-plan".as_ptr().cast_mut(),
                    )
                {
                    old = at(sets, i);
                }
                i += 1;
            }
        }
        if !old.is_null() {
            setstr(p, c"activeLayerSet".as_ptr().cast_mut(), id(old));
        }
    }
}

unsafe fn show_framing_layer() {
    let over: *mut Json = visibility(plan(), false);
    setbool(over, c"framing".as_ptr().cast_mut(), true);
    setbool(over, c"framing-lines".as_ptr().cast_mut(), true);
}

#[no_mangle]
pub extern "C" fn frame_line_kind(cmd: i32) -> *mut i8 {
    'cases1: {
        match cmd {
            FRAME_BLOCK => {
                return c"blocking".as_ptr().cast_mut();
            }
            FRAME_BEARING => {
                return c"bearing-line".as_ptr().cast_mut();
            }
            FRAME_DIRECTION => {
                return c"joist-direction".as_ptr().cast_mut();
            }
            FRAME_TRUSS => {
                return c"roof-truss".as_ptr().cast_mut();
            }
            FRAME_FLOOR_TRUSS => {
                return c"floor-truss".as_ptr().cast_mut();
            }
            FRAME_GIRDER => {
                return c"girder-truss".as_ptr().cast_mut();
            }
            FRAME_REF => {
                return c"reference-marker".as_ptr().cast_mut();
            }
            _ => {
                return null_mut::<i8>();
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn framing_line_layer(line: *mut Json) -> *mut i8 {
    let line = PlanRef::from_raw(line);

    return if (line.is(c"kind", c"bearing-line") as i32) != 0
        || (line.is(c"kind", c"joist-direction") as i32) != 0
        || (line.is(c"kind", c"reference-marker") as i32) != 0
    {
        c"framing-lines".as_ptr().cast_mut()
    } else {
        c"framing".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn frame_draw(a: V, b: V) -> bool {
    let kind: i32 = app().variant.get();
    if kind < FRAME_JOIST || kind > FRAME_REF {
        return false;
    }
    if kind != FRAME_REF && dist(a, b) < 6.0f64 {
        return true;
    }
    let p: *mut Json = plan();
    let name: *mut i8 = frame_line_kind(kind);
    if !name.is_null() {
        let mut line: *mut Json = null_mut::<Json>();
        let lines: *mut Json = get(p, c"framingLines".as_ptr().cast_mut());
        if kind == FRAME_REF {
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(lines) {
                    if (is(at(lines, i), c"kind".as_ptr().cast_mut(), name) as i32) != 0
                        && (is(at(lines, i), c"levelId".as_ptr().cast_mut(), level_id()) as i32)
                            != 0
                    {
                        line = at(lines, i);
                        break 'cycle1;
                    }
                    i += 1;
                }
            }
        }
        if line.is_null() {
            line = create(p, c"framingLines".as_ptr().cast_mut(), level_id());
        }
        setstr(line, c"kind".as_ptr().cast_mut(), name);
        setpt(line, c"a".as_ptr().cast_mut(), a);
        setpt(line, c"b".as_ptr().cast_mut(), b);
        if kind == FRAME_GIRDER {
            setnum(line, c"plies".as_ptr().cast_mut(), 2.0f64);
        }
        setbool(
            visibility(p, false),
            c"framing-lines".as_ptr().cast_mut(),
            true,
        );
    } else if draw_member(p, floor_data(), kind, a, b).is_null() {
        notice(if kind == FRAME_BEAM || kind == FRAME_RAFTER {
            wide_ptr!("Draw the member within a roof plane.")
        } else {
            wide_ptr!("The plan cannot store another framing member.")
        });
        return true;
    }
    if kind != FRAME_REF && kind != FRAME_DIRECTION && kind != FRAME_BEARING {
        show_framing_layer();
    }
    changed(true);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn frame_click(pos: V) -> bool {
    return app().variant.get() == FRAME_REF && (frame_draw(pos, pos) as i32) != 0;
}

/* Turning off auto rebuild captures the current model for every owner.
Subsequent one-time builds may target just one floor or ceiling. */

#[no_mangle]
pub unsafe extern "C" fn configure_framing(
    p: *mut Json,
    changes: *mut Json,
    once: *mut Json,
) -> bool {
    let mut was: u32 = 0u32;
    let mut all: u32 = 0u32;
    {
        let mut group: i32 = 1;
        while group <= FRAME_ROOF {
            if frame_auto(p, group) {
                was |= group as u32;
            }
            group *= 2;
        }
    }
    if !changes.is_null() {
        merge_fields(settings(p), changes);
    }
    {
        let mut group: i32 = 1;
        'cycle2: while group <= FRAME_ROOF {
            {
                if frame_auto(p, group) {
                    if (was & (group as u32)) == 0 {
                        remove_auto_copies(p, group, null_mut::<Json>());
                    }
                    {
                        group *= 2;
                        continue 'cycle2;
                    }
                }
                let name: *mut i8 = frame_group(group);
                if (was & (group as u32)) != 0 {
                    all |= group as u32;
                    {
                        group *= 2;
                        continue 'cycle2;
                    }
                }
                if !flag(once, name) {
                    {
                        group *= 2;
                        continue 'cycle2;
                    }
                }
                let where_: *mut i8 = if group == FRAME_FLOOR {
                    text(once, c"floorLevel".as_ptr().cast_mut())
                } else {
                    (if group == FRAME_CEILING {
                        text(once, c"ceilingLevel".as_ptr().cast_mut())
                    } else {
                        c"".as_ptr().cast_mut()
                    })
                };
                if (*where_) == 0 || strcmp(where_, c"all".as_ptr().cast_mut()) == 0 {
                    all |= group as u32;
                } else {
                    let l: *mut Json = find_id(get(p, c"levels".as_ptr().cast_mut()), where_);
                    if l.is_null() || !store_frame(p, group as u32, l, false) {
                        return false;
                    }
                }
            }
            group *= 2;
        }
    }
    return (all == 0 || (store_frame(p, all, null_mut::<Json>(), false) as i32) != 0);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FrameEdit {
    pub levels: *mut Json,
    pub member_count: [i8; 96],
    pub stored: [i8; 112],
}
impl Default for FrameEdit {
    fn default() -> Self {
        Self {
            levels: null_mut(),
            member_count: [0; 96],
            stored: [0; 112],
        }
    }
}

unsafe extern "C" fn edit_framing(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let d: *mut FrameEdit = context as *mut FrameEdit;
    let s: *mut Json = settings(plan());
    let mut groups: [*mut i8; 4] = [
        c"wall".as_ptr().cast_mut(),
        c"floor".as_ptr().cast_mut(),
        c"ceiling".as_ptr().cast_mut(),
        c"roof".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let mut automatic: [i8; 64] = [0; 64];
                let mut once: [i8; 64] = [0; 64];
                let mut level: [i8; 64] = [0; 64];
                snprintf(
                    &raw mut automatic as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"framingAuto.%s".as_ptr().cast_mut(),
                    groups[i as usize],
                );
                snprintf(
                    &raw mut once as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"_once.%s".as_ptr().cast_mut(),
                    groups[i as usize],
                );
                snprintf(
                    &raw mut level as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"_once.%sLevel".as_ptr().cast_mut(),
                    groups[i as usize],
                );
                let enabled: bool = !option(
                    changes,
                    &raw mut automatic as *mut i8,
                    option(
                        get(s, c"framingAuto".as_ptr().cast_mut()),
                        groups[i as usize],
                        true,
                    ),
                );
                enable_inspector_field(h, &raw mut once as *mut i8, enabled);
                if i == 1 || i == 2 {
                    enable_inspector_field(
                        h,
                        &raw mut level as *mut i8,
                        (enabled as i32) != 0
                            && (flag(changes, &raw mut once as *mut i8) as i32) != 0,
                    );
                }
            }
            i += 1;
        }
    }
    enable_inspector_field(
        h,
        c"lookoutSpacing".as_ptr().cast_mut(),
        option(
            changes,
            c"lookouts".as_ptr().cast_mut(),
            option(s, c"lookouts".as_ptr().cast_mut(), true),
        ),
    );
    if flag(changes, c"_headers".as_ptr().cast_mut()) {
        let mut initial = get(changes, c"headerTable".as_ptr().cast_mut());
        if initial.is_null() {
            initial = get(s, c"headerTable".as_ptr().cast_mut());
        }
        if let Some(table) = header_table(h, initial) {
            PlanEdit::from_raw(changes).replace(c"headerTable", table);
        }
    }
    if flag(changes, c"_editLevel".as_ptr().cast_mut()) {
        let l: *mut Json = if !get(changes, c"_floor".as_ptr().cast_mut()).is_null() {
            find_id(
                get(plan(), c"levels".as_ptr().cast_mut()),
                text(changes, c"_floor".as_ptr().cast_mut()),
            )
        } else {
            floor_data()
        };
        if l.is_null() {
            return;
        }
        let prior: *mut Json = get((*d).levels, id(l));
        let temp: *mut Json = copy(s);
        {
            let mut i: i32 = 0;
            while i < count(changes) {
                {
                    let v0: *mut Json = at(changes, i);
                    if (*(*v0).key as i32) != 95 {
                        assign_property(temp, (*v0).key, copy(v0));
                    }
                }
                i += 1;
            }
        }
        let result: *mut Json = level_settings(
            h,
            l,
            temp,
            if !prior.is_null() {
                prior
            } else {
                get(l, c"framing".as_ptr().cast_mut())
            },
        );
        if !result.is_null() {
            put((*d).levels, id(l), result);
        }
        drop(temp);
    }
}

unsafe fn apply_level_framing(l: *mut Json, result: *mut Json) {
    if count(result) != 0 {
        put(l, c"framing".as_ptr().cast_mut(), copy(result));
    } else {
        unset(l, c"framing".as_ptr().cast_mut());
    }
}

unsafe fn framing_defaults() {
    let p: *mut Json = plan();
    let s: *mut Json = settings(p);
    let draft: *mut Json = copy(s);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let choices: *mut Json = node(ARRAY);
    let floors: *mut Json = node(ARRAY);
    let mut d: FrameEdit = FrameEdit {
        levels: node(OBJECT),
        ..Default::default()
    };
    setstr(
        list_row(choices, c"All floors".as_ptr().cast_mut(), null_mut::<i8>()),
        c"id".as_ptr().cast_mut(),
        c"all".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                setstr(
                    list_row(
                        choices,
                        text(l, c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(l),
                );
                setstr(
                    list_row(
                        floors,
                        text(l, c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(l),
                );
            }
            i += 1;
        }
    }
    setstr(draft, c"_floor".as_ptr().cast_mut(), level_id());
    if !visiting_specs() {
        let plan = PlanRef::from_raw(p);
        let frame = FrameParts::build(plan, FRAME_EVERY as u32, false, None);
        let (mut frozen, mut drawn) = (0, 0);
        for item in plan.field(c"framingMembers").children() {
            if item.text(c"owner").is_empty() {
                drawn += 1
            } else {
                frozen += 1
            }
        }
        let suffix = if frame.limited() { " (partial)" } else { "" };
        let total = frame.timbers().len();
        let count = CString::new(format!("{total}{suffix}")).unwrap();
        let summary = CString::new(format!("{frozen} built or retained, {drawn} drawn")).unwrap();
        copy_label(&mut d.member_count, &count);
        copy_label(&mut d.stored, &summary);
    }
    let mut fields: [Setting; 46] = [
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"framingAuto.wall".as_ptr().cast_mut(),
            label: wide_ptr!("Wall framing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"framingAuto.floor".as_ptr().cast_mut(),
            label: wide_ptr!("Floor framing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"framingAuto.ceiling".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling framing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"framingAuto.roof".as_ptr().cast_mut(),
            label: wide_ptr!("Roof framing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"_count".as_ptr().cast_mut(),
            label: wide_ptr!("Current members"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut d.member_count as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"_stored".as_ptr().cast_mut(),
            label: wide_ptr!("Stored members"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut d.stored as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"_floor".as_ptr().cast_mut(),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: floors,
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"_editLevel".as_ptr().cast_mut(),
            label: wide_ptr!("Floor and ceiling"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Edit Framing...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.info".as_ptr().cast_mut(),
            label: wide_ptr!("Applies to"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Framing with automatic rebuild off".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.wall".as_ptr().cast_mut(),
            label: wide_ptr!("Wall framing"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.floor".as_ptr().cast_mut(),
            label: wide_ptr!("Floor framing"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.floorLevel".as_ptr().cast_mut(),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.ceiling".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling framing"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.ceilingLevel".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.roof".as_ptr().cast_mut(),
            label: wide_ptr!("Roof framing"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"studSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Stud spacing"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 8.0f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"exteriorStudSize".as_ptr().cast_mut(),
            label: wide_ptr!("Exterior studs"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"interiorStudSize".as_ptr().cast_mut(),
            label: wide_ptr!("Interior studs"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"topPlates".as_ptr().cast_mut(),
            label: wide_ptr!("Top plates"),
            type_: INTEGER,
            initial: 2.0f64,
            min: 1.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"bottomPlates".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom plates"),
            type_: INTEGER,
            initial: 1.0f64,
            min: 1.0f64,
            max: 2.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"headerPlies".as_ptr().cast_mut(),
            label: wide_ptr!("Header plies"),
            type_: INTEGER,
            initial: 2.0f64,
            min: 1.0f64,
            max: 4.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"_headers".as_ptr().cast_mut(),
            label: wide_ptr!("Opening widths"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Header Sizes...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Connections"),
            path: c"wallCorners".as_ptr().cast_mut(),
            label: wide_ptr!("Corners"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"standard=Standard (3 studs)|reduced=Reduced (2 studs)"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Connections"),
            path: c"wallIntersections".as_ptr().cast_mut(),
            label: wide_ptr!("Intersections"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"standard=Standard (3 studs)|reduced=Reduced (2 studs)"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Connections"),
            path: c"wallBlockingExt".as_ptr().cast_mut(),
            label: wide_ptr!("Exterior blocking"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Connections"),
            path: c"wallBlockingInt".as_ptr().cast_mut(),
            label: wide_ptr!("Interior blocking"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"frameFirstFloor".as_ptr().cast_mut(),
            label: wide_ptr!("Frame first floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|yes=Yes|no=No".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"joistSize".as_ptr().cast_mut(),
            label: wide_ptr!("Floor joists"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"ceilingJoistSize".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling joists"),
            type_: CHOICE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"joistSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Joist spacing"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 8.0f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"bearJoists".as_ptr().cast_mut(),
            label: wide_ptr!("At supports"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"lap=Lap 8 inches|butt=Butt ends".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"floorFramingRef".as_ptr().cast_mut(),
            label: wide_ptr!("Use reference marker"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"rimJoists".as_ptr().cast_mut(),
            label: wide_ptr!("Rim joists"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"midspanBlocking".as_ptr().cast_mut(),
            label: wide_ptr!("Midspan blocking"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"rafterSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Rafter spacing"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 8.0f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"trussChord".as_ptr().cast_mut(),
            label: wide_ptr!("Truss chords"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"roofFramingRef".as_ptr().cast_mut(),
            label: wide_ptr!("Use reference marker"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"collarTies".as_ptr().cast_mut(),
            label: wide_ptr!("Collar ties"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"ridgeBoard".as_ptr().cast_mut(),
            label: wide_ptr!("Ridge board"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"subfascia".as_ptr().cast_mut(),
            label: wide_ptr!("Subfascia"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"lookouts".as_ptr().cast_mut(),
            label: wide_ptr!("Lookouts"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"lookoutSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Lookout spacing"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 12.0f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawn members"),
            path: c"generalFramingSize".as_ptr().cast_mut(),
            label: wide_ptr!("General framing"),
            type_: CHOICE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawn members"),
            path: c"roofBeamSize".as_ptr().cast_mut(),
            label: wide_ptr!("Roof beam"),
            type_: CHOICE,
            initial: 4.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawn members"),
            path: c"roofBeamPlies".as_ptr().cast_mut(),
            label: wide_ptr!("Roof beam plies"),
            type_: INTEGER,
            initial: 2.0f64,
            min: 1.0f64,
            max: 4.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawn members"),
            path: c"blockingStyle".as_ptr().cast_mut(),
            label: wide_ptr!("Blocking pattern"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"inline=In line|stagger=Staggered".as_ptr().cast_mut(),
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector { title: wide_ptr!("Build Framing"), target: draft, fields:   &raw mut fields  as *mut Setting , count: ((size_of::<[Setting; 46]>() / size_of::<Setting>()) as i32), context:   &raw mut d  as *mut c_void , on_edit:  Some(edit_framing), help: wide_ptr!("Choose which parts to rebuild automatically as you work. Use a one-time build to replace framing on demand. Retain Framing protects edited assemblies.\n\nJoists normally span the shorter distance between supports. Draw a Joist Direction line to set their direction."), ..Default::default() };
    if inspect_settings(&raw mut ui) {
        let once: *mut Json = copy(get(draft, c"_once".as_ptr().cast_mut()));
        unset(draft, c"_once".as_ptr().cast_mut());
        unset(draft, c"_floor".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(d.levels) {
                {
                    let result: *mut Json = at(d.levels, i);
                    apply_level_framing(find_id(levels, (*result).key), result);
                }
                i += 1;
            }
        }
        select_one(null_mut::<Json>());
        let ok: bool = configure_framing(p, draft, once);
        if (ok as i32) != 0 && count(once) != 0 && !visiting_specs() {
            let mut built: bool = false;
            let stored: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                'cycle4: while i < count(stored) {
                    {
                        let owner: *mut i8 = text(at(stored, i), c"owner".as_ptr().cast_mut());
                        let group: i32 = group_id(owner);
                        if group >= FRAME_OTHER
                            || !flag(once, frame_group(group))
                            || (frame_auto(p, group) as i32) != 0
                        {
                            {
                                i += 1;
                                continue 'cycle4;
                            }
                        }
                        let parent: *mut Json = parent_object(p, owner);
                        if !parent.is_null() && !frame_retained(p, group, parent) {
                            let which: *mut i8 = if group == FRAME_FLOOR {
                                text(once, c"floorLevel".as_ptr().cast_mut())
                            } else {
                                (if group == FRAME_CEILING {
                                    text(once, c"ceilingLevel".as_ptr().cast_mut())
                                } else {
                                    c"".as_ptr().cast_mut()
                                })
                            };
                            if (*which) == 0
                                || strcmp(which, c"all".as_ptr().cast_mut()) == 0
                                || strcmp(which, id(parent)) == 0
                            {
                                built = true;
                                break 'cycle4;
                            }
                        }
                    }
                    i += 1;
                }
            }
            let three: bool = app().view.get() != PLAN_VIEW;
            if (built as i32) != 0
                && !visible(p, c"framing".as_ptr().cast_mut(), three)
                && native_prompt(
                    app().main.get(),
                    wide_ptr!("Framing is hidden in this view. Turn on the framing layers?"),
                    wide_ptr!("Build Framing"),
                    (4 | 32) as u32,
                ) == 6
            {
                if three {
                    setbool(
                        ensure(p, c"layers3d".as_ptr().cast_mut(), OBJECT),
                        c"framing".as_ptr().cast_mut(),
                        true,
                    );
                } else {
                    frame_overlay(true);
                }
            }
        }
        changed(ok);
        drop(once);
    }
    drop(d.levels);
    drop(draft);
    drop(floors);
    drop(choices);
}

unsafe fn level_settings(
    owner: *mut c_void,
    l: *mut Json,
    s: *mut Json,
    prior: *mut Json,
) -> *mut Json {
    let mut draft: *mut Json = if !prior.is_null() && (*prior).kind == OBJECT {
        copy(prior)
    } else {
        node(OBJECT)
    };
    let defaults: *mut Json = node(OBJECT);
    let mut source: [*mut i8; 4] = [
        c"joistSize".as_ptr().cast_mut(),
        c"ceilingJoistSize".as_ptr().cast_mut(),
        c"bearJoists".as_ptr().cast_mut(),
        c"bearJoists".as_ptr().cast_mut(),
    ];
    let mut keys: [*mut i8; 4] = [
        c"floorSize".as_ptr().cast_mut(),
        c"ceilingSize".as_ptr().cast_mut(),
        c"floorBear".as_ptr().cast_mut(),
        c"ceilingBear".as_ptr().cast_mut(),
    ];
    let mut fallback: [*mut i8; 4] = [
        c"auto".as_ptr().cast_mut(),
        c"2x6".as_ptr().cast_mut(),
        c"lap".as_ptr().cast_mut(),
        c"lap".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            setstr(
                defaults,
                keys[i as usize],
                if (*text(s, source[i as usize]) as i32) != 0 {
                    text(s, source[i as usize])
                } else {
                    fallback[i as usize]
                },
            );
            i += 1;
        }
    }
    let mut description: [i8; 128] = [0; 128];
    let mut depth: [i8; 64] = [0; 64];
    plan_length(
        &raw mut depth as *mut i8,
        number(l, c"floorThickness".as_ptr().cast_mut(), 12.0f64),
        plan(),
    );
    let auto_size: *mut Lumber = automatic_joist(l);
    snprintf(
        &raw mut description as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s, automatic %s".as_ptr().cast_mut(),
        &raw mut depth as *mut i8,
        stock_label(auto_size),
    );
    let mut fields: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorSize".as_ptr().cast_mut(),
            label: wide_ptr!("Joists"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Spacing"),
            type_: POSITIVE,
            initial: number(s, c"joistSpacing".as_ptr().cast_mut(), 16.0f64),
            min: 8.0f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorBear".as_ptr().cast_mut(),
            label: wide_ptr!("At supports"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"lap=Lap 8 inches|butt=Butt ends".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorRef".as_ptr().cast_mut(),
            label: wide_ptr!("Use reference marker"),
            type_: CHECK_BOX,
            initial: flag(s, c"floorFramingRef".as_ptr().cast_mut()) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"rims".as_ptr().cast_mut(),
            label: wide_ptr!("Rim joists"),
            type_: CHECK_BOX,
            initial: option(s, c"rimJoists".as_ptr().cast_mut(), true) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"blocking".as_ptr().cast_mut(),
            label: wide_ptr!("Midspan blocking"),
            type_: CHECK_BOX,
            initial: option(s, c"midspanBlocking".as_ptr().cast_mut(), true) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"_structure".as_ptr().cast_mut(),
            label: wide_ptr!("Floor structure"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut description as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ceiling"),
            path: c"ceilingSize".as_ptr().cast_mut(),
            label: wide_ptr!("Joists"),
            type_: CHOICE,
            initial: 3.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ceiling"),
            path: c"ceilingSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Spacing"),
            type_: POSITIVE,
            initial: number(s, c"joistSpacing".as_ptr().cast_mut(), 16.0f64),
            min: 8.0f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ceiling"),
            path: c"ceilingBear".as_ptr().cast_mut(),
            label: wide_ptr!("At supports"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"lap=Lap 8 inches|butt=Butt ends".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ceiling"),
            path: c"ceilingRef".as_ptr().cast_mut(),
            label: wide_ptr!("Use reference marker"),
            type_: CHECK_BOX,
            initial: flag(s, c"floorFramingRef".as_ptr().cast_mut()) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Reset"),
            path: c"reset".as_ptr().cast_mut(),
            label: wide_ptr!("Use plan defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut caption: [u16; 256] = [0; 256];
    let mut name: [u16; 160] = [0; 160];
    write_wide(&mut name, PlanRef::from_raw(l).text(c"name"));
    swprintf(
        &raw mut caption as *mut u16,
        (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Framing on This Floor (%ls)"),
        &raw mut name as *mut u16,
    );
    let mut ui: Inspector = Inspector {
        title: &raw mut caption as *mut u16,
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        owner: owner,
        defaults: defaults,
        ..Default::default()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if !ok || (flag(draft, c"reset".as_ptr().cast_mut()) as i32) != 0 {
        drop(draft);
        draft = (if (ok as i32) != 0 {
            node(OBJECT)
        } else {
            null_mut::<Json>()
        });
    } else {
        unset(draft, c"reset".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle2: while (i < ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)) {
                {
                    let f: *mut Setting = (&raw mut fields as *mut Setting).offset(i as isize);
                    let v0: *mut Json = get(draft, (*f).path);
                    if v0.is_null() || (*f).type_ == READ_FIELD {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let inherited: bool = (if (*f).type_ == CHOICE {
                        (is(defaults, (*f).path, str(v0)) as i32)
                    } else {
                        (((*v0).number == (*f).initial) as i32)
                    }) != 0;
                    if inherited {
                        unset(draft, (*f).path);
                    }
                }
                i += 1;
            }
        }
    }
    drop(defaults);
    return draft;
}

unsafe fn level_framing() {
    let l: *mut Json = floor_data();
    let result: *mut Json = level_settings(
        app().main.get(),
        l,
        settings(plan()),
        get(l, c"framing".as_ptr().cast_mut()),
    );
    if !result.is_null() {
        apply_level_framing(l, result);
        drop(result);
        changed(true);
    }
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
    layout: DialogLayout,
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

unsafe fn header_table(owner: *mut c_void, initial: *mut Json) -> Option<json::Owned> {
    let _guard = EditorGuard::enter();
    let instance = app().doc.get().instance;
    let source = plan();
    let Some(table) = HeaderTable::new(
        PlanRef::from_raw(initial),
        PlanRef::from_raw(source).field(c"openings"),
    ) else {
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
        layout: DialogLayout::default(),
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
    if accepted != 1 || app().doc.get().instance != instance || plan() != source {
        return None;
    }
    Some(Rc::try_unwrap(state).ok()?.into_inner().table.into_plan())
}

unsafe fn edit_headers() {
    let current = PlanRef::from_raw(plan()).settings().field(c"headerTable");
    let stamp = current.stamp(0);
    let Some(table) = header_table(app().main.get(), current.as_ptr().cast_mut()) else {
        return;
    };
    let mut live = PlanEdit::from_raw(settings(plan()));
    if live.view().field(c"headerTable").stamp(0) == stamp {
        live.replace(c"headerTable", table);
        changed(true);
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
            layout: DialogLayout::default(),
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

unsafe fn manual_assembly(
    p: *mut Json,
    o: *mut Json,
    mask: *mut i32,
    parent: *mut *mut Json,
) -> bool {
    (*parent) = o;
    (*mask) = 0;
    let group: *mut i8 = entity_group(p, o);
    if strcmp(group, c"walls".as_ptr().cast_mut()) == 0 {
        (*mask) = FRAME_WALL;
    } else if strcmp(group, c"roofPlanes".as_ptr().cast_mut()) == 0 {
        (*mask) = FRAME_ROOF;
    } else if strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0 {
        (*parent) = find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
        );
        (*mask) = FRAME_FLOOR | FRAME_CEILING;
    } else if o == app().preview_member.get()
        || strcmp(group, c"framingMembers".as_ptr().cast_mut()) == 0
    {
        (*parent) = parent_object(p, text(o, c"owner".as_ptr().cast_mut()));
        (*mask) = group_id(text(o, c"owner".as_ptr().cast_mut()));
    }
    return (*mask) != 0 && !(*parent).is_null();
}

#[no_mangle]
pub unsafe extern "C" fn rebuildable_parent(p: *mut Json, member: *mut Json) -> bool {
    let owner: *mut i8 = text(member, c"owner".as_ptr().cast_mut());
    let parent: *mut Json = parent_object(p, owner);
    return !parent.is_null() && !frame_retained(p, group_id(owner), parent);
}

unsafe fn selected_frame(cmd: i32) {
    let p: *mut Json = plan();
    let n: i32 = selection_count();
    let mut selection: FrameSelection = FrameSelection {
        items: ((if n != 0 {
            resize(
                null_mut::<c_void>(),
                ((n as usize) * size_of::<FrameTarget>()),
            )
        } else {
            null_mut::<c_void>()
        }) as *mut FrameTarget),
        ..Default::default()
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let o: *mut Json = selected_at(i);
                let mut parent: *mut Json = null_mut::<Json>();
                let mut mask: i32 = 0;
                if cmd == FRAME_PARENT && !rebuildable_parent(p, o) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !manual_assembly(p, o, &raw mut mask, &raw mut parent) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*selection.items.offset({
                    let old = selection.n;
                    selection.n += 1;
                    old
                } as isize)) = FrameTarget {
                    parent: parent,
                    mask: mask as u32,
                    ..Default::default()
                };
            }
            i += 1;
        }
    }
    if selection.n == 0 {
        free(selection.items as *mut c_void);
        notice(if cmd == FRAME_PARENT {
            wide_ptr!("Select stored framing whose parent is not retained.")
        } else {
            wide_ptr!("Select a wall, room, roof plane or stored framing member first.")
        });
        return;
    }
    // SAFETY: the selection owns `n` targets, all written above.
    unsafe { core::slice::from_raw_parts_mut(selection.items, selection.n as usize) }
        .sort_unstable_by_key(target_key);
    let mut unique: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < selection.n {
            {
                let t: FrameTarget = *selection.items.offset(i as isize);
                if unique != 0
                    && (*selection.items.offset((unique - 1) as isize)).parent == t.parent
                {
                    (*selection.items.offset((unique - 1) as isize)).mask |= t.mask;
                } else {
                    (*selection.items.offset({
                        let old = unique;
                        unique += 1;
                        old
                    } as isize)) = t;
                }
            }
            i += 1;
        }
    }
    selection.n = unique;
    if cmd == FRAME_KEEP {
        let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(members) {
                {
                    let key: *mut i8 = text(at(members, i), c"owner".as_ptr().cast_mut());
                    let t: *mut FrameTarget =
                        find_target(&raw mut selection, parent_object(p, key));
                    if !t.is_null() {
                        (*t).have |= group_id(key) as u32;
                    }
                }
                i += 1;
            }
        }
    }
    let mut build: u32 = 0u32;
    let mut released: u32 = 0u32;
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        while (i < selection.n && (ok as i32) != 0) {
            {
                let t: *mut FrameTarget = selection.items.offset(i as isize);
                {
                    let mut group: i32 = 1;
                    'cycle5: while (group <= FRAME_ROOF && (ok as i32) != 0) {
                        {
                            if ((*t).mask & (group as u32)) == 0 {
                                {
                                    group *= 2;
                                    continue 'cycle5;
                                }
                            }
                            let retained: bool = frame_retained(p, group, (*t).parent);
                            if cmd == FRAME_KEEP {
                                if !retained && ((*t).have & (group as u32)) == 0 {
                                    (*t).build |= group as u32;
                                }
                                if (retained as i32) != 0 && (frame_auto(p, group) as i32) != 0 {
                                    released |= group as u32;
                                }
                                ok = set_retained(p, group, (*t).parent, !retained);
                            } else if !retained && (cmd == FRAME_PARENT || !frame_auto(p, group)) {
                                (*t).build |= group as u32;
                            }
                        }
                        group *= 2;
                    }
                }
                build |= (*t).build;
            }
            i += 1;
        }
    }
    if build == 0 && cmd != FRAME_KEEP {
        free(selection.items as *mut c_void);
        if !app().status.get().is_null() {
            SetWindowTextW(
                app().status.get(),
                wide_ptr!("Selected framing is automatic or retained. No rebuild is needed."),
            );
        }
        return;
    }
    select_one(null_mut::<Json>());
    {
        let mut group: i32 = 1;
        while (group <= FRAME_ROOF && (ok as i32) != 0) {
            if (released & (group as u32)) != 0 {
                remove_auto_copies(p, group, null_mut::<Json>());
            }
            group *= 2;
        }
    }
    let mut built: i32 = 0;
    if (ok as i32) != 0 && build != 0 {
        ok = store_targets(
            p,
            build,
            null_mut::<Json>(),
            false,
            &raw mut selection,
            &raw mut built,
        );
    }
    free(selection.items as *mut c_void);
    changed(ok);
    if (ok as i32) != 0 && !app().status.get().is_null() && cmd != FRAME_KEEP {
        let mut label: [u16; 128] = [0; 128];
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Rebuilt %d framing member%ls."),
            built,
            if built == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
        );
        SetWindowTextW(app().status.get(), &raw mut label as *mut u16);
    }
}

// Earlier plans temporarily hid the building's 3D layers in a framing
// overview. Restore the recorded overrides without hiding layers the user
// has turned back on since. New views isolate framing inside their own tab.

unsafe fn restore_overview(p: *mut Json, show: bool) -> bool {
    let stash: *mut Json = get(p, c"framingOverview".as_ptr().cast_mut());
    let old: *mut Json = get(stash, c"layers".as_ptr().cast_mut());
    let layers: *mut Json = visibility(p, true);
    if old.is_null() || (*old).kind != OBJECT || layers.is_null() || (*layers).kind != OBJECT {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(old) {
            {
                let prior: *mut Json = at(old, i);
                let live: *mut Json = get(layers, (*prior).key);
                if live.is_null() || (*live).kind != J_BOOL || (*live).number != 0.0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*prior).kind == NIL {
                    unset(layers, (*prior).key);
                } else if (*prior).kind == J_BOOL {
                    setbool(layers, (*prior).key, (*prior).number != 0.0f64);
                }
            }
            i += 1;
        }
    }
    let before: *mut Json = get(stash, c"framing".as_ptr().cast_mut());
    if !show {
        setbool(layers, c"framing".as_ptr().cast_mut(), false);
    } else if !before.is_null() && (*before).kind == J_BOOL {
        setbool(
            layers,
            c"framing".as_ptr().cast_mut(),
            (*before).number != 0.0f64,
        );
    } else {
        unset(layers, c"framing".as_ptr().cast_mut());
    }
    unset(p, c"framingOverview".as_ptr().cast_mut());
    return true;
}

unsafe fn framing_overview(ortho: bool) {
    if restore_overview(plan(), true) {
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
        start_variant(LINE_TOOL, cmd, null_mut::<Json>());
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
                if (on as i32) != 0 || !restore_overview(p, false) {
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

#[no_mangle]
pub unsafe extern "C" fn timber_pick(m: *mut Timber) -> *mut Json {
    if m.is_null() {
        return null_mut::<Json>();
    }
    if !(*m).source.is_null() {
        return (if (item_locked((*m).source) as i32) != 0 {
            null_mut::<Json>()
        } else {
            (*m).source
        });
    }
    if (*m).parent.is_null() || (layer_locked(c"framing".as_ptr().cast_mut()) as i32) != 0 {
        return null_mut::<Json>();
    }
    let proxy: *mut Json = write_timber(plan(), m, node(OBJECT));
    if proxy.is_null() {
        return null_mut::<Json>();
    }
    setstr(
        proxy,
        c"id".as_ptr().cast_mut(),
        c"auto:member".as_ptr().cast_mut(),
    );
    setstr(proxy, c"levelId".as_ptr().cast_mut(), id((*m).level));
    if !app().preview_member.get().is_null() && (selected(app().preview_member.get()) as i32) != 0 {
        toggle_selection(app().preview_member.get());
    }
    drop(app().preview_member.get());
    app().preview_member.set(proxy);
    return proxy;
}

fn nearest_member(frame: &FrameParts<'_>, plan: PlanRef<'_>, pos: V, zoom: f64) -> Option<Timber> {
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
            best = Some(*m);
            score = value;
        }
    }
    best
}

#[no_mangle]
pub unsafe extern "C" fn pick_frame_member(pos: V, mut fallback: *mut Json) -> *mut Json {
    let p: *mut Json = plan();
    if (layer_locked(c"framing".as_ptr().cast_mut()) as i32) != 0
        || !visible(p, c"framing".as_ptr().cast_mut(), false)
        || !get(fallback, c"g".as_ptr().cast_mut()).is_null()
        || strcmp(
            entity_group(p, fallback),
            c"framingLines".as_ptr().cast_mut(),
        ) == 0
    {
        return fallback;
    }
    let plan = PlanRef::from_raw(p);
    let f = FrameParts::for_level(plan, level_id());
    if let Some(mut best) = nearest_member(&f, plan, pos, tool_zoom()) {
        fallback = timber_pick(&raw mut best);
    }
    return fallback;
}

#[no_mangle]
pub unsafe extern "C" fn resolve_frame_edit() -> bool {
    let o: *mut Json = app().preview_member.get();
    if o.is_null() || !selected(o) {
        return true;
    }
    let mut m: Timber = Timber::default();
    if !read_timber(plan(), o, &raw mut m) || m.parent.is_null() {
        return false;
    }
    m.source = null_mut::<Json>();
    let stored: *mut Json = retain_timber(plan(), &raw mut m);
    if stored.is_null() {
        return false;
    }
    if app().sel.get() == o {
        app().sel.set(stored);
    }
    {
        let mut i: i32 = 0;
        while i < app().others_count.get() {
            if app().others.as_array_of_cells()[i as usize].get() == o {
                app().others.as_array_of_cells()[i as usize].set(stored);
            }
            i += 1;
        }
    }
    return true;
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

unsafe fn line_spacing(line: *mut Json) -> f64 {
    let above: *mut Json = at(
        get(plan(), c"levels".as_ptr().cast_mut()),
        app().level.get() + 1,
    );
    let l: *mut Json = if !above.is_null() {
        above
    } else {
        floor_data()
    };
    let spacing: f64 = number(
        get(l, c"framing".as_ptr().cast_mut()),
        if !above.is_null() {
            c"floorSpacing".as_ptr().cast_mut()
        } else {
            c"ceilingSpacing".as_ptr().cast_mut()
        },
        number(
            settings(plan()),
            c"joistSpacing".as_ptr().cast_mut(),
            16.0f64,
        ),
    );
    return if num(line, c"spacing".as_ptr().cast_mut()) >= 4.0f64 {
        clamp(num(line, c"spacing".as_ptr().cast_mut()), 4.0f64, 96.0f64)
    } else {
        clamp(spacing, 8.0f64, 48.0f64)
    };
}

#[no_mangle]
pub unsafe extern "C" fn joist_line_label(line: *mut Json, label: *mut i8) {
    let above: *mut Json = at(
        get(plan(), c"levels".as_ptr().cast_mut()),
        app().level.get() + 1,
    );
    let mut size: *mut i8 = text(line, c"size".as_ptr().cast_mut());
    if (*size) == 0 || strcmp(size, c"auto".as_ptr().cast_mut()) == 0 {
        size = (*joist_stock(
            plan(),
            if !above.is_null() {
                above
            } else {
                floor_data()
            },
            above.is_null(),
        ))
        .size;
    }
    snprintf(
        label,
        88usize,
        c"%s @ %g\" O.C.".as_ptr().cast_mut(),
        size,
        line_spacing(line),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FrameLineEdit {
    pub ui: *mut Inspector,
    pub previous: *mut Json,
    pub model: *mut Json,
    pub line: *mut Json,
    pub stamp: u64,
    pub info: [i8; 160],
}
impl Default for FrameLineEdit {
    fn default() -> Self {
        Self {
            ui: null_mut(),
            previous: null_mut(),
            model: null_mut(),
            line: null_mut(),
            stamp: 0,
            info: [0; 160],
        }
    }
}

unsafe fn frame_line_values(t: *mut Json, previous: *mut Json) {
    if is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"reference-marker".as_ptr().cast_mut(),
    ) {
        setpt(t, c"b".as_ptr().cast_mut(), pt(t, c"a".as_ptr().cast_mut()));
        return;
    }
    if fabs(num(previous, c"_length".as_ptr().cast_mut()) - num(t, c"_length".as_ptr().cast_mut()))
        > 1e-07f64
        || fabs(
            num(previous, c"_angle".as_ptr().cast_mut()) - num(t, c"_angle".as_ptr().cast_mut()),
        ) > 1e-07f64
    {
        setpt(
            t,
            c"b".as_ptr().cast_mut(),
            add(
                pt(t, c"a".as_ptr().cast_mut()),
                rotate(
                    v(num(t, c"_length".as_ptr().cast_mut()), 0.0f64),
                    -num(t, c"_angle".as_ptr().cast_mut()),
                ),
            ),
        );
    } else {
        setnum(t, c"_length".as_ptr().cast_mut(), length(vec(t)));
        setnum(t, c"_angle".as_ptr().cast_mut(), -atan2(vec(t).y, vec(t).x));
    }
    if (is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"joist-direction".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !flag(t, c"_custom".as_ptr().cast_mut())
    {
        if !flag(previous, c"_custom".as_ptr().cast_mut())
            && fabs(
                num(t, c"spacing".as_ptr().cast_mut())
                    - num(previous, c"spacing".as_ptr().cast_mut()),
            ) > 1e-07f64
        {
            setbool(t, c"_custom".as_ptr().cast_mut(), true);
        } else {
            setnum(
                t,
                c"spacing".as_ptr().cast_mut(),
                line_spacing(null_mut::<Json>()),
            );
        }
    }
}

unsafe fn apply_frame_line(o: *mut Json, draft: *mut Json) {
    unset(draft, c"_length".as_ptr().cast_mut());
    unset(draft, c"_angle".as_ptr().cast_mut());
    let defaults: bool = (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"joist-direction".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !flag(draft, c"_custom".as_ptr().cast_mut());
    unset(draft, c"_custom".as_ptr().cast_mut());
    merge_fields(o, draft);
    if defaults {
        unset(o, c"spacing".as_ptr().cast_mut());
    }
    if (*text(o, c"size".as_ptr().cast_mut())) == 0 {
        unset(o, c"size".as_ptr().cast_mut());
    }
    if (*text(o, c"style".as_ptr().cast_mut())) == 0 {
        unset(o, c"style".as_ptr().cast_mut());
    }
}

unsafe extern "C" fn framing_example(
    dc: *mut c_void,
    r: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    let e: *mut FrameLineEdit = ctx as *mut FrameLineEdit;
    let mut pv: SpecPreview = SpecPreview {
        plan: (*e).model,
        scale: 1.0f64,
        technique: 3,
        ..Default::default()
    };
    pv.flat = bounds((*e).model, level_id());
    include(&raw mut pv.flat, pt(draft, c"a".as_ptr().cast_mut()));
    include(&raw mut pv.flat, pt(draft, c"b".as_ptr().cast_mut()));
    preview_paint(&raw mut pv, dc, r);
}

unsafe fn line_feedback(e: *mut FrameLineEdit, t: *mut Json) {
    let draft: *mut Json = copy(t);
    apply_frame_line((*e).line, draft);
    drop(draft);
    if is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"joist-direction".as_ptr().cast_mut(),
    ) {
        joist_line_label(t, &raw mut (*e).info as *mut i8);
        return;
    }
    if (is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"reference-marker".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            t,
            c"kind".as_ptr().cast_mut(),
            c"bearing-line".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return;
    }
    let frame = FrameParts::for_level(PlanRef::from_raw((*e).model), level_id());
    let mut count = 0;
    let mut label = c"";
    for m in frame.timbers().iter().filter(|m| m.source == (*e).line) {
        let text = fixed_cstr(&m.label);
        if !text.is_empty() {
            label = text
        }
        count += 1;
    }
    let line = PlanRef::from_raw(t);
    let message = if frame.limited() {
        c"Framing limit reached."
    } else if line.is(c"kind", c"blocking") {
        copy_label(&mut (*e).info, &CString::new(count.to_string()).unwrap());
        return;
    } else if !label.is_empty() {
        label
    } else if length(vec(t)) < 24. {
        c"Trusses need at least 24 inches."
    } else if line.is(c"kind", c"floor-truss") {
        c"Place inside a floor or ceiling."
    } else {
        c"Draw across roof planes."
    };
    copy_label(&mut (*e).info, message);
}

unsafe extern "C" fn framing_line_edits(h: *mut c_void, edits: *mut Json, ctx: *mut c_void) {
    let e: *mut FrameLineEdit = ctx as *mut FrameLineEdit;
    let t: *mut Json = inspector_draft((*(*e).ui).target, edits);
    frame_line_values(t, (*e).previous);
    let marker: bool = is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"reference-marker".as_ptr().cast_mut(),
    );
    (*(*e).ui).validation_error = null_mut::<u16>();
    if !marker && length(vec(t)) < 1.0f64 - 1e-07f64 {
        (*(*e).ui).validation_error = wide_ptr!("The endpoints must be at least one inch apart.");
        drop(t);
        return;
    }
    if !marker {
        let mut keys: [*mut i8; 6] = [
            c"b.x".as_ptr().cast_mut(),
            c"b.y".as_ptr().cast_mut(),
            c"_length".as_ptr().cast_mut(),
            c"_angle".as_ptr().cast_mut(),
            c"_custom".as_ptr().cast_mut(),
            c"spacing".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                sync_inspector_field(h, (*(*e).ui).target, edits, t, keys[i as usize]);
                i += 1;
            }
        }
        enable_inspector_field(
            h,
            c"spacing".as_ptr().cast_mut(),
            flag(t, c"_custom".as_ptr().cast_mut()),
        );
    }
    let stamp: u64 = json_stamp(0u64, t);
    if (*e).stamp != stamp {
        line_feedback(e, t);
        (*e).stamp = stamp;
        refresh_inspector_field(h, c"_info".as_ptr().cast_mut());
    }
    drop((*e).previous);
    (*e).previous = t;
}

unsafe fn line_specification(o: *mut Json) -> bool {
    let marker: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"reference-marker".as_ptr().cast_mut(),
    );
    let bearing: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"bearing-line".as_ptr().cast_mut(),
    );
    let joist: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"joist-direction".as_ptr().cast_mut(),
    );
    let block: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"blocking".as_ptr().cast_mut(),
    );
    let draft: *mut Json = copy(o);
    let mut e: FrameLineEdit = FrameLineEdit::default();
    let mut n: i32 = 0;
    let mut fields: [Setting; 14] = [Setting::default(); 14];
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Line"),
        path: c"a.x".as_ptr().cast_mut(),
        label: if (marker as i32) != 0 {
            wide_ptr!("X")
        } else {
            wide_ptr!("Start X")
        },
        type_: DISTANCE,
        initial: 0.0f64,
        min: -10000000.0f64,
        max: 10000000.0f64,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Line"),
        path: c"a.y".as_ptr().cast_mut(),
        label: if (marker as i32) != 0 {
            wide_ptr!("Y")
        } else {
            wide_ptr!("Start Y")
        },
        type_: DISTANCE,
        initial: 0.0f64,
        min: -10000000.0f64,
        max: 10000000.0f64,
        ..Default::default()
    };
    if !marker {
        setnum(draft, c"_length".as_ptr().cast_mut(), length(vec(o)));
        setnum(
            draft,
            c"_angle".as_ptr().cast_mut(),
            -atan2(vec(o).y, vec(o).x),
        );
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Line"),
            path: c"b.x".as_ptr().cast_mut(),
            label: wide_ptr!("End X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Line"),
            path: c"b.y".as_ptr().cast_mut(),
            label: wide_ptr!("End Y"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Line"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Length"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 1.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Line"),
            path: c"_angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle (degrees)"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        };
    }
    if (marker as i32) != 0 || (bearing as i32) != 0 {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Line"),
            path: c"_guide".as_ptr().cast_mut(),
            label: wide_ptr!("Effect"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if (marker as i32) != 0 {
                c"Reference for joists and rafters.".as_ptr().cast_mut()
            } else {
                c"Joists lap or butt at this line.".as_ptr().cast_mut()
            },
            ..Default::default()
        };
    } else {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Framing"),
            path: c"size".as_ptr().cast_mut(),
            label: if (joist as i32) != 0 {
                wide_ptr!("Joists")
            } else {
                (if (block as i32) != 0 {
                    wide_ptr!("Block size")
                } else {
                    wide_ptr!("Chords")
                })
            },
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if (joist as i32) != 0 {
                c"=Use defaults|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                    .as_ptr()
                    .cast_mut()
            } else {
                (if (block as i32) != 0 {
                    c"=Use defaults|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                        .as_ptr()
                        .cast_mut()
                } else {
                    c"=Use defaults|2x4|2x6".as_ptr().cast_mut()
                })
            },
            ..Default::default()
        };
        if joist {
            setbool(
                draft,
                c"_custom".as_ptr().cast_mut(),
                (get(o, c"spacing".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
            );
            setnum(draft, c"spacing".as_ptr().cast_mut(), line_spacing(o));
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Framing"),
                path: c"_custom".as_ptr().cast_mut(),
                label: wide_ptr!("Custom spacing"),
                type_: CHECK_BOX,
                ..Default::default()
            };
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Framing"),
                path: c"spacing".as_ptr().cast_mut(),
                label: wide_ptr!("Spacing on center"),
                type_: POSITIVE,
                initial: 0.0f64,
                min: 8.0f64,
                max: 48.0f64,
                ..Default::default()
            };
        }
        if is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"girder-truss".as_ptr().cast_mut(),
        ) {
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Framing"),
                path: c"plies".as_ptr().cast_mut(),
                label: wide_ptr!("Plies"),
                type_: INTEGER,
                initial: 2.0f64,
                min: 1.0f64,
                max: 4.0f64,
                ..Default::default()
            };
        }
        if block {
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Framing"),
                path: c"style".as_ptr().cast_mut(),
                label: wide_ptr!("Pattern"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"=Use defaults|inline=In line|stagger=Staggered"
                    .as_ptr()
                    .cast_mut(),
                ..Default::default()
            };
        }
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Framing"),
            path: c"_info".as_ptr().cast_mut(),
            label: if (joist as i32) != 0 {
                wide_ptr!("Label")
            } else {
                (if (block as i32) != 0 {
                    wide_ptr!("Blocks")
                } else {
                    wide_ptr!("Truss")
                })
            },
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.info as *mut i8,
            ..Default::default()
        };
        if joist {
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Framing"),
                path: c"_effect".as_ptr().cast_mut(),
                label: wide_ptr!("Effect"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"Joists run parallel to the line.".as_ptr().cast_mut(),
                ..Default::default()
            };
        }
    }
    e.previous = copy(draft);
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Framing Line Specification"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: n,
        diagram: Some(framing_example),
        context: &raw mut e as *mut c_void,
        on_edit: Some(framing_line_edits),
        ..Default::default()
    };
    e.ui = &raw mut ui;
    if !visiting_specs() {
        let mut groups: [*mut i8; 21] = [
            c"levels".as_ptr().cast_mut(),
            c"layerSets".as_ptr().cast_mut(),
            c"activeLayerSet".as_ptr().cast_mut(),
            c"framingMembers".as_ptr().cast_mut(),
            c"framingLines".as_ptr().cast_mut(),
            c"framingRetained".as_ptr().cast_mut(),
            c"walls".as_ptr().cast_mut(),
            c"openings".as_ptr().cast_mut(),
            c"wallTypes".as_ptr().cast_mut(),
            c"beams".as_ptr().cast_mut(),
            c"roofPlanes".as_ptr().cast_mut(),
            c"skylights".as_ptr().cast_mut(),
            c"dormers".as_ptr().cast_mut(),
            c"roomTags".as_ptr().cast_mut(),
            c"stairs".as_ptr().cast_mut(),
            c"ceilingPlanes".as_ptr().cast_mut(),
            c"settings".as_ptr().cast_mut(),
            c"decks".as_ptr().cast_mut(),
            c"roomTypes".as_ptr().cast_mut(),
            c"roomTypeEdits".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        ];
        e.model = node(OBJECT);
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 21]>() / size_of::<*mut i8>()) as i32)) {
                if !get(plan(), groups[i as usize]).is_null() {
                    put(
                        e.model,
                        groups[i as usize],
                        copy(get(plan(), groups[i as usize])),
                    );
                }
                i += 1;
            }
        }
        e.line = find_id(get(e.model, c"framingLines".as_ptr().cast_mut()), id(o));
        setbool(
            visibility(e.model, false),
            c"framing".as_ptr().cast_mut(),
            true,
        );
        setbool(
            visibility(e.model, false),
            c"framing-lines".as_ptr().cast_mut(),
            true,
        );
        setbool(
            visibility(e.model, false),
            c"framing-labels".as_ptr().cast_mut(),
            false,
        );
    }
    if inspect_settings(&raw mut ui) {
        if (visiting_specs() as i32) != 0 || (marker as i32) != 0 {
            frame_line_values(draft, e.previous);
        }
        if !marker && length(vec(draft)) < 1.0f64 - 1e-07f64 {
            changed(false);
        } else {
            apply_frame_line(o, draft);
            changed(true);
        }
    }
    drop(e.previous);
    drop(e.model);
    drop(draft);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MemberEdit {
    pub ui: *mut Inspector,
    pub original: Timber,
    pub previous: *mut Json,
    pub vertical: bool,
}
unsafe fn top_offset(m: *mut Timber) -> f64 {
    return ((*m).depth * 0.5f64) / fmax(0.2f64, fabs((*m).axis.y));
}

unsafe fn moved_field(o: *mut Json, prev: *mut Json, key: *mut i8) -> bool {
    return fabs(num(o, key) - num(prev, key)) > 1e-07f64;
}

/* Synchronize the span and its endpoints. Heights refer to the upper edge,
while the stored timber runs along its centerline. */

unsafe fn member_values(
    edit: *mut MemberEdit,
    draft: *mut Json,
    previous: *mut Json,
    out: *mut Timber,
) -> bool {
    let mut m: Timber = (*edit).original;
    let base: f64 = num(m.level, c"elevation".as_ptr().cast_mut());
    let stock: *mut Lumber = lumber(text(draft, c"size".as_ptr().cast_mut()));
    m.role = text(draft, c"role".as_ptr().cast_mut());
    m.size = (*stock).size;
    m.plies = clamp(num(draft, c"plies".as_ptr().cast_mut()), 1.0f64, 12.0f64) as i32;
    let beam: bool = strcmp(m.role, c"roof-beam".as_ptr().cast_mut()) == 0;
    let stock_change: bool = !is(previous, c"size".as_ptr().cast_mut(), m.size);
    if ((stock_change as i32) != 0
        || (beam as i32)
            != (is(
                previous,
                c"role".as_ptr().cast_mut(),
                c"roof-beam".as_ptr().cast_mut(),
            ) as i32)
        || ((beam as i32) != 0
            && (moved_field(draft, previous, c"plies".as_ptr().cast_mut()) as i32) != 0))
        && !moved_field(draft, previous, c"width".as_ptr().cast_mut())
    {
        setnum(
            draft,
            c"width".as_ptr().cast_mut(),
            (*stock).width * ((if (beam as i32) != 0 { m.plies } else { 1 }) as f64),
        );
    }
    if (stock_change as i32) != 0 && !moved_field(draft, previous, c"depth".as_ptr().cast_mut()) {
        setnum(draft, c"depth".as_ptr().cast_mut(), (*stock).depth);
    }
    m.width = num(draft, c"width".as_ptr().cast_mut());
    m.depth = num(draft, c"depth".as_ptr().cast_mut());
    m.plumb = flag(draft, c"plumb".as_ptr().cast_mut());
    snprintf(
        &raw mut m.label as *mut i8,
        size_of::<[i8; 80]>(),
        c"%s".as_ptr().cast_mut(),
        text(draft, c"label".as_ptr().cast_mut()),
    );
    let a: V = v(
        num(draft, c"ax".as_ptr().cast_mut()),
        num(draft, c"az".as_ptr().cast_mut()),
    );
    let mut b: V = v(
        num(draft, c"bx".as_ptr().cast_mut()),
        num(draft, c"bz".as_ptr().cast_mut()),
    );
    if (*edit).vertical {
        let bottom: f64 = base + num(draft, c"bottom".as_ptr().cast_mut());
        let height: f64 = num(draft, c"_height".as_ptr().cast_mut());
        if height < 0.1f64 {
            return false;
        }
        if fabs(height - fabs(m.b.y - m.a.y)) > 1e-07f64 {
            m.precut = 0.0f64;
        }
        let up: bool = m.a.y <= m.b.y;
        m.a = V3 {
            x: a.x,
            y: bottom + (if (up as i32) != 0 { 0.0f64 } else { height }),
            z: a.y,
        };
        m.b = V3 {
            x: (a.x + b.x) - (*edit).original.a.x,
            y: bottom + (if (up as i32) != 0 { height } else { 0.0f64 }),
            z: (a.y + b.y) - (*edit).original.a.z,
        };
    } else {
        if moved_field(draft, previous, c"_length".as_ptr().cast_mut()) {
            let mut u: V = unit(sub(b, a));
            if length(u) < 0.5f64 {
                u = v(1.0f64, 0.0f64);
            }
            b = add(a, mul(u, num(draft, c"_length".as_ptr().cast_mut())));
            setnum(draft, c"bx".as_ptr().cast_mut(), b.x);
            setnum(draft, c"bz".as_ptr().cast_mut(), b.y);
        }
        let run0: f64 = dist(a, b);
        if run0 < 1.0f64 - 1e-07f64 {
            return false;
        }
        setnum(draft, c"_length".as_ptr().cast_mut(), run0);
        let height: bool = (moved_field(draft, previous, c"ay".as_ptr().cast_mut()) as i32) != 0
            || (moved_field(draft, previous, c"by".as_ptr().cast_mut()) as i32) != 0;
        if (height as i32) != 0
            && (is(
                previous,
                c"follow".as_ptr().cast_mut(),
                text(draft, c"follow".as_ptr().cast_mut()),
            ) as i32)
                != 0
        {
            setstr(
                draft,
                c"follow".as_ptr().cast_mut(),
                c"".as_ptr().cast_mut(),
            );
        }
        m.a = V3 {
            x: a.x,
            y: base + num(draft, c"ay".as_ptr().cast_mut()),
            z: a.y,
        };
        m.b = V3 {
            x: b.x,
            y: base + num(draft, c"by".as_ptr().cast_mut()),
            z: b.y,
        };
        if fabs(m.b.y - m.a.y - ((*edit).original.b.y - (*edit).original.a.y)) > 1e-07f64
            || dist(a, v((*edit).original.a.x, (*edit).original.a.z)) > 1e-05f64
            || dist(b, v((*edit).original.b.x, (*edit).original.b.z)) > 1e-05f64
            || (beam as i32)
                != ((strcmp((*edit).original.role, c"roof-beam".as_ptr().cast_mut()) == 0) as i32)
        {
            change_member_axis(&raw mut m);
        }
        let offset: f64 = top_offset(&raw mut m);
        m.a.y -= offset;
        m.b.y -= offset;
        if m.parent.is_null() && (*text(draft, c"follow".as_ptr().cast_mut()) as i32) != 0 {
            drawn_timber(plan(), &raw mut m, draft);
            setnum(
                draft,
                c"ay".as_ptr().cast_mut(),
                (m.a.y + top_offset(&raw mut m)) - base,
            );
            setnum(
                draft,
                c"by".as_ptr().cast_mut(),
                (m.b.y + top_offset(&raw mut m)) - base,
            );
            setbool(draft, c"plumb".as_ptr().cast_mut(), m.plumb);
        }
    }
    if member_length(&m) < 0.1 {
        return false;
    }
    (*out) = m;
    return true;
}

unsafe extern "C" fn member_edited(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let edit: *mut MemberEdit = ctx as *mut MemberEdit;
    let t: *mut Json = inspector_draft((*(*edit).ui).target, changes);
    let mut m: Timber = Timber::default();
    if !member_values(edit, t, (*edit).previous, &raw mut m) {
        (*(*edit).ui).validation_error = wide_ptr!(
            "The member must have a positive length and a horizontal span of at least one inch."
        );
        drop(t);
        return;
    }
    (*(*edit).ui).validation_error = null_mut::<u16>();
    let mut keys: [*mut i8; 9] = [
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
        c"_length".as_ptr().cast_mut(),
        c"bx".as_ptr().cast_mut(),
        c"bz".as_ptr().cast_mut(),
        c"ay".as_ptr().cast_mut(),
        c"by".as_ptr().cast_mut(),
        c"follow".as_ptr().cast_mut(),
        c"plumb".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            sync_inspector_field(h, (*(*edit).ui).target, changes, t, keys[i as usize]);
            i += 1;
        }
    }
    drop((*edit).previous);
    (*edit).previous = t;
}

#[no_mangle]
pub unsafe extern "C" fn frame_specification(mut o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    if strcmp(entity_group(plan(), o), c"framingLines".as_ptr().cast_mut()) == 0 {
        return line_specification(o);
    }
    let mut m: Timber = Timber::default();
    if !read_timber(plan(), o, &raw mut m) {
        return false;
    }
    if m.parent.is_null() {
        drawn_timber(plan(), &raw mut m, o);
    }
    let draft: *mut Json = node(OBJECT);
    let roles: *mut Json = node(ARRAY);
    let names: *mut Json = get(scene_library().data, c"timberRoles".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(names) {
            {
                let name: *mut Json = at(names, i);
                setstr(
                    list_row(roles, str(name), null_mut::<i8>()),
                    c"id".as_ptr().cast_mut(),
                    (*name).key,
                );
            }
            i += 1;
        }
    }
    if get(names, m.role).is_null() {
        setstr(
            list_row(roles, m.role, null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            m.role,
        );
    }
    setstr(draft, c"role".as_ptr().cast_mut(), m.role);
    setstr(draft, c"size".as_ptr().cast_mut(), m.size);
    setstr(
        draft,
        c"label".as_ptr().cast_mut(),
        &raw mut m.label as *mut i8,
    );
    setstr(
        draft,
        c"follow".as_ptr().cast_mut(),
        text(o, c"follow".as_ptr().cast_mut()),
    );
    setbool(draft, c"plumb".as_ptr().cast_mut(), m.plumb);
    setnum(
        draft,
        c"plies".as_ptr().cast_mut(),
        fmax(1.0f64, m.plies as f64),
    );
    let base: f64 = num(m.level, c"elevation".as_ptr().cast_mut());
    let run0: f64 = hypot(m.b.x - m.a.x, m.b.z - m.a.z);
    let vertical: bool = run0 < 1.0f64 && fabs(m.a.y - m.b.y) >= 0.1f64;
    let mut values: [f64; 8] = [
        m.a.x,
        m.a.z,
        (m.a.y + top_offset(&raw mut m)) - base,
        m.b.x,
        m.b.z,
        (m.b.y + top_offset(&raw mut m)) - base,
        m.width,
        m.depth,
    ];
    let mut keys: [*mut i8; 8] = [
        c"ax".as_ptr().cast_mut(),
        c"az".as_ptr().cast_mut(),
        c"ay".as_ptr().cast_mut(),
        c"bx".as_ptr().cast_mut(),
        c"bz".as_ptr().cast_mut(),
        c"by".as_ptr().cast_mut(),
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            setnum(draft, keys[i as usize], values[i as usize]);
            i += 1;
        }
    }
    let mut fields: [Setting; 18] = {
        let mut values = [Setting::default(); 18];
        values[0] = Setting {
            page: wide_ptr!("Member"),
            path: c"role".as_ptr().cast_mut(),
            label: wide_ptr!("Role"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: roles,
        };
        values[1] = Setting {
            page: wide_ptr!("Member"),
            path: c"size".as_ptr().cast_mut(),
            label: wide_ptr!("Stock"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
        values[2] = Setting {
            page: wide_ptr!("Member"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Actual width"),
            type_: POSITIVE,
            initial: m.width,
            min: 0.01f64,
            max: 1200.0f64,
            ..Default::default()
        };
        values[3] = Setting {
            page: wide_ptr!("Member"),
            path: c"depth".as_ptr().cast_mut(),
            label: wide_ptr!("Actual depth"),
            type_: POSITIVE,
            initial: m.depth,
            min: 0.01f64,
            max: 1200.0f64,
            ..Default::default()
        };
        values[4] = Setting {
            page: wide_ptr!("Member"),
            path: c"plies".as_ptr().cast_mut(),
            label: wide_ptr!("Plies"),
            type_: INTEGER,
            initial: fmax(1.0f64, m.plies as f64),
            min: 1.0f64,
            max: 12.0f64,
            ..Default::default()
        };
        values[5] = Setting {
            page: wide_ptr!("Member"),
            path: c"plumb".as_ptr().cast_mut(),
            label: wide_ptr!("Plumb cuts"),
            type_: CHECK_BOX,
            initial: m.plumb as i32 as f64,
            ..Default::default()
        };
        values[6] = Setting {
            page: wide_ptr!("Member"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Plan label"),
            type_: LABEL,
            ..Default::default()
        };
        values
    };
    let mut n: i32 = 7;
    let keep: bool = !m.parent.is_null() && (frame_retained(plan(), m.group, m.parent) as i32) != 0;
    let mut owner: [i8; 512] = [0; 512];
    if !m.parent.is_null() {
        if m.group == FRAME_FLOOR || m.group == FRAME_CEILING {
            format_utf8!(
                ((&raw mut owner) as *mut i8),
                size_of::<[i8; 512]>(),
                c"%s platform of %.400s".as_ptr().cast_mut(),
                (if ((m).group == FRAME_FLOOR) {
                    c"Floor".as_ptr().cast_mut()
                } else {
                    c"Ceiling".as_ptr().cast_mut()
                }),
                text((m).parent, c"name".as_ptr().cast_mut())
            );
        } else {
            strcpy(
                &raw mut owner as *mut i8,
                if m.group == FRAME_WALL {
                    c"Wall framing".as_ptr().cast_mut()
                } else {
                    c"Roof plane framing".as_ptr().cast_mut()
                },
            );
        }
        setbool(draft, c"_retainAssembly".as_ptr().cast_mut(), keep);
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Member"),
            path: c"_source".as_ptr().cast_mut(),
            label: wide_ptr!("Built from"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut owner as *mut i8,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Member"),
            path: c"_retainAssembly".as_ptr().cast_mut(),
            label: wide_ptr!("Retain Framing"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Position"),
        path: c"ax".as_ptr().cast_mut(),
        label: if (vertical as i32) != 0 {
            wide_ptr!("X")
        } else {
            wide_ptr!("Start X")
        },
        type_: DISTANCE,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Position"),
        path: c"az".as_ptr().cast_mut(),
        label: if (vertical as i32) != 0 {
            wide_ptr!("Y")
        } else {
            wide_ptr!("Start Y")
        },
        type_: DISTANCE,
        ..Default::default()
    };
    if vertical {
        setnum(
            draft,
            c"bottom".as_ptr().cast_mut(),
            fmin(m.a.y, m.b.y) - base,
        );
        setnum(draft, c"_height".as_ptr().cast_mut(), fabs(m.b.y - m.a.y));
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom above floor"),
            type_: DISTANCE,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"_height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 0.1f64,
            max: 1000000.0f64,
            ..Default::default()
        };
    } else {
        setnum(draft, c"_length".as_ptr().cast_mut(), run0);
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"ay".as_ptr().cast_mut(),
            label: wide_ptr!("Start top above floor"),
            type_: DISTANCE,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"bx".as_ptr().cast_mut(),
            label: wide_ptr!("End X"),
            type_: DISTANCE,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"bz".as_ptr().cast_mut(),
            label: wide_ptr!("End Y"),
            type_: DISTANCE,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"by".as_ptr().cast_mut(),
            label: wide_ptr!("End top above floor"),
            type_: DISTANCE,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Plan length"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 1.0f64,
            max: 1000000.0f64,
            ..Default::default()
        };
        if m.parent.is_null() {
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Position"),
                path: c"follow".as_ptr().cast_mut(),
                label: wide_ptr!("Follow"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"=Fixed|platform=Floor or ceiling|roof=Roof"
                    .as_ptr()
                    .cast_mut(),
                ..Default::default()
            };
        }
    }
    if !m.parent.is_null() {
        let note: *mut i8 = if (keep as i32) != 0 && (frame_auto(plan(), m.group) as i32) != 0 {
            c"Uncheck Retain Framing to restore automatic framing."
                .as_ptr()
                .cast_mut()
        } else {
            (if (keep as i32) != 0 {
                c"Kept during rebuilds".as_ptr().cast_mut()
            } else {
                (if o == app().preview_member.get() {
                    c"Editing retains the assembly".as_ptr().cast_mut()
                } else {
                    c"Rebuilding replaces this member unless retained."
                        .as_ptr()
                        .cast_mut()
                })
            })
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"_state".as_ptr().cast_mut(),
            label: wide_ptr!("Framing"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: note,
            ..Default::default()
        };
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Framing Member Specification"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: n,
        on_edit: Some(member_edited),
        ..Default::default()
    };
    let mut edit: MemberEdit = MemberEdit {
        ui: &raw mut ui,
        original: m,
        previous: copy(draft),
        vertical: vertical,
    };
    ui.context = &raw mut edit as *mut c_void;
    let initial: u64 = json_stamp(0u64, draft);
    if inspect_settings(&raw mut ui) {
        let mut result: Timber = Timber::default();
        if !member_values(&raw mut edit, draft, edit.previous, &raw mut result) {
            changed(false);
        } else if json_stamp(0u64, draft) != initial {
            let live: bool = o == app().preview_member.get();
            let retain: bool = flag(draft, c"_retainAssembly".as_ptr().cast_mut());
            if (keep as i32) != 0 && !retain && (frame_auto(plan(), m.group) as i32) != 0 {
                select_one(null_mut::<Json>());
                changed(retain_frame(plan(), m.group, m.parent, false));
            } else if (live as i32) != 0 && (!selected(o) || !resolve_frame_edit()) {
                changed(false);
            } else if !live
                && !m.parent.is_null()
                && (keep as i32) != (retain as i32)
                && !set_retained(plan(), m.group, m.parent, retain)
            {
                changed(false);
            } else {
                if live {
                    o = app().sel.get();
                }
                if m.parent.is_null() {
                    if (*text(draft, c"follow".as_ptr().cast_mut())) != 0 {
                        setstr(
                            o,
                            c"follow".as_ptr().cast_mut(),
                            text(draft, c"follow".as_ptr().cast_mut()),
                        );
                    } else {
                        unset(o, c"follow".as_ptr().cast_mut());
                    }
                }
                changed(
                    (write_timber(plan(), &raw mut result, o)
                        != (null_mut::<c_void>() as *mut Json)),
                );
            }
        } else if visiting_specs() {
            changed(true);
        }
    }
    drop(edit.previous);
    drop(roles);
    drop(draft);
    return true;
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
        let mut nodes = [Json::default(), Json::default(), Json::default()];
        let base = nodes.as_mut_ptr();
        let mut items: Vec<FrameTarget> = (0..3)
            .rev()
            .map(|i| FrameTarget {
                // SAFETY: indexes stay inside `nodes`.
                parent: unsafe { base.add(i) },
                mask: i as u32,
                ..Default::default()
            })
            .collect();
        items.sort_unstable_by_key(target_key);
        let mut selection = FrameSelection {
            items: items.as_mut_ptr(),
            n: 3,
        };
        // SAFETY: `selection` borrows `items`, which outlives these calls.
        unsafe {
            let hit = find_target(&raw mut selection, base.add(1));
            assert!(!hit.is_null());
            assert_eq!((*hit).mask, 1);
            assert!(find_target(&raw mut selection, null_mut()).is_null());
            let mut other = Json::default();
            assert!(find_target(&raw mut selection, &raw mut other).is_null());
            selection.n = 0;
            assert!(find_target(&raw mut selection, base).is_null());
        }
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
