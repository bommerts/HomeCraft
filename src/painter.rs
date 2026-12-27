use crate::*;

pub(crate) fn material_scope(state: PlanRef<'_>, edit: bool) -> &std::ffi::CStr {
    let scope = state.text(if edit { c"adjustScope" } else { c"scope" });
    if !scope.is_empty() {
        scope
    } else if edit {
        c"plan"
    } else {
        c"component"
    }
}

use std::cmp::Ordering;
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString},
    rc::Rc,
};
fn painter_settings(mut prefs: PlanEdit<'_>) -> PlanEdit<'_> {
    if prefs.view().field(c"materials").kind() != OBJECT {
        prefs.replace_object(c"materials");
    }
    prefs.into_field(c"materials")
}

/// # Safety
/// The editor owns its preferences. Do not dispatch messages or borrow
/// the same preference root again in the callback.
unsafe fn with_painter<R>(edit: impl for<'a> FnOnce(PlanEdit<'a>) -> R) -> R {
    edit(painter_settings(unsafe {
        PlanEdit::from_raw(app().prefs.get())
    }))
}

pub(crate) fn current_paint<'a>(sources: FinishSources<'a>, state: PlanRef<'_>) -> PlanRef<'a> {
    let value = state.field(c"material");
    if !value.is_null() && value.kind() == NIL {
        return PlanRef::empty();
    }
    let selected = sources.material(value.as_text());
    if selected.is_null() {
        sources.material(c"paint-white")
    } else {
        selected
    }
}

/// # Safety
/// The returned entry belongs to a live drawing, library or catalog.
/// Use it only on the editor thread before the next edit or message.
#[no_mangle]
pub unsafe extern "C" fn paint_current() -> *mut Json {
    if !on_editor_thread() {
        return null_mut();
    }
    // SAFETY: these distinct trees are held for a synchronous lookup.
    unsafe {
        with_painter(|state| {
            with_finish_sources(|sources| current_paint(sources, state.view()).as_ptr().cast_mut())
        })
    }
}

fn activate_material(mut state: PlanEdit<'_>, material: Option<&CStr>) {
    let Some(key) = material else {
        state.set_null(c"material");
        return;
    };
    state.set_text(c"material", key);
    let mut recent = state.require_array(c"recent");
    let mut remaining = 11;
    recent.retain_rows(|row| {
        if row.as_text() == key || remaining == 0 {
            return false;
        }
        remaining -= 1;
        true
    });
    recent.insert_owned(0, json::Owned::text(key));
}

/// # Safety
/// Only the editor thread can change tools or save preferences. Use a
/// detached key because both operations may enter other commands.
pub(crate) unsafe fn select_paint(key: Option<CString>) {
    unsafe {
        with_painter(|state| activate_material(state, key.as_deref()));
        preferences_save();
        set_tool(PAINT_TOOL);
    }
}

/// # Safety
/// The material must be null or a live catalog entry on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn paint_activate(mat: *mut Json) {
    if !on_editor_thread() {
        return;
    }
    let key = (!mat.is_null()).then(|| unsafe { PlanRef::from_raw(mat) }.id().to_owned());
    unsafe { select_paint(key) };
}

unsafe fn change_scope(scope: &CStr) {
    let key = if app().variant.get() == PAINT_EDIT {
        c"adjustScope"
    } else {
        c"scope"
    };
    unsafe { with_painter(|mut state| state.set_text(key, scope)) };
    if app().tool.get() != PAINT_TOOL || app().variant.get() == PAINT_PICK {
        unsafe { set_tool(PAINT_TOOL) };
    }
    unsafe { refresh_painter() };
}

/// # Safety
/// Supply a terminated scope on the desktop thread. The text can be a
/// field of the preferences that this operation updates.
#[no_mangle]
pub unsafe extern "C" fn material_set_scope(scope: *mut i8) {
    if !on_editor_thread() || scope.is_null() {
        return;
    }
    let key = unsafe { CStr::from_ptr(scope) }.to_owned();
    unsafe { change_scope(&key) };
}

/// The text of a slot buffer. A buffer without a terminator ends at its size.
fn slot_text(slot: &[i8; 128]) -> impl Iterator<Item = u8> + '_ {
    slot.iter().map(|&c| c as u8).take_while(|&c| c != 0)
}

/// The side of a wall face slot, such as `left` or `right@2`.
fn wall_face(slot: &[i8; 128]) -> Option<&'static [u8]> {
    let sides: [&'static [u8]; 2] = [b"left", b"right"];
    sides.into_iter().find(|side| {
        let mut text = slot_text(slot);
        side.iter().all(|&c| text.next() == Some(c)) && matches!(text.next(), None | Some(b'@'))
    })
}

fn wall_side(slot: &[i8; 128]) -> bool {
    wall_face(slot).is_some()
}

fn room_slot(slot: &[i8; 128]) -> bool {
    slot_text(slot).eq(*b"floor") || slot_text(slot).eq(*b"ceiling")
}

/// Bytewise slot order. Every face on one side of a wall sorts as that side.
fn slot_order(x: &[i8; 128], y: &[i8; 128]) -> Ordering {
    match (wall_face(x), wall_face(y)) {
        (Some(a), Some(b)) => a.cmp(b),
        (Some(a), None) => a.iter().copied().cmp(slot_text(y)),
        (None, Some(b)) => slot_text(x).cmp(b.iter().copied()),
        (None, None) => slot_text(x).cmp(slot_text(y)),
    }
}

/// The identity of a painted surface: level, owner, slot, and the room for
/// room surfaces and wall faces. Addresses only group hits within one plan.
fn paint_order(x: &PaintHit, y: &PaintHit) -> Ordering {
    (x.level as usize)
        .cmp(&(y.level as usize))
        .then_with(|| (x.owner as usize).cmp(&(y.owner as usize)))
        .then_with(|| slot_order(&x.slot, &y.slot))
        .then_with(|| {
            if x.owner.is_null() || wall_side(&x.slot) {
                x.room.cmp(&y.room)
            } else {
                Ordering::Equal
            }
        })
}

/// Sort the hits and move one of each surface to the front, preferring a hit
/// with a known source finish. Returns the number of distinct surfaces.
fn distinct_hits(items: &mut [PaintHit]) -> usize {
    if items.len() < 2 {
        return items.len();
    }
    crt_sort(items, paint_order);
    let mut n = 1;
    for i in 1..items.len() {
        let item = items[i];
        if paint_order(&items[n - 1], &item).is_ne() {
            items[n] = item;
            n += 1;
        } else if items[n - 1].source.is_null() && !item.source.is_null() {
            items[n - 1].source = item.source;
        }
    }
    n
}

fn opening_finish(opening: PlanRef<'_>, wall: PlanRef<'_>, point: V) -> [i8; 128] {
    let mulled = opening.field(c"mulled");
    if wall.is_null() || mulled.is_null() {
        return fixed_text(if opening.is(c"kind", c"door") {
            c"leaf"
        } else {
            c"frame"
        });
    }
    let x = dot(sub(point, wall.point(c"a")), unit(wall.direction())) - opening.num(c"offset")
        + opening.num(c"width") * 0.5;
    for (i, part) in mulled.field(c"components").children().enumerate() {
        let dx = x - part.num(c"x");
        if dx < 0. || dx > part.num(c"width") {
            continue;
        }
        let face = if part.is(c"kind", c"door") {
            "leaf"
        } else {
            "frame"
        };
        let name = format!("c{i}:{face}");
        let mut slot = [0; 128];
        for (dest, byte) in slot.iter_mut().zip(name.bytes()) {
            *dest = byte as i8;
        }
        return slot;
    }
    fixed_text(c"frame")
}

fn fixed_finish(group: &CStr, item: PlanRef<'_>) -> Option<&'static CStr> {
    Some(match group.to_bytes() {
        b"moldingPolylines" => c"molding",
        b"countertops" => c"countertop",
        b"backsplashes" => c"backsplash",
        b"decks" if item.is(c"kind", c"patio") => c"surface",
        b"decks" => c"decking",
        b"stairs" => c"tread",
        b"beams" => c"body",
        b"wallRegions" => c"face",
        b"dormers" => c"walls",
        b"skylights" => c"frame",
        b"roofPlanes" | b"slabs" | b"paved" | b"piers" => c"surface",
        _ => return None,
    })
}

/// # Safety
/// The level, selected item and detected faces belong to the current plan.
/// The output may be uninitialized but must have room for one complete hit.
#[no_mangle]
pub unsafe extern "C" fn paint_target(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    pos: V,
    picked: *mut Json,
    hit: *mut PaintHit,
) -> bool {
    if level.is_null() || faces.is_null() || hit.is_null() {
        return false;
    }
    // SAFETY: the caller pins this drawing during the synchronous lookup.
    let faces = unsafe { FaceView::from_raw(faces) };
    let mut result = PaintHit {
        owner: picked,
        level,
        at: pos,
        room: faces.room_at(pos),
        ..Default::default()
    };
    let ok = unsafe { target_slot(p, faces, &mut result) };
    // SAFETY: the caller supplied one writable record. No reference to
    // potentially uninitialized caller storage is needed.
    unsafe {
        hit.write(result);
    }
    ok
}

unsafe fn target_slot(p: *mut Json, faces: FaceView<'_>, hit: &mut PaintHit) -> bool {
    let picked = hit.owner;
    let pos = hit.at;
    let item = unsafe { PlanRef::from_raw(picked) };
    let group = unsafe { CStr::from_ptr(entity_group(p, picked)) };
    let left_of = |wall: PlanRef<'_>| cross(wall.direction(), sub(pos, wall.point(c"a"))) >= 0.;
    match group.to_bytes() {
        b"walls" => {
            if item.is(c"kind", c"divider") {
                return false;
            }
            let left = left_of(item);
            hit.room = nearest_room(faces.edges(), picked, left, pos);
            match item.text(c"kind").to_bytes() {
                b"deck-railing" => hit.slot = fixed_text(c"railing"),
                b"railing" => hit.slot = fixed_text(c"rail"),
                _ => unsafe {
                    wall_finish_slot(faces, picked, left, hit.room, &mut hit.slot);
                },
            }
        }
        b"objects" => {
            let definition =
                catalog_definition(unsafe { PlanRef::from_raw(scene_library().data) }, item);
            let slot = if !unsafe { cabinet_type(picked) }.is_null() {
                if unsafe { cabinet(p, picked) }.top {
                    c"countertop-run"
                } else {
                    c"door"
                }
            } else {
                definition.field(c"slots").at(0).key().unwrap_or(c"body")
            };
            hit.slot = fixed_text(slot);
            hit.room = faces.room_at(item.xy());
        }
        b"openings" => {
            let wall = unsafe { PlanRef::from_raw(host(p, picked)) };
            if !wall.is_null() {
                hit.room =
                    nearest_room(faces.edges(), wall.as_ptr().cast_mut(), left_of(wall), pos);
            }
            hit.slot = opening_finish(item, wall, pos);
        }
        b"mepRuns" => {
            let run = unsafe { PlanRef::from_raw(run_info(picked)) };
            hit.slot = fixed_text(if run.is(c"family", c"duct") {
                c"duct"
            } else {
                c"pipe"
            });
        }
        b"countertops" if item.flag(c"hole") => return false,
        _ => {
            if let Some(key) = fixed_finish(group, item) {
                hit.slot = fixed_text(key);
            } else {
                if group == c"roomTags" {
                    hit.room = faces.room_at(item.point(c"at"));
                }
                let Some(room) = faces.room(hit.room) else {
                    return false;
                };
                hit.owner = room.tag;
                let ceiling =
                    unsafe { with_painter(|state| state.view().is(c"roomSlot", c"ceiling")) };
                hit.slot = fixed_text(if ceiling { c"ceiling" } else { c"floor" });
            }
        }
    }
    hit.slot[0] != 0
}

// The plan, hit nodes and library must stay live and unchanged during the
// borrow. In particular the return value cannot refer to a copy of the hit.
unsafe fn shown_id(p: *mut Json, hit: &PaintHit) -> &CStr {
    let slot = fixed_cstr(&hit.slot);
    // SAFETY: the caller pins the scene and hit owner through this borrow.
    let (lookup, owner) = unsafe { (SurfaceLookup::active(p), PlanRef::from_raw(hit.owner)) };
    let name = lookup.override_for(owner, slot);
    if !name.is_empty() {
        return name;
    }
    if hit.owner.is_null() && slot == c"ground" {
        return c"ground-grass";
    }
    if !hit.source.is_null() {
        return unsafe { PlanRef::from_raw(hit.source) }.id();
    }
    lookup.default_for(owner, slot)
}

#[no_mangle]
pub unsafe extern "C" fn shown_material(p: *mut Json, hit: PaintHit) -> *mut Json {
    unsafe { catalog_material(p, shown_id(p, &hit).as_ptr().cast_mut()) }
}

unsafe extern "C" fn note_surface(ctx: *mut c_void, _: V3, _: V3, _: V3, rgb: u32) {
    // SAFETY: the synchronous visitor has exclusive use of this book.
    if let Some(book) = unsafe { SceneBook::borrow(ctx.cast()) } {
        book.mark_used(rgb);
    }
}

/* Only surfaces which actually produced geometry enter the paint index. */

#[no_mangle]
pub unsafe extern "C" fn surface_index(p: *mut Json, only_level: *mut Json) -> MaterialBook {
    indexed_surfaces(p, only_level).into_raw()
}

pub(crate) unsafe fn indexed_surfaces(p: *mut Json, only_level: *mut Json) -> SceneBook {
    let mut book = SceneBook::default();
    let raw = book.as_mut_ptr();
    let mut s: Scene = Scene {
        lib: scene_library(),
        plan: p,
        triangle: Triangle::new(note_surface),
        user: raw.cast(),
        ceilings: true,
        only_level: if !only_level.is_null() {
            id(only_level)
        } else {
            null_mut::<i8>()
        },
        glass: Triangle::new(note_surface),
        book: raw,
        ..Default::default()
    };
    scene_build(&raw mut s);
    return book;
}

fn assign_override(mut materials: PlanEdit<'_>, key: &CStr, value: Option<&CStr>) -> bool {
    if materials.view().kind() != OBJECT {
        return false;
    }
    if let Some(value) = value {
        if materials.view().is(key, value) {
            return false;
        }
        materials.set_text(key, value);
    } else {
        if materials.view().field(key).is_null() {
            return false;
        }
        materials.unset(key);
    }
    true
}

unsafe fn ensure_room(
    p: *mut Json,
    level: *mut Json,
    faces: &mut DetectedFaces,
    room: i32,
) -> *mut Json {
    let Some(record) = faces.rooms().get(room as usize) else {
        return null_mut();
    };
    if !record.tag.is_null() {
        return record.tag;
    }
    let at = record.label;
    // SAFETY: the current plan owns the level. The new tag has no aliases
    // through this freshly detected graph until set_tag publishes it.
    unsafe {
        let tag = create(p, c"roomTags".as_ptr().cast_mut(), id(level));
        if !tag.is_null() {
            setpt(tag, c"at".as_ptr().cast_mut(), at);
            faces.set_tag(room as usize, &mut PlanEdit::from_raw(tag));
        }
        tag
    }
}

unsafe fn write_target(
    p: *mut Json,
    mut faces: Option<&mut DetectedFaces>,
    mut hit: PaintHit,
    value: Option<&CStr>,
) -> bool {
    if hit.owner.is_null() {
        let Some(faces) = faces.as_deref_mut() else {
            return false;
        };
        if let Some(room) = faces.rooms().get(hit.room as usize) {
            hit.owner = room.tag;
        }
        if hit.owner.is_null() && value.is_some() {
            hit.owner = unsafe { ensure_room(p, hit.level, faces, hit.room) };
        }
    }
    if hit.owner.is_null() || fixed_cstr(&hit.slot).is_empty() {
        return false;
    }
    let owner = unsafe { PlanRef::from_raw(hit.owner) };
    if owner.id().is_empty() {
        return false;
    }
    let counter = match fixed_cstr(&hit.slot).to_bytes() {
        b"countertop-run" => Some(c"countertop"),
        b"backsplash-run" => Some(c"backsplash"),
        _ => None,
    };
    if let Some(key) = counter {
        // SAFETY: the cabinet is from this plan. Only the independent
        // replacement ID is borrowed through this operation.
        if !unsafe { cabinet_type(hit.owner) }.is_null() {
            return unsafe {
                change_counter_finish(
                    p,
                    hit.owner,
                    key.as_ptr().cast_mut(),
                    value.map_or(null_mut(), |s| s.as_ptr().cast_mut()),
                )
            };
        }
    }
    if wall_side(&hit.slot) {
        let Some(faces) = faces else {
            return false;
        };
        let left = hit.slot[0] == b'l' as i8;
        // SAFETY: these room tags come from this floor. A shared wall
        // may need a new room tag before its face can be named.
        unsafe {
            if !wall_finish_slot(
                FaceView::detected(faces),
                hit.owner,
                left,
                hit.room,
                &mut hit.slot,
            ) && (value.is_none()
                || ensure_room(p, hit.level, faces, hit.room).is_null()
                || !wall_finish_slot(
                    FaceView::detected(faces),
                    hit.owner,
                    left,
                    hit.room,
                    &mut hit.slot,
                ))
            {
                return false;
            }
        }
    }
    let Some(key) = paint_key(owner.id(), fixed_cstr(&hit.slot)) else {
        return false;
    };
    // SAFETY: all source text has been copied before editing the overrides.
    let materials =
        unsafe { PlanEdit::from_raw(ensure(p, c"materials".as_ptr().cast_mut(), OBJECT)) };
    assign_override(materials, &key, value)
}

fn connected(w: PlanRef<'_>, wall: PlanRef<'_>) -> bool {
    let a: V = w.point(c"a");
    let b: V = w.point(c"b");
    let x: V = wall.point(c"a");
    let y: V = wall.point(c"b");
    return dist(a, x) < 0.01f64
        || dist(a, y) < 0.01f64
        || dist(b, x) < 0.01f64
        || dist(b, y) < 0.01f64;
}

const PAINT_LIMIT: usize = 131072;

#[derive(Default)]
struct PaintTargets {
    items: Vec<PaintHit>,
    limited: bool,
}

impl PaintTargets {
    fn add(&mut self, mut hit: PaintHit, source: impl FnOnce(PaintHit) -> *mut Json) {
        let slot = fixed_cstr(&hit.slot);
        if hit.level.is_null()
            || slot.is_empty()
            || (hit.owner.is_null() && hit.room < 0 && slot != c"ground")
        {
            return;
        }
        if self.items.len() >= PAINT_LIMIT || self.items.try_reserve(1).is_err() {
            self.limited = true;
            return;
        }
        if hit.source.is_null() {
            hit.source = source(hit);
        }
        self.items.push(hit);
    }

    fn deduplicate(&mut self) {
        let n = distinct_hits(&mut self.items);
        self.items.truncate(n);
    }

    fn contains(&self, hit: &PaintHit) -> bool {
        contains_hit(&self.items, hit)
    }
}

fn contains_hit(items: &[PaintHit], hit: &PaintHit) -> bool {
    crt_search(items, |item| paint_order(hit, item)).is_some()
}

/// Frozen after construction. Windows receives only a read-only header
/// while a plan redraw keeps the underlying Rust storage alive.
#[derive(Default)]
pub(crate) struct PaintPreview {
    targets: PaintTargets,
    header: PaintSet,
}

impl PaintPreview {
    fn new(targets: PaintTargets) -> Self {
        let n = targets.items.len() as i32;
        let header = PaintSet {
            items: if n == 0 {
                null_mut()
            } else {
                targets.items.as_ptr().cast_mut()
            },
            n,
            capacity: n,
            limited: targets.limited,
        };
        Self { targets, header }
    }

    pub(crate) fn items(&self) -> &[PaintHit] {
        &self.targets.items
    }
    pub(crate) fn limited(&self) -> bool {
        self.targets.limited
    }
    pub(crate) fn contains(&self, hit: &PaintHit) -> bool {
        self.targets.contains(hit)
    }
}

fn same_run(w: PlanRef<'_>, t: PlanRef<'_>) -> bool {
    fn kind(wall: PlanRef<'_>) -> &CStr {
        let kind = wall.text(c"kind");
        if kind.is_empty() {
            c"wall"
        } else {
            kind
        }
    }
    let u = unit(w.direction());
    !w.same_node(t)
        && t.is(c"levelId", w.text(c"levelId"))
        && kind(w) == kind(t)
        && t.is(c"typeId", w.text(c"typeId"))
        && (w.num(c"thickness") - t.num(c"thickness")).abs() < 0.01
        && cross(u, unit(t.direction())).abs() < 0.001
        && cross(u, sub(t.point(c"a"), w.point(c"a"))).abs() < 0.5
        && cross(u, sub(t.point(c"b"), w.point(c"a"))).abs() < 0.5
}

fn run_walls<'a>(walls: PlanRef<'a>, start: PlanRef<'a>) -> Vec<PlanRef<'a>> {
    let mut remaining: Vec<_> = walls
        .children()
        .filter(|&item| same_run(start, item))
        .collect();
    let mut run = vec![start];
    let mut i = 0;
    while let Some(&wall) = run.get(i) {
        remaining.retain(|&candidate| {
            if !connected(candidate, wall) {
                return true;
            }
            run.push(candidate);
            false
        });
        i += 1;
    }
    run
}

unsafe fn add_paint(p: *mut Json, set: &mut PaintTargets, hit: PaintHit) {
    // SAFETY: the caller supplies a hit belonging to the live drawing.
    set.add(hit, |h| unsafe { shown_material(p, h) });
}

unsafe fn continued(
    p: *mut Json,
    faces: FaceView<'_>,
    hit: PaintHit,
    before: &CStr,
    set: &mut PaintTargets,
) {
    let start = unsafe { PlanRef::from_raw(hit.owner) };
    let walls = unsafe { PlanRef::from_raw(p) }.field(c"walls");
    for t in run_walls(walls, start).into_iter().skip(1) {
        let wall = t.as_ptr().cast_mut();
        let left = (dot(start.direction(), t.direction()) >= 0.) == (hit.slot[0] == b'l' as i8);
        let mut found = false;
        let adjacent = faces.edges().iter().filter(|e| e.wall == wall).any(|e| {
            found = true;
            (if left { e.left } else { e.right }) == hit.room
        });
        if !adjacent && (found || hit.room != -1) {
            continue;
        }
        let mut other = PaintHit {
            owner: wall,
            level: hit.level,
            room: hit.room,
            ..Default::default()
        };
        // SAFETY: the run and room tags belong to this detected floor.
        unsafe {
            wall_finish_slot(faces, wall, left, hit.room, &mut other.slot);
            if shown_id(p, &other) == before {
                add_paint(p, set, other);
            }
        }
    }
}

unsafe fn belongs_to(faces: FaceView<'_>, finish: &FinishRef, room: i32) -> bool {
    if room < 0 {
        return false;
    }
    if finish.room >= 0 {
        return finish.room == room;
    }
    let owner = unsafe { PlanRef::from_raw(finish.owner) };
    if !owner.field(c"wallId").is_null() {
        return faces.edges().iter().any(|e| {
            // SAFETY: all stretches reference walls from this plan.
            let wall = unsafe { PlanRef::from_raw(e.wall) };
            if !owner.is(c"wallId", wall.id()) {
                return false;
            }
            let point = wall.along(owner.num(c"offset"));
            dist(point, closest(point, e.a, e.b)) < 0.01 && (e.left == room || e.right == room)
        });
    }
    !owner.field(c"x").is_null() && faces.room_at(owner.xy()) == room
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PaintScope {
    Plan,
    Floor,
    Room,
    Object,
    Component,
}

impl PaintScope {
    fn parse(name: &CStr) -> Self {
        match name.to_bytes() {
            b"plan" => Self::Plan,
            b"floor" => Self::Floor,
            b"room" => Self::Room,
            b"object" => Self::Object,
            _ => Self::Component,
        }
    }

    fn accepts(self, hit: &PaintHit, candidate: &PaintHit, matching: bool, same: bool) -> bool {
        match self {
            Self::Plan | Self::Floor => same,
            Self::Room if !matching && wall_side(&hit.slot) => wall_side(&candidate.slot),
            Self::Room if !matching && room_slot(&hit.slot) => {
                fixed_cstr(&hit.slot) == fixed_cstr(&candidate.slot)
            }
            Self::Room => same,
            Self::Object | Self::Component => {
                candidate.owner == hit.owner
                    && (!hit.owner.is_null() || candidate.room == hit.room)
                    && (!matching || same)
                    && !(wall_side(&hit.slot) && wall_side(&candidate.slot))
            }
        }
    }
}

fn indexed_hit(table: MaterialTable<'_>, r: &FinishRef) -> PaintHit {
    PaintHit {
        owner: r.owner,
        level: r.level,
        room: r.room,
        molding: r.molding,
        source: table.definition(r.map),
        slot: r.slot,
        ..Default::default()
    }
}

fn ground_hit(level: *mut Json) -> PaintHit {
    PaintHit {
        level,
        room: -1,
        slot: fixed_text(c"ground"),
        ..Default::default()
    }
}

/// Collect everything before the first write, including the original
/// material used for tinting. The index can be shared by successive picks
/// for the same plan revision. It is never mutated during a visit.
unsafe fn collect_paint(
    p: *mut Json,
    hit: PaintHit,
    scope: PaintScope,
    matching: bool,
    before: &CStr,
    index: Option<&SceneBook>,
) -> PaintTargets {
    let mut out = PaintTargets::default();
    let face = wall_side(&hit.slot);
    if !hit.level.is_null() && hit.slot[0] != 0 {
        unsafe {
            add_paint(p, &mut out, hit);
        }
        if hit.owner.is_null() && fixed_cstr(&hit.slot) == c"ground" {
            return out;
        }
    }
    if scope == PaintScope::Component && !face {
        return out;
    }
    let whole = scope == PaintScope::Plan;
    let need = matches!(
        scope,
        PaintScope::Plan | PaintScope::Floor | PaintScope::Object
    ) || (scope == PaintScope::Room && hit.room >= 0);
    let local = if need && index.is_none() {
        // SAFETY: the caller keeps the plan and filter level live while the
        // synchronous scene builder gathers finishes.
        Some(unsafe { indexed_surfaces(p, if whole { null_mut() } else { hit.level }) })
    } else {
        None
    };
    let table = if let Some(book) = index.or(local.as_ref()).filter(|_| need) {
        out.limited = book.limited();
        book.table()
    } else {
        MaterialTable::default()
    };
    let plan = unsafe { PlanRef::from_raw(p) };
    for level in plan.field(c"levels").children() {
        let l = level.as_ptr().cast_mut();
        if out.limited || (!whole && l != hit.level) {
            continue;
        }
        let detected = DetectedFaces::new(plan, level.id());
        let faces = FaceView::detected(&detected);
        out.limited |= detected.limited();
        if face && matches!(scope, PaintScope::Component | PaintScope::Object) {
            unsafe {
                continued(p, faces, hit, before, &mut out);
            }
            if scope == PaintScope::Object {
                let left = hit.slot[0] != b'l' as i8;
                let mut opposite = PaintHit {
                    source: null_mut(),
                    room: nearest_room(faces.edges(), hit.owner, left, hit.at),
                    ..hit
                };
                unsafe {
                    wall_finish_slot(faces, hit.owner, left, opposite.room, &mut opposite.slot);
                    if !matching || shown_id(p, &opposite) == before {
                        add_paint(p, &mut out, opposite);
                    }
                }
            }
        }
        for finish in table.finishes.iter().filter(|f| f.used && f.level == l) {
            let mut candidate = indexed_hit(table, finish);
            let side = wall_side(&candidate.slot);
            let same = if candidate.source.is_null() {
                (unsafe { shown_id(p, &candidate) }) == before
            } else {
                unsafe { PlanRef::from_raw(candidate.source) }.id() == before
            };
            if !scope.accepts(&hit, &candidate, matching, same) {
                continue;
            }
            let left = candidate.slot[0] == b'l' as i8;
            if side && !several_rooms(faces.edges(), candidate.owner, left) {
                let owner = unsafe { PlanRef::from_raw(candidate.owner) };
                candidate.room =
                    nearest_room(faces.edges(), candidate.owner, left, owner.point(c"a"));
            }
            if scope == PaintScope::Room {
                let belongs = if side {
                    candidate.room == hit.room
                } else {
                    unsafe { belongs_to(faces, finish, hit.room) }
                };
                if !belongs {
                    continue;
                }
            }
            unsafe {
                add_paint(p, &mut out, candidate);
            }
        }
    }
    if whole {
        let ground = plan.field(c"materials").text(c"ground");
        let ground = if ground.is_empty() {
            c"ground-grass"
        } else {
            ground
        };
        if before == ground {
            unsafe {
                add_paint(p, &mut out, ground_hit(site_floor(p)));
            }
        }
    }
    out.deduplicate();
    out
}

fn rewrite_overrides(
    mut entries: PlanEdit<'_>,
    matches: impl Fn(&CStr) -> bool,
    replacement: Option<&CStr>,
) -> i32 {
    let mut changed = 0;
    for i in (0..entries.view().count()).rev() {
        let entry = entries.view().at(i);
        if !matches(entry.as_text()) {
            continue;
        }
        if let Some(value) = replacement {
            let Some(key) = entry.key().map(CStr::to_owned) else {
                continue;
            };
            entries.set_text(&key, value);
        } else {
            entries.remove(i);
        }
        changed += 1;
    }
    changed
}

unsafe fn apply_paint(
    p: *mut Json,
    set: &PaintTargets,
    paint: *mut Json,
    blend: bool,
    replace: Option<&CStr>,
) -> i32 {
    if set.limited {
        return -1;
    }
    let paint_def = unsafe { PlanRef::from_raw(paint) };
    let chosen = (!paint_def.is_null()).then(|| paint_def.id().to_owned());
    let tint = blend && chosen.is_some() && paint_def.text(c"texture").is_empty();
    if chosen.is_some() && !unsafe { catalog_install(p, paint) } {
        return -1;
    }

    // Decode each distinct source ID once, before writing assignments.
    // A material edit can replace the string behind a previous lookup.
    let mut ids = std::collections::HashMap::new();
    let mut blends = std::collections::HashMap::new();
    if tint {
        for hit in &set.items {
            if ids.contains_key(&hit.source) {
                continue;
            }
            let base = unsafe { PlanRef::from_raw(hit.source) };
            let key = base.id().to_owned();
            if !base.text(c"texture").is_empty() && !blends.contains_key(&key) {
                // SAFETY: current plan, source and paint are live and the
                // returned material belongs to the current drawing.
                let mixed = unsafe { PlanRef::from_raw(blend_material(p, hit.source, paint)) };
                if mixed.is_null() {
                    return -1;
                }
                blends.insert(key.clone(), mixed.id().to_owned());
            }
            ids.insert(hit.source, key);
        }
    }
    let mut total = 0;
    let mut level = null_mut();
    let mut faces = None;
    for &hit in &set.items {
        // Only room finishes and shared wall sides need room detection.
        if (hit.owner.is_null() || wall_side(&hit.slot)) && hit.level != level {
            level = hit.level;
            // SAFETY: each hit has a non-null level from this plan.
            faces = Some(DetectedFaces::new(
                unsafe { PlanRef::from_raw(p) },
                unsafe { PlanRef::from_raw(level) }.id(),
            ));
        }
        let value = ids
            .get(&hit.source)
            .and_then(|key| blends.get(key))
            .or(chosen.as_ref())
            .map(CString::as_c_str);
        let changed = if hit.owner.is_null() && fixed_cstr(&hit.slot) == c"ground" {
            let materials =
                unsafe { PlanEdit::from_raw(ensure(p, c"materials".as_ptr().cast_mut(), OBJECT)) };
            assign_override(materials, c"ground", value)
        } else {
            unsafe { write_target(p, faces.as_mut(), hit, value) }
        };
        total += i32::from(changed);
    }
    if let Some(before) = replace.filter(|id| !id.is_empty()) {
        let value = blends.get(before).or(chosen.as_ref());
        if value.map(CString::as_c_str) != Some(before) {
            // SAFETY: the old and new names above have independent storage.
            let entries = unsafe { PlanEdit::from_raw(get(p, c"materials".as_ptr().cast_mut())) };
            total += rewrite_overrides(entries, |id| id == before, value.map(CString::as_c_str));
        }
    }
    total
}

/// # Safety
/// The hit, plan and optional material must be live on the editing thread.
/// The scope is a terminated name. The hit's fixed-size slot is checked.
#[no_mangle]
pub unsafe extern "C" fn paint_apply(
    p: *mut Json,
    hit: PaintHit,
    scope: *mut i8,
    matching: bool,
    material: *mut Json,
    blend: bool,
) -> i32 {
    if hit.level.is_null() || fixed_cstr(&hit.slot).is_empty() || scope.is_null() {
        return 0;
    }
    let scope = PaintScope::parse(unsafe { CStr::from_ptr(scope) });
    unsafe { apply_scope(p, hit, scope, matching, material, blend) }
}

unsafe fn apply_scope(
    p: *mut Json,
    hit: PaintHit,
    scope: PaintScope,
    matching: bool,
    material: *mut Json,
    blend: bool,
) -> i32 {
    if hit.level.is_null() || fixed_cstr(&hit.slot).is_empty() {
        return 0;
    }
    let prior = unsafe { shown_id(p, &hit) }.to_owned();
    let set = unsafe { collect_paint(p, hit, scope, matching, &prior, None) };
    let replace = scope == PaintScope::Plan && fixed_cstr(&hit.slot) != c"ground";
    unsafe {
        apply_paint(
            p,
            &set,
            material,
            blend,
            replace.then_some(prior.as_c_str()),
        )
    }
}

/// # Safety
/// The drawing must be editable, the source name terminated, and the
/// optional new material readable throughout the operation.
#[no_mangle]
pub unsafe extern "C" fn replace_material(p: *mut Json, from: *mut i8, to: *mut Json) -> i32 {
    if from.is_null() {
        return 0;
    }
    let old = unsafe { CStr::from_ptr(from) }.to_owned();
    unsafe { replace_paint(p, &old, to) }
}

/// # Safety
/// The drawing is editable. The old key has independent storage and
/// the replacement is null or a live material in the active scene.
pub(crate) unsafe fn replace_paint(p: *mut Json, old: &CStr, to: *mut Json) -> i32 {
    if old.is_empty() || unsafe { PlanRef::from_raw(to) }.id() == old {
        return 0;
    }
    let set = unsafe { collect_paint(p, PaintHit::default(), PaintScope::Plan, true, old, None) };
    unsafe { apply_paint(p, &set, to, false, Some(old)) }
}

/// # Safety
/// The plan owns its editable material overrides. The selection and
/// replacement definition remain readable until their identifiers are copied.
#[no_mangle]
pub unsafe extern "C" fn merge_finishes(p: *mut Json, sources: *mut Json, keep: *mut Json) -> i32 {
    if keep.is_null() || sources.is_null() {
        return 0;
    }
    let sources = unsafe { PlanRef::from_raw(sources) };
    let names: std::collections::HashSet<_> = sources
        .children()
        .filter_map(|item| item.key().map(CStr::to_owned))
        .collect();
    if names.is_empty() {
        return 0;
    }
    let replacement = unsafe { PlanRef::from_raw(keep) }.id().to_owned();
    let book = unsafe { indexed_surfaces(p, null_mut()) };
    let mut all = PaintTargets {
        limited: book.limited(),
        ..Default::default()
    };
    let table = book.table();
    let moved: Vec<_> = table
        .maps
        .iter()
        .map(|m| names.contains(unsafe { PlanRef::from_raw(m.def) }.id()))
        .collect();
    for r in table.finishes {
        if r.used && moved.get(r.map as usize) == Some(&true) {
            unsafe {
                add_paint(p, &mut all, indexed_hit(table, r));
            }
        }
    }
    std::mem::drop(book);
    let plan = unsafe { PlanRef::from_raw(p) };
    if plan.field(c"materials").text(c"ground").is_empty() && names.contains(c"ground-grass") {
        unsafe {
            add_paint(p, &mut all, ground_hit(site_floor(p)));
        }
    }
    all.deduplicate();
    let n = unsafe { apply_paint(p, &all, keep, false, None) };
    if n < 0 {
        return -1;
    }
    let entries = unsafe { PlanEdit::from_raw(get(p, c"materials".as_ptr().cast_mut())) };
    n + rewrite_overrides(
        entries,
        |id| !id.is_empty() && names.contains(id),
        Some(&replacement),
    )
}

/// # Safety
/// A non-null header must describe an initialized, sorted array that remains
/// readable until return. The probe may refer to one of the same entries.
#[no_mangle]
pub unsafe extern "C" fn paint_contains(set: *mut PaintSet, hit: *mut PaintHit) -> bool {
    let (Some(set), Some(hit)) = (unsafe { set.as_ref() }, unsafe { hit.as_ref() }) else {
        return false;
    };
    if set.n <= 0
        || set.n > set.capacity
        || set.n as usize > PAINT_LIMIT
        || set.items.is_null()
        || !set.items.is_aligned()
    {
        return false;
    }
    // SAFETY: both the length and capacity have been checked. The caller
    // keeps this read-only prefix live for the synchronous search.
    contains_hit(
        unsafe { std::slice::from_raw_parts(set.items, set.n as usize) },
        hit,
    )
}

/// # Safety
/// The hit belongs to the live plan. The scope must be terminated.
#[no_mangle]
pub unsafe extern "C" fn paint_outside(p: *mut Json, hit: PaintHit, scope: *mut i8) -> i32 {
    if scope.is_null() || fixed_cstr(&hit.slot).is_empty() {
        return 0;
    }
    let scope = unsafe { CStr::from_ptr(scope) };
    if scope.is_empty() {
        return 0;
    }
    unsafe { outside_scope(p, hit, PaintScope::parse(scope)) }
}

unsafe fn outside_scope(p: *mut Json, hit: PaintHit, scope: PaintScope) -> i32 {
    if scope == PaintScope::Plan || fixed_cstr(&hit.slot).is_empty() {
        return 0;
    }
    let before = unsafe { shown_id(p, &hit) }.to_owned();
    let book = unsafe { indexed_surfaces(p, null_mut()) };
    let local = unsafe { collect_paint(p, hit, scope, true, &before, Some(&book)) };
    let all = unsafe {
        collect_paint(
            p,
            PaintHit::default(),
            PaintScope::Plan,
            true,
            &before,
            Some(&book),
        )
    };
    if local.limited || all.limited || book.limited() {
        return -1;
    }
    let overrides = unsafe { PlanRef::from_raw(p) }.field(c"materials");
    let mut outside = 0;
    let mut shown = 0;
    for q in &all.items {
        if !local.contains(q) {
            outside += 1;
        }
        let slot = fixed_cstr(&q.slot);
        if q.owner.is_null() {
            if slot == c"ground" && overrides.is(c"ground", &before) {
                shown += 1;
            }
        } else {
            let owner = unsafe { PlanRef::from_raw(q.owner) };
            if let Some(key) = paint_key(owner.id(), slot) {
                if overrides.is(&key, &before) {
                    shown += 1;
                }
            }
        }
    }
    let matches = overrides
        .children()
        .filter(|entry| entry.as_text() == before.as_c_str())
        .count();
    outside + matches.saturating_sub(shown) as i32
}

fn next_copy_name(sources: FinishSources<'_>, name: &CStr) -> CString {
    let mut label = [0; 1024];
    write_wide_label(&mut label, name);
    let mut base = wide_content(&label).to_vec();
    base.push(u16::from(b' '));
    let lists = [
        sources.drawing.field(c"customMaterials"),
        sources.catalog.field(c"customMaterials"),
        sources.library.field(c"materials"),
    ];
    // At most one number per row is occupied. The first hole is below
    // the number of rows plus three, even with duplicate names.
    let limit = lists
        .iter()
        .map(|list| list.count() as usize)
        .sum::<usize>()
        + 3;
    let mut taken = vec![false; limit];
    for item in lists.into_iter().flat_map(PlanRef::children) {
        let mut buf = [0; 1040];
        write_wide(&mut buf, item.text(c"name"));
        let Some((prefix, suffix)) = wide_content(&buf).split_at_checked(base.len()) else {
            continue;
        };
        if !matches!(suffix.first(), Some(49..=57)) || !same_windows_text(prefix, &base) {
            continue;
        }
        let number = suffix.iter().try_fold(0usize, |value, &ch| {
            let digit = ch.checked_sub(u16::from(b'0'))?;
            if digit > 9 {
                return None;
            }
            value.checked_mul(10)?.checked_add(usize::from(digit))
        });
        if let Some(slot) = number.and_then(|n| taken.get_mut(n)) {
            *slot = true;
        }
    }
    let next = (2..limit).find(|&n| !taken[n]).unwrap_or(limit);
    base.extend(next.to_string().encode_utf16());
    CString::new(String::from_utf16_lossy(&base)).unwrap_or_else(|_| c"Custom Material".to_owned())
}

extern "C" fn copy_fields(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(ui) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    if let Some(copy) = ui.edit(|edits| !edits.view().is(c"action", c"source")) {
        ui.enable(c"name", copy);
    }
}

enum FinishAction {
    Original,
    Copy(CString),
}

/// Own all the text used in the copy inspector. The material, catalog
/// and drawing are free to change during its modal message loop.
struct CopyPrompt {
    fields: InspectorFields,
    name: CString,
}

impl CopyPrompt {
    fn new(sources: FinishSources<'_>, material: PlanRef<'_>, outside: i32) -> Self {
        let label = material.text(c"name");
        let plural = if outside == 1 { "" } else { "s" };
        let info = CString::new(format!("{outside} other surface{plural}")).unwrap_or_default();
        let mut fields = InspectorFields::default();
        let page = wide_str!("Material");
        fields
            .add(page, c"_name", wide_str!("Material in use"), READ_FIELD)
            .options(label);
        fields
            .add(
                page,
                c"_uses",
                wide_str!("Outside this selection"),
                READ_FIELD,
            )
            .options(&info);
        fields
            .add(page, c"action", wide_str!("Apply changes to"), CHOICE)
            .options(c"copy=Copy for these surfaces|source=Original throughout plan");
        fields.add(page, c"name", wide_str!("Copy name"), LABEL);
        Self {
            fields,
            name: next_copy_name(sources, label),
        }
    }

    unsafe fn show(mut self) -> Option<FinishAction> {
        let mut opts = json::Owned::empty_object();
        opts.edit().set_text(c"name", &self.name);
        // SAFETY: the editor thread lends private options and the
        // descriptor owns all field text until the callback returns.
        if !unsafe {
            self.fields.edit_using(
                wide_str!("Create Copy of Material"),
                &mut opts,
                Inspector {
                    on_edit: Some(copy_fields),
                    ..Default::default()
                },
            )
        } {
            return None;
        }
        if opts.view().is(c"action", c"source") {
            return Some(FinishAction::Original);
        }
        let name = trimmed_name(opts.view().text(c"name"));
        Some(FinishAction::Copy(if name.is_empty() {
            self.name
        } else {
            name
        }))
    }
}

/// A pick can outlive the scene that produced it. Only compare its
/// owner and level addresses. The source comes from a fresh lookup.
struct PaintAdjustment {
    initial: PaintHit,
    dispatch: PointerDispatch,
    id: CString,
    stamp: u64,
    scope: PaintScope,
}

impl PaintAdjustment {
    fn new(mut hit: PaintHit, scope: PaintScope, material: PlanRef<'_>) -> Self {
        hit.source = null_mut();
        Self {
            initial: hit,
            dispatch: PointerDispatch::current(),
            id: material.id().to_owned(),
            stamp: material.stamp(0),
            scope,
        }
    }

    fn resolve(&self, sources: FinishSources<'_>) -> Option<PaintHit> {
        if self.dispatch != PointerDispatch::current() {
            return None;
        }
        let material = sources.material(&self.id);
        if material.is_null() || material.stamp(0) != self.stamp {
            return None;
        }
        let mut hit = self.initial;
        let level = sources.drawing.field(c"levels").resolve_child(hit.level);
        if level.is_null() {
            return None;
        }
        hit.level = level.as_ptr().cast_mut();
        if !hit.owner.is_null() {
            let owner = paint_owner(sources.drawing, hit.owner)?;
            hit.owner = owner.as_ptr().cast_mut();
        }
        hit.source = material.as_ptr().cast_mut();
        Some(hit)
    }

    fn draft(&self, sources: FinishSources<'_>, action: FinishAction) -> Option<json::Owned> {
        self.resolve(sources)?;
        let mut draft = draft_finish(
            sources.library,
            sources.material(&self.id),
            matches!(action, FinishAction::Original),
        );
        if let FinishAction::Copy(name) = action {
            draft.edit().set_text(c"name", &name);
        }
        Some(draft)
    }

    unsafe fn edit(self, outside: i32) -> Option<()> {
        let action = if outside == 0 {
            FinishAction::Original
        } else {
            // SAFETY: no scene borrow reaches the inspector. Recheck
            // the drawing and catalog before creating the editable copy.
            let revision = unsafe { FinishRevision::capture() }?;
            let prompt = unsafe {
                with_finish_sources(|sources| {
                    CopyPrompt::new(sources, sources.material(&self.id), outside)
                })
            };
            let action = unsafe { prompt.show() }?;
            if !unsafe { revision.current() } {
                return None;
            }
            action
        };
        let draft = unsafe { with_finish_sources(|sources| self.draft(sources, action)) }?;
        let all = draft.view().id() == self.id.as_c_str();
        let pending = unsafe { review_finish(draft) }?;
        // SAFETY: resolve all identities in the current drawing before
        // publishing even the pending image. No dispatch on success
        // between this lookup and the actual assignment.
        let hit = unsafe { with_finish_sources(|sources| self.resolve(sources)) }?;
        let draft = unsafe { pending.accept_in_plan() }?;
        let p = plan();
        let saved = store_finish(unsafe { PlanEdit::from_raw(p) }, draft)
            .as_ptr()
            .cast_mut();
        if saved.is_null() {
            unsafe { notice(wide_ptr!("The plan material limit has been reached.")) };
        } else {
            let applied = all || unsafe { apply_scope(p, hit, self.scope, true, saved, false) } > 0;
            unsafe { changed(applied) };
        }
        Some(())
    }
}

fn paint_owner(plan: PlanRef<'_>, identity: *mut Json) -> Option<PlanRef<'_>> {
    if let Some((_, _, row)) = stored_entity(plan, identity) {
        return Some(row);
    }
    // Components nested inside a block are not top-level entities.
    // Search only the active tree, never the saved address.
    plan.subtree()
        .find(|row| !row.is_null() && row.as_ptr() == identity)
}

/// # Safety
/// The supplied pick must belong to this editor's active scene. Its
/// nodes must stay readable up to the first UI call only.
#[no_mangle]
pub unsafe extern "C" fn paint_hit(hit: PaintHit) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let p = plan();
    let variant = app().variant.get();
    let edit = variant == PAINT_EDIT;
    let (scope, matching, blend) = unsafe {
        with_painter(|state| {
            let state = state.view();
            (
                PaintScope::parse(material_scope(state, edit)),
                state.option(c"match", true),
                state.flag(c"blend"),
            )
        })
    };
    if variant == PAINT_PICK || (!edit && keydown(18)) {
        let current = unsafe { shown_material(p, hit) };
        if current.is_null() {
            unsafe { notice(wide_ptr!("Select a surface with a material to sample.")) };
        } else {
            unsafe { paint_activate(current) };
        }
    } else if edit {
        let current = unsafe { PlanRef::from_raw(shown_material(p, hit)) };
        if current.is_null() {
            unsafe { notice(wide_ptr!("That surface has no editable material.")) };
            return true;
        }
        let adjustment = PaintAdjustment::new(hit, scope, current);
        let outside = unsafe { outside_scope(p, hit, scope) };
        if outside < 0 {
            unsafe {
                notice(wide_ptr!(
                    "This plan has too many surfaces to check where this material is used."
                ))
            };
        } else {
            let _ = unsafe { adjustment.edit(outside) };
        }
    } else {
        let count = unsafe { apply_scope(p, hit, scope, matching, paint_current(), blend) };
        if count != 0 {
            unsafe { changed(count > 0) };
        }
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn paint_at(pos: V, hit: *mut PaintHit) -> bool {
    let p: *mut Json = plan();
    let picked: *mut Json = pick(pos);
    let group: *mut i8 = entity_group(p, picked);
    if !picked.is_null()
        && !(strcmp(group, c"walls".as_ptr().cast_mut()) == 0)
        && !(strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0)
        && (paint_target(p, floor_data(), app().faces.as_ptr(), pos, picked, hit) as i32) != 0
        && (*hit).owner == picked
    {
        return true;
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut best: *mut Json = null_mut::<Json>();
    let mut reach: f64 = 10.0f64 / fmax(tool_zoom(), 0.02f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !here(w)
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"invisible".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || !object_visible(p, w, c"walls".as_ptr().cast_mut(), false)
                    || (item_locked(w) as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let axis: V = vec(w);
                let d: f64 = dot(sub(pos, a), axis);
                if d <= 0.0f64 || d >= dot(axis, axis) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let gap: f64 = dist(pos, closest(pos, a, pt(w, c"b".as_ptr().cast_mut())))
                    - num(w, c"thickness".as_ptr().cast_mut()) / 2.0f64;
                if gap <= reach {
                    reach = gap;
                    best = w;
                }
            }
            i += 1;
        }
    }
    return paint_target(p, floor_data(), app().faces.as_ptr(), pos, best, hit);
}

// Keep only the last hover pick. Reuse it on click only if the document,
// camera, clipping options and exact screen pixel still match.
#[derive(Clone, Copy, PartialEq, Eq)]
struct PaintView {
    drawing: DrawingMark,
    pixel: (i32, i32),
    size: (i32, i32),
    view: i32,
    camera: u64,
    xray: bool,
}

impl PaintView {
    unsafe fn capture(x: i32, y: i32) -> Option<Self> {
        let drawing = DrawingMark::capture()?;
        let editor = app();
        if editor.rebuild.get() || editor.tool.get() != PAINT_TOOL || editor.view.get() == PLAN_VIEW
        {
            return None;
        }
        let mut camera = unsafe { captured_camera() };
        let options = unsafe { active_render_settings() };
        unsafe { apply_display_slices(options.view(), camera.edit()) };
        Some(Self {
            drawing,
            pixel: (x, y),
            size: (editor.width.get(), editor.height.get()),
            view: editor.view.get(),
            camera: camera.view().stamp(options.view().stamp(0)),
            xray: editor.mep_xray.get(),
        })
    }
}

pub(crate) unsafe fn paint_click_3d(x: i32, y: i32) -> Option<PaintHit> {
    let hover = PAINT_HOVER.with(Rc::clone);
    if let Some((key, hit)) = hover.model.take() {
        if hover.current() && Some(key) == unsafe { PaintView::capture(x, y) } {
            return Some(hit);
        }
    }
    unsafe { surface_pick(x, y) }
}

struct PaintHover {
    model: Cell<Option<(PaintView, PaintHit)>>,
    generation: Cell<u64>,
    p: Cell<*mut Json>,
    revision: Cell<u64>,
    book: RefCell<Option<Rc<SceneBook>>>,
    pending: Cell<bool>,
    ready: Cell<bool>,
    pick0: Cell<bool>,
    match_: Cell<bool>,
    scope: Cell<[i8; 24]>,
    hit: Cell<PaintHit>,
    set: RefCell<Rc<PaintPreview>>,
    pixel: Cell<V>,
    pos: Cell<V>,
    view: Cell<i32>,
    label: Cell<[i8; 512]>,
}
impl Default for PaintHover {
    fn default() -> Self {
        Self {
            model: Cell::new(None),
            p: Cell::new(Default::default()),
            revision: Cell::new(Default::default()),
            generation: Cell::new(0),
            book: RefCell::new(None),
            pending: Cell::new(Default::default()),
            ready: Cell::new(Default::default()),
            pick0: Cell::new(Default::default()),
            match_: Cell::new(Default::default()),
            scope: Cell::new(Default::default()),
            hit: Cell::new(Default::default()),
            set: RefCell::default(),
            pixel: Cell::new(Default::default()),
            pos: Cell::new(Default::default()),
            view: Cell::new(Default::default()),
            label: Cell::new([Default::default(); 512]),
        }
    }
}
impl PaintHover {
    fn reset(&self) {
        self.invalidate();
        self.model.take();
        self.p.set(Default::default());
        self.revision.set(Default::default());
        self.book.take();
        self.pending.set(Default::default());
        self.ready.set(Default::default());
        self.pick0.set(Default::default());
        self.match_.set(Default::default());
        self.scope.set(Default::default());
        self.hit.set(Default::default());
        self.set.take();
        self.pixel.set(Default::default());
        self.pos.set(Default::default());
        self.view.set(Default::default());
        self.label.set([Default::default(); 512]);
    }
}
thread_local! {
    static PAINT_HOVER: Rc<PaintHover> = Rc::default();
}

#[no_mangle]
pub unsafe extern "C" fn clear_paint_hover() {
    let paint_hover = PAINT_HOVER.with(Rc::clone);
    if (paint_hover.pending.get() as i32) != 0 && !app().main.get().is_null() {
        KillTimer(app().main.get(), 9u64);
    }
    paint_hover.reset();
}

fn readout_label(name: &CStr, next: &CStr, pick: bool, edit: bool, count: usize) -> [i8; 512] {
    let current = bounded_label(&[name], 185);
    let action = if pick {
        c"(pick up)"
    } else if edit {
        c"(edit)"
    } else {
        c"->  "
    };
    let target = if pick || edit {
        CString::default()
    } else {
        bounded_label(&[next], 185)
    };
    let suffix = if count > 1 {
        CString::new(format!("  ({count} surfaces)")).unwrap_or_default()
    } else {
        CString::default()
    };
    fixed_text(&bounded_label(
        &[&current, c"  ", action, &target, &suffix],
        511,
    ))
}

unsafe fn describe_paint(hit: PaintHit) {
    let hover = PAINT_HOVER.with(Rc::clone);
    let current = unsafe { PlanRef::from_raw(shown_material(plan(), hit)) };
    let next = unsafe { PlanRef::from_raw(paint_current()) };
    let pick =
        app().variant.get() == PAINT_PICK || (keydown(18) && app().variant.get() != PAINT_EDIT);
    let name = |m: PlanRef<'_>| {
        if m.is_null() {
            c"Default finish".to_owned()
        } else {
            m.text(c"name").to_owned()
        }
    };
    let count = hover.set.borrow().items().len();
    hover.label.set(readout_label(
        &name(current),
        &name(next),
        pick,
        app().variant.get() == PAINT_EDIT,
        count,
    ));
}

impl PaintHover {
    fn invalidate(&self) -> u64 {
        let next = self.generation.get().wrapping_add(1);
        self.generation.set(next);
        next
    }

    fn current(&self) -> bool {
        self.p.get() == plan()
            && self.revision.get() == app().doc.get().revision
            && self.view.get() == app().view.get()
            && app().tool.get() == PAINT_TOOL
            && app().drag.get() == 0
            && !app().printing.get()
    }
}

unsafe extern "C" fn paint_readout(h: *mut c_void, _message: u32, timer: u64, _time: u32) {
    if !editor_available() {
        return;
    }
    let hover = PAINT_HOVER.with(Rc::clone);
    if !h.is_null() {
        if h != app().main.get() || timer != 9 || !hover.pending.replace(false) {
            return;
        }
        // SAFETY: stop this window's own one-shot timer before picking.
        unsafe {
            KillTimer(h, timer);
        }
    }
    if !hover.current() || app().view.get() == PLAN_VIEW {
        return;
    }
    let generation = hover.generation.get();
    let point = hover.pixel.get();
    hover.label.set([0; 512]);
    // SAFETY: the hover belongs to the live view. Check for a nested
    // cancellation or replacement before borrowing the selected item.
    let key = unsafe { PaintView::capture(point.x as i32, point.y as i32) };
    let found = unsafe { surface_pick(point.x as i32, point.y as i32) };
    if !hover.current() || generation != hover.generation.get() {
        return;
    }
    hover.model.set(key.zip(found));
    if let Some(hit) = found {
        unsafe {
            describe_paint(hit);
        }
    }
    unsafe {
        status();
    }
}

pub(crate) fn active_paint_preview() -> Option<Rc<PaintPreview>> {
    if !editor_available() {
        return None;
    }
    PAINT_HOVER
        .with(|hover| (hover.ready.get() && hover.current()).then(|| hover.set.borrow().clone()))
}

/// A snapshot for the Windows status bar, empty off the editor thread.
pub fn paint_label() -> [i8; 512] {
    if active_paint_preview().is_some() {
        PAINT_HOVER.with(|hover| hover.label.get())
    } else {
        [0; 512]
    }
}

/// Borrowed read-only native view until the next hover update. Rust
/// callers instead hold a strong reference for the duration of drawing.
#[no_mangle]
pub extern "C" fn paint_preview() -> *mut PaintSet {
    active_paint_preview().map_or(null_mut(), |view| (&raw const view.header).cast_mut())
}

#[no_mangle]
pub extern "C" fn paint_readout_text() -> *mut i8 {
    if active_paint_preview().is_some() {
        PAINT_HOVER.with(|hover| hover.label.as_ptr().cast())
    } else {
        c"".as_ptr().cast_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn paint_motion(pos: V, pixel: V) {
    if !editor_available()
        || app().tool.get() != PAINT_TOOL
        || app().drag.get() != 0
        || app().printing.get()
    {
        return;
    }
    let hover = PAINT_HOVER.with(Rc::clone);
    if !hover.current() {
        unsafe {
            clear_paint_hover();
        }
        hover.view.set(app().view.get());
        hover.p.set(plan());
        hover.revision.set(app().doc.get().revision);
    }
    let generation = hover.invalidate();
    hover.pos.set(pos);
    hover.pixel.set(pixel);
    if app().view.get() != PLAN_VIEW {
        hover.ready.set(true);
        if !hover.pending.get() {
            let h = app().main.get();
            // SAFETY: the callback is static and resolves state through
            // the owning thread, never through an address from Windows.
            if !h.is_null() && unsafe { SetTimer(h, 9, 90, Some(paint_readout)) } != 0 {
                hover.pending.set(true);
            } else {
                unsafe {
                    paint_readout(null_mut(), 0, 0, 0);
                }
            }
        }
        return;
    }
    let p = plan();
    let mut hit = PaintHit::default();
    let found = unsafe { paint_at(pos, &mut hit) };
    if !hover.current() || generation != hover.generation.get() {
        return;
    }
    if !found {
        hover.ready.set(false);
        return;
    }
    let edit = app().variant.get() == PAINT_EDIT;
    let (scope, scope_key, matching) = unsafe {
        with_painter(|state| {
            let state = state.view();
            let key = material_scope(state, edit);
            (
                PaintScope::parse(key),
                fixed_text(key),
                edit || state.option(c"match", true),
            )
        })
    };
    let pick = app().variant.get() == PAINT_PICK || (keydown(18) && !edit);
    let previous = hover.hit.get();
    let changed = !hover.ready.get()
        || hover.pick0.get() != pick
        || hover.match_.get() != matching
        || scope_key != hover.scope.get()
        || paint_order(&hit, &previous).is_ne()
        || (scope == PaintScope::Object && wall_side(&hit.slot) && {
            let faces = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
            let left = hit.slot[0] != b'l' as i8;
            nearest_room(faces.edges(), hit.owner, left, hit.at)
                != nearest_room(faces.edges(), hit.owner, left, previous.at)
        });
    if changed {
        let mut book = hover.book.borrow().clone();
        if !pick && scope != PaintScope::Component && book.is_none() {
            book = Some(Rc::new(unsafe { indexed_surfaces(p, null_mut()) }));
            if !hover.current() || generation != hover.generation.get() {
                return;
            }
            hover.book.replace(book.clone());
        }
        let targets = if pick {
            let mut targets = PaintTargets::default();
            unsafe {
                add_paint(p, &mut targets, hit);
            }
            targets
        } else {
            // Snapshot before a scene visit. No RefCell borrow spans a
            // callback and the cloned book retains the old allocation.
            let prior = unsafe { shown_id(p, &hit) }.to_owned();
            unsafe { collect_paint(p, hit, scope, matching, &prior, book.as_deref()) }
        };
        if !hover.current() || generation != hover.generation.get() {
            return;
        }
        hover.set.replace(Rc::new(PaintPreview::new(targets)));
        hover.hit.set(hit);
        hover.pick0.set(pick);
        hover.match_.set(matching);
        hover.scope.set(scope_key);
    }
    hover.ready.set(true);
    unsafe {
        describe_paint(hit);
    }
}

unsafe fn refresh_painter() {
    let paint_hover = PAINT_HOVER.with(Rc::clone);
    preferences_save();
    if active_paint_preview().is_some() {
        paint_motion(paint_hover.pos.get(), paint_hover.pixel.get());
    }
    update_ui();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn paint_click(pos: V) -> bool {
    if app().tool.get() != PAINT_TOOL {
        return false;
    }
    let mut hit: PaintHit = zeroed::<PaintHit>();
    if paint_at(pos, &raw mut hit) {
        paint_hit(hit);
    }
    return true;
}

fn painter_fields() -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Painter");
    fields
        .add(page, c"scope", wide_str!("Paint scope"), CHOICE)
        .options(c"component=Component|object=Object|room=Room|floor=Floor|plan=Plan");
    fields
        .add(
            page,
            c"match",
            wide_str!("Match the clicked material"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(page, c"roomSlot", wide_str!("Inside a room"), CHOICE)
        .options(c"floor=Floor|ceiling=Ceiling");
    fields.add(
        page,
        c"blend",
        wide_str!("Blend colors with textures"),
        CHECK_BOX,
    );
    fields
        .add(
            page,
            c"adjustScope",
            wide_str!("Adjust definition in"),
            CHOICE,
        )
        .options(c"plan=Plan|floor=Floor|room=Room|object=Object|component=Component");
    fields
}

unsafe fn edit_paint_options() {
    let Some(mut draft) = (unsafe { with_painter(|state| state.view().duplicate()) }) else {
        return;
    };
    let mut keys = json::Owned::empty_object();
    keys.edit().set_null(c"materials");
    let before = ProfileRevision::capture_fields(
        ProfileFile::Settings,
        unsafe { PlanRef::from_raw(app().prefs.get()) },
        keys.view(),
    );
    let view = ViewMark::capture();
    // SAFETY: the synchronous inspector has no reference into live
    // preferences. A profile switch or another painter edit wins.
    if unsafe { painter_fields().edit(wide_str!("Material Painter"), &mut draft) }
        && view.current()
        && unsafe { before.current_fields(keys.view()) }
        && unsafe { with_painter(|mut state| state.replace_contents(draft)) }
    {
        unsafe { refresh_painter() };
    }
}

fn restored_paint(sources: FinishSources<'_>, state: PlanRef<'_>) -> Option<CString> {
    if !current_paint(sources, state).is_null() {
        return None;
    }
    let recent = state.field(c"recent").children().map(|item| item.as_text());
    recent.chain([c"paint-white"]).find_map(|key| {
        let item = sources.material(key);
        (!item.is_null()).then(|| item.id().to_owned())
    })
}

/// # Safety
/// The initialized UI owns the active document and preferences. Tool
/// changes, the options inspector and refresh may run nested commands.
#[no_mangle]
pub unsafe extern "C" fn painter_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    match cmd {
        PAINT_PICK | PAINT_EDIT => {
            unsafe { begin_variant(PAINT_TOOL, cmd, None) };
        }
        MAT_RESTORE => {
            let key = unsafe {
                with_painter(|state| {
                    with_finish_sources(|sources| restored_paint(sources, state.view()))
                })
            };
            unsafe { select_paint(key) };
        }
        MAT_COMPONENT..=MAT_WHOLE => {
            const SCOPE: [&CStr; 5] = [c"component", c"object", c"room", c"floor", c"plan"];
            let Some(scope) = SCOPE.get((cmd - MAT_COMPONENT) as usize) else {
                return false;
            };
            unsafe { change_scope(scope) };
        }
        MAT_MATCH | MAT_BLEND => {
            let key = if cmd == MAT_MATCH { c"match" } else { c"blend" };
            unsafe {
                with_painter(|mut state| {
                    let value = state.view().option(key, cmd == MAT_MATCH);
                    state.set_flag(key, !value);
                });
                refresh_painter();
            }
        }
        MAT_OPTIONS => unsafe { edit_paint_options() },
        _ => return false,
    }
    true
}

#[cfg(test)]
mod paint_tests {
    use super::*;

    #[test]
    fn copy_names_check_all_sources_and_only_count_whole_suffixes() {
        let library = json::Owned::from_bytes(
            br#"{"materials":{"first":{"name":"RED 2"},"second":{"name":"red 05"}}}"#,
        )
        .unwrap();
        let drawing = json::Owned::from_bytes(
            br#"{"customMaterials":[{"name":"Red 4"},{"name":"RED 5a"},{"name":"red 5 "}]}"#,
        )
        .unwrap();
        let catalog=json::Owned::from_bytes(br#"{"customMaterials":[{"name":"red 3"},{"name":"Red 500000000000000000000000000000"}]}"#).unwrap();
        let sources = FinishSources {
            library: library.view(),
            drawing: drawing.view(),
            catalog: catalog.view(),
        };
        assert_eq!(next_copy_name(sources, c"Red").as_c_str(), c"Red 5");
        let name = CString::new("a".repeat(1023)).unwrap();
        let copy = next_copy_name(sources, &name);
        assert!(copy.as_bytes().starts_with(name.as_bytes()));
        assert!(copy.as_bytes().ends_with(b" 2"));
        let emoji = CString::new("🌲".repeat(508)).unwrap();
        assert_eq!(
            next_copy_name(sources, &emoji).to_str().unwrap(),
            format!("{} 2", emoji.to_str().unwrap())
        );
    }

    #[test]
    fn painting_does_not_reuse_removed_objects_with_identical_content() {
        let mut p = json::Owned::from_bytes(
            br#"{"walls":[{"id":"a"}],"items":[{"details":[{"id":"b"}]}]}"#,
        )
        .unwrap();
        let wall = p.view().field(c"walls").at(0);
        let nested = p.view().field(c"items").at(0).field(c"details").at(0);
        let obsolete = wall.as_ptr().cast_mut();
        let component = nested.as_ptr().cast_mut();
        assert_eq!(paint_owner(p.view(), obsolete).unwrap().id(), c"a");
        assert_eq!(paint_owner(p.view(), component).unwrap().id(), c"b");
        let replacement = wall.duplicate().unwrap();
        p.edit().field(c"walls").exchange(0, replacement);
        p.edit().unset(c"items");
        assert!(paint_owner(p.view(), obsolete).is_none());
        assert!(paint_owner(p.view(), component).is_none());
    }

    #[test]
    fn painter_restore_uses_the_first_available_finish_from_the_current_sources() {
        let library = json::Owned::from_bytes(
            br#"{"materials":{"paint-white":{"id":"paint-white"},"red":{"id":"red"}}}"#,
        )
        .unwrap();
        let drawing =
            json::Owned::from_bytes(br#"{"customMaterials":[{"id":"red","name":"plan"}]}"#)
                .unwrap();
        let catalog = json::Owned::from_bytes(br#"{"customMaterials":[{"id":"user:1"}]}"#).unwrap();
        let sources = FinishSources {
            library: library.view(),
            drawing: drawing.view(),
            catalog: catalog.view(),
        };
        let mut prefs = json::Owned::from_bytes(br#"{"materials":false,"keep":42}"#).unwrap();
        let mut state = painter_settings(prefs.edit());
        assert!(current_paint(sources, state.view()).is(c"id", c"paint-white"));
        activate_material(state.reborrow(), Some(c"red"));
        assert!(current_paint(sources, state.view()).is(c"name", c"plan"));
        assert_eq!(restored_paint(sources, state.view()), None);
        for id in [Some(c"user:1"), Some(c"removed"), None] {
            activate_material(state.reborrow(), id);
        }
        assert!(current_paint(sources, state.view()).is_null());
        assert_eq!(
            restored_paint(sources, state.view()).as_deref(),
            Some(c"user:1")
        );
        state.unset(c"recent");
        assert_eq!(
            restored_paint(sources, state.view()).as_deref(),
            Some(c"paint-white")
        );
        assert_eq!(prefs.view().num(c"keep"), 42.);
    }

    #[test]
    fn paint_history_keeps_the_newest_twelve_and_restores_after_clear() {
        let mut state =
            json::Owned::from_bytes(br#"{"recent":["one","two","one","three"]}"#).unwrap();
        activate_material(state.edit(), Some(c"one"));
        let names: Vec<_> = state
            .view()
            .field(c"recent")
            .children()
            .map(PlanRef::as_text)
            .collect();
        assert_eq!(names, [c"one", c"two", c"three"]);
        for i in 0..15 {
            activate_material(state.edit(), Some(&CString::new(i.to_string()).unwrap()));
        }
        assert!(state.view().is(c"material", c"14"));
        activate_material(state.edit(), None);
        let recent = state.view().field(c"recent");
        assert_eq!(state.view().field(c"material").kind(), NIL);
        assert_eq!(recent.count(), 12);
        assert_eq!(recent.at(0).as_text(), c"14");
        assert_eq!(recent.at(11).as_text(), c"3");
    }

    #[test]
    fn paint_history_repairs_a_non_list_but_keeps_other_options() {
        let mut state = json::Owned::from_bytes(br#"{"recent":2,"blend":true}"#).unwrap();
        activate_material(state.edit(), Some(c"paint-white"));
        assert!(state.view().flag(c"blend"));
        assert_eq!(
            state.view().field(c"recent").at(0).as_text(),
            c"paint-white"
        );
    }

    fn node(n: usize) -> *mut Json {
        // Only compared, never read.
        (n * 64) as *mut Json
    }

    fn slot(text: &str) -> [i8; 128] {
        let mut out = [0; 128];
        for (to, from) in out.iter_mut().zip(text.bytes()) {
            *to = from as i8;
        }
        out
    }

    fn hit(level: usize, owner: usize, name: &str, room: i32) -> PaintHit {
        PaintHit {
            owner: node(owner),
            level: node(level),
            room,
            slot: slot(name),
            ..PaintHit::default()
        }
    }

    #[test]
    fn wall_faces_are_named_by_their_side() {
        let left: &[u8] = b"left";
        let right: &[u8] = b"right";
        assert_eq!(wall_face(&slot("left")), Some(left));
        assert_eq!(wall_face(&slot("left@room-1")), Some(left));
        assert_eq!(wall_face(&slot("right")), Some(right));
        assert_eq!(wall_face(&slot("right@outside")), Some(right));
        for other in ["", "lef", "lefty", "left-", "rights", "floor", "trim@left"] {
            assert_eq!(wall_face(&slot(other)), None, "{other}");
            assert!(!wall_side(&slot(other)), "{other}");
        }
        assert!(room_slot(&slot("floor")));
        assert!(room_slot(&slot("ceiling")));
        assert!(!room_slot(&slot("floors")));
        assert!(!room_slot(&slot("ceil")));
        assert!(!room_slot(&slot("")));
        // A full buffer has no terminator.
        assert_eq!(slot_text(&[97; 128]).count(), 128);
    }

    #[test]
    fn slots_sort_bytewise_with_faces_as_sides() {
        use Ordering::*;
        let order = |a: &str, b: &str| slot_order(&slot(a), &slot(b));
        assert_eq!(order("left@a", "left@b"), Equal);
        assert_eq!(order("left@a", "left"), Equal);
        assert_eq!(order("left@a", "right@a"), Less);
        assert_eq!(order("right", "left@z"), Greater);
        assert_eq!(order("ceiling", "floor"), Less);
        assert_eq!(order("floor", "floor"), Equal);
        assert_eq!(order("floor", "floors"), Less);
        assert_eq!(order("left", "lefty"), Less);
        assert_eq!(order("lefty", "left@a"), Greater);
        assert_eq!(order("trim", "right@a"), Greater);
        assert_eq!(order("", "left"), Less);
        // Bytes above 127 sort after plain text, as `strcmp` does.
        assert_eq!(order("\u{e9}", "z"), Greater);
    }

    #[test]
    fn surfaces_are_identified_by_level_owner_slot_and_room() {
        use Ordering::*;
        assert_eq!(paint_order(&hit(1, 9, "top", 0), &hit(2, 1, "a", 0)), Less);
        assert_eq!(paint_order(&hit(2, 1, "top", 0), &hit(2, 3, "a", 0)), Less);
        assert_eq!(paint_order(&hit(2, 3, "b", 0), &hit(2, 3, "a", 5)), Greater);
        // Only room surfaces and wall faces depend on the room.
        assert_eq!(
            paint_order(&hit(2, 3, "top", 1), &hit(2, 3, "top", 2)),
            Equal
        );
        assert_eq!(
            paint_order(&hit(2, 0, "floor", 1), &hit(2, 0, "floor", 2)),
            Less
        );
        assert_eq!(
            paint_order(&hit(2, 3, "left@a", 4), &hit(2, 3, "left@b", 1)),
            Greater
        );
        assert_eq!(
            paint_order(&hit(2, 3, "left@a", 4), &hit(2, 3, "left", 4)),
            Equal
        );
    }

    #[test]
    fn duplicate_hits_collapse_and_keep_a_source() {
        let mut items = vec![
            hit(1, 2, "left@a", 3),
            hit(1, 1, "top", 0),
            hit(1, 2, "left", 3),
            hit(1, 0, "floor", 3),
            hit(1, 2, "right", 3),
            hit(1, 1, "top", 8),
            hit(1, 2, "left@a", 5),
        ];
        items[5].source = node(77);
        let n = distinct_hits(&mut items);
        let found: Vec<(usize, Vec<u8>, i32)> = items[..n]
            .iter()
            .map(|h| (h.owner as usize / 64, slot_text(&h.slot).collect(), h.room))
            .collect();
        assert_eq!(found.len(), 5);
        assert_eq!(found[0], (0, b"floor".to_vec(), 3));
        assert_eq!(found[1].0, 1);
        assert_eq!(items[1].source, node(77));
        assert_eq!((found[2].0, found[2].2), (2, 3));
        assert_eq!((found[3].0, found[3].2), (2, 5));
        assert_eq!(found[4], (2, b"right".to_vec(), 3));
        let hits = &items[..n];
        assert!(hits
            .windows(2)
            .all(|pair| paint_order(&pair[0], &pair[1]).is_lt()));
        let listed = |h: PaintHit| crt_search(hits, |item| paint_order(&h, item)).is_some();
        assert!(listed(hit(1, 2, "left@other", 5)));
        assert!(listed(hit(1, 1, "top", 99)));
        assert!(!listed(hit(1, 2, "left", 4)));
        assert!(!listed(hit(2, 2, "left", 3)));
        assert!(!listed(hit(1, 0, "ceiling", 3)));

        assert_eq!(distinct_hits(&mut []), 0);
        assert_eq!(distinct_hits(&mut [hit(1, 1, "top", 0)]), 1);
    }

    #[test]
    fn preview_owns_the_hits_until_the_last_redraw_finishes() {
        let hover = PaintHover::default();
        let original = hit(1, 2, "left@study", 3);
        let mut targets = PaintTargets::default();
        targets.add(original, |_| node(7));
        targets.add(original, |_| node(8));
        targets.deduplicate();
        hover.set.replace(Rc::new(PaintPreview::new(targets)));
        let draw = hover.set.borrow().clone();
        let generation = hover.invalidate();
        hover.reset();
        assert_ne!(hover.generation.get(), generation);
        assert!(hover.set.borrow().items().is_empty());
        assert_eq!(draw.items().len(), 1);
        assert!(draw.contains(&original));
        assert_eq!(draw.header.items.cast_const(), draw.items().as_ptr());
        assert_eq!(draw.header.n, 1);
    }

    #[test]
    fn invalid_paint_targets_never_try_to_resolve_an_owner() {
        let mut targets = PaintTargets::default();
        let mut bad = hit(1, 2, "body", 0);
        bad.slot = [1; 128];
        for item in [bad, hit(0, 2, "body", 0), hit(1, 0, "floor", -1)] {
            targets.add(item, |_| panic!("invalid target reached the lookup"));
        }
        assert!(targets.items.is_empty());
        targets.add(ground_hit(node(1)), |_| node(3));
        assert_eq!(targets.items.len(), 1);
    }

    #[test]
    fn record_keys_and_hover_text_respect_native_field_limits() {
        let name = CString::new(vec![b'b'; 766]).unwrap();
        assert!(paint_key(&name, c"face").is_none());
        let exact = CString::new(vec![b'a'; 762]).unwrap();
        assert_eq!(paint_key(&exact, c"face").unwrap().count_bytes(), 767);
        let label = readout_label(&name, &exact, false, false, 4);
        assert_eq!(fixed_cstr(&label).count_bytes(), 185 + 6 + 185 + 14);
        assert_eq!(
            fixed_cstr(&readout_label(c"Oak", c"Blue", true, false, 1)),
            c"Oak  (pick up)"
        );
        assert_eq!(
            fixed_cstr(&readout_label(c"Oak", c"Blue", false, true, 1)),
            c"Oak  (edit)"
        );
        assert_eq!(
            fixed_cstr(&readout_label(c"Oak", c"Blue", false, false, 2)),
            c"Oak  ->  Blue  (2 surfaces)"
        );
    }

    #[test]
    fn connected_wall_run_follows_reversed_segments_and_skips_gaps() {
        let walls = json::Owned::from_bytes(
            br#"[
            {"a":{"x":0},"b":{"x":10}},
            {"a":{"x":20},"b":{"x":30}},
            {"a":{"x":20},"b":{"x":10}},
            {"a":{"x":31},"b":{"x":40}},
            {"a":{"x":30},"b":{"x":36},"kind":"railing"}
        ]"#,
        )
        .unwrap();
        let walls = walls.view();
        let run = run_walls(walls, walls.at(0));
        assert_eq!(run.len(), 3);
        assert!(run[1].same_node(walls.at(2)));
        assert!(run[2].same_node(walls.at(1)));
    }

    #[test]
    fn mulled_doors_and_frames_keep_distinct_component_slots() {
        let wall = json::Owned::from_bytes(br#"{"a":{"x":5},"b":{"x":125}}"#).unwrap();
        let door=json::Owned::from_bytes(br#"{"kind":"door","offset":20,"width":40,
            "mulled":{"components":[{"kind":"door","width":24},{"kind":"window","x":24,"width":16}]}}"#).unwrap();
        for (x, expected) in [
            (4., c"frame"),
            (5., c"c0:leaf"),
            (29., c"c0:leaf"),
            (32., c"c1:frame"),
            (46., c"frame"),
        ] {
            assert_eq!(
                fixed_cstr(&opening_finish(door.view(), wall.view(), v(x, 0.))),
                expected
            );
        }
    }

    #[test]
    fn room_matching_changes_only_the_intended_surface_types() {
        let wall = hit(1, 3, "left", 0);
        let other = hit(1, 4, "right", 0);
        let floor = hit(1, 0, "floor", 0);
        let ceiling = hit(1, 0, "ceiling", 0);
        assert!(PaintScope::Room.accepts(&wall, &other, false, false));
        assert!(!PaintScope::Room.accepts(&wall, &floor, false, true));
        assert!(!PaintScope::Room.accepts(&floor, &ceiling, false, true));
        assert!(!PaintScope::Room.accepts(&wall, &other, true, false));
        assert!(PaintScope::Floor.accepts(&wall, &other, false, true));
        assert!(!PaintScope::Object.accepts(&wall, &other, false, true));
    }

    #[test]
    fn an_empty_set_contains_nothing() {
        let mut items = [hit(1, 1, "top", 0), hit(1, 2, "top", 0)];
        let mut set = PaintSet {
            items: items.as_mut_ptr(),
            n: 2,
            capacity: 2,
            limited: false,
        };
        let mut probe = hit(1, 2, "top", 4);
        let mut empty = PaintSet::default();
        // SAFETY: the set describes the local array, and the probe is live.
        unsafe {
            assert!(paint_contains(&mut set, &mut probe));
            let first = set.items;
            assert!(paint_contains(&mut set, first));
            probe.owner = node(3);
            assert!(!paint_contains(&mut set, &mut probe));
            assert!(!paint_contains(&mut empty, &mut probe));
            set.n = 3;
            assert!(!paint_contains(&mut set, first));
            set.n = 2;
        }
        assert_eq!(set.n, 2);
    }
}
