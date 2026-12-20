use crate::*;
pub(crate) fn building_kind(kind: &std::ffi::CStr) -> bool {
    !matches!(kind.to_bytes(), b"exterior" | b"porch")
}

/// # Safety
/// Read only from a live scene plan, room and room tag, or null.
#[no_mangle]
pub unsafe extern "C" fn building_room(p: *mut Json, r: *mut Room) -> bool {
    if r.is_null() {
        return false;
    }
    let library = PlanRef::from_raw(scene_library().data);
    let profiles = RoomProfiles::new(library, library, PlanRef::from_raw(p));
    building_kind(profiles.kind(PlanRef::from_raw((*r).tag)))
}

unsafe fn outside(p: *mut Json, f: *mut Faces, e: Stretch) -> i32 {
    let faces = FaceView::from_raw(f);
    let library = PlanRef::from_raw(scene_library().data);
    let profiles = RoomProfiles::new(library, library, PlanRef::from_raw(p));
    let [left, right] = [e.left, e.right].map(|index| {
        faces.room(index).is_some_and(|room| {
            // SAFETY: room tags belong to the live face graph supplied here.
            building_kind(profiles.kind(unsafe { PlanRef::from_raw(room.tag) }))
        })
    });
    i32::from(left) - i32::from(right)
}

unsafe fn copy_face(
    p: *mut Json,
    w: *mut Json,
    target: *mut Json,
    f: *mut Faces,
    start: i32,
    end: i32,
    right: bool,
) {
    let m: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    if count(m) == 0 {
        return;
    }
    let mut best: f64 = 0.0f64;
    let mut room: i32 = -1i32;
    {
        let mut i: i32 = start;
        while i <= end {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                let length0: f64 = dist(e.a, e.b);
                if length0 > best {
                    best = length0;
                    room = if (right as i32) != 0 { e.right } else { e.left };
                }
            }
            i += 1;
        }
    }
    let mut key: [i8; 768] = [0; 768];
    let side: *mut i8 = if (right as i32) != 0 {
        c"right".as_ptr().cast_mut()
    } else {
        c"left".as_ptr().cast_mut()
    };
    let ref_: *mut i8 = if room >= 0 {
        id((*(*f).room.offset(room as isize)).tag)
    } else {
        c"outside".as_ptr().cast_mut()
    };
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s:%s@%s".as_ptr().cast_mut(),
        id(w),
        side,
        ref_,
    );
    let mut paint: *mut i8 = text(m, &raw mut key as *mut i8);
    if (*paint) == 0 {
        snprintf(
            &raw mut key as *mut i8,
            size_of::<[i8; 768]>(),
            c"%s:%s".as_ptr().cast_mut(),
            id(w),
            side,
        );
        paint = text(m, &raw mut key as *mut i8);
    }
    if (*paint) != 0 {
        snprintf(
            &raw mut key as *mut i8,
            size_of::<[i8; 768]>(),
            c"%s:%s".as_ptr().cast_mut(),
            id(target),
            side,
        );
        setstr(m, &raw mut key as *mut i8, paint);
    }
}

unsafe fn derived_finishes(p: *mut Json, w: *mut Json, target: *mut Json) {
    let m: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let length0: usize = strlen(id(w));
    {
        let mut i: i32 = count(m) - 1;
        'cycle1: while i >= 0 {
            {
                let entry: *mut Json = at(m, i);
                if strncmp((*entry).key, id(w), length0) != 0
                    || (*(*entry).key.offset(length0 as isize) as i32) != 58
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let slot: *mut i8 = (*entry).key.offset(length0 as isize).offset(1isize);
                if strncmp(slot, c"left@".as_ptr().cast_mut(), 5usize) == 0
                    || strncmp(slot, c"right@".as_ptr().cast_mut(), 6usize) == 0
                    || strcmp(slot, c"left".as_ptr().cast_mut()) == 0
                    || strcmp(slot, c"right".as_ptr().cast_mut()) == 0
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut key: [i8; 768] = [0; 768];
                let n: i32 = snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 768]>(),
                    c"%s:%s".as_ptr().cast_mut(),
                    id(target),
                    slot,
                );
                if (n > 0 && n < ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
                    put(m, &raw mut key as *mut i8, copy(entry));
                }
            }
            i -= 1;
        }
    }
}

// Only merge breaks at the ends of partitions left behind on the source
// floor. A break placed along an uninterrupted exterior wall is intentional.

fn merge_derived_at(mut plan: PlanEdit, first: i32, point: V) {
    let n = plan.view().field(c"walls").count();
    for i in first..n {
        let a = plan.view().field(c"walls").at(i);
        if dist(a.point(c"a"), point) > 0.01 && dist(a.point(c"b"), point) > 0.01 {
            continue;
        }
        for j in i + 1..n {
            let b = plan.view().field(c"walls").at(j);
            if (dist(b.point(c"a"), point) < 0.01 || dist(b.point(c"b"), point) < 0.01)
                && join_wall_rows(&mut plan, i, j).is_some()
            {
                return;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn derive_walls(
    p: *mut Json,
    from: *mut Json,
    target: *mut Json,
    basement: bool,
) {
    if from.is_null() || target.is_null() || from == target {
        return;
    }
    let mut faces: Faces = detect(p, id(from));
    let curves: *mut Json = node(OBJECT);
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let copied: *mut Json = node(OBJECT);
    let first: i32 = count(walls);
    let merge: bool = !basement
        && (option(
            settings(p),
            c"autoMergeCollinearWalls".as_ptr().cast_mut(),
            true,
        ) as i32)
            != 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < faces.edges {
            {
                let mut e: Stretch = *faces.edge.offset(i as isize);
                let w: *mut Json = e.wall;
                let side: i32 = outside(p, &raw mut faces, e);
                if side == 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"deck-railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"slab-footing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let start: i32 = i;
                'cycle2: while i + 1 < faces.edges {
                    let next: Stretch = *faces.edge.offset((i + 1) as isize);
                    if next.wall != w
                        || outside(p, &raw mut faces, next) != side
                        || dist(e.b, next.a) > 0.01f64
                    {
                        break 'cycle2;
                    }
                    e.b = next.b;
                    i += 1;
                }
                let o: *mut Json = create(p, c"walls".as_ptr().cast_mut(), id(target));
                if basement {
                    setstr(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"foundation".as_ptr().cast_mut(),
                    );
                    setnum(o, c"thickness".as_ptr().cast_mut(), 8.0f64);
                } else {
                    let props: *mut Json = copy(w);
                    let mut strip: [*mut i8; 7] = [
                        c"id".as_ptr().cast_mut(),
                        c"levelId".as_ptr().cast_mut(),
                        c"pony".as_ptr().cast_mut(),
                        c"heightB".as_ptr().cast_mut(),
                        c"foundationAuto".as_ptr().cast_mut(),
                        c"footingWidth".as_ptr().cast_mut(),
                        c"footingDepth".as_ptr().cast_mut(),
                    ];
                    {
                        let mut j: i32 = 0;
                        while (j < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
                            unset(props, strip[j as usize]);
                            j += 1;
                        }
                    }
                    if is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"foundation".as_ptr().cast_mut(),
                    ) {
                        unset(props, c"kind".as_ptr().cast_mut());
                        unset(props, c"typeId".as_ptr().cast_mut());
                        setstr(
                            props,
                            c"typeAuto".as_ptr().cast_mut(),
                            c"position".as_ptr().cast_mut(),
                        );
                    }
                    let curve: *mut Json = get(props, c"curve".as_ptr().cast_mut());
                    if !curve.is_null() && (*id(curve) as i32) != 0 {
                        let old: *mut i8 = id(curve);
                        if get(curves, old).is_null() {
                            setstr(curves, old, id(o));
                        }
                        setstr(curve, c"id".as_ptr().cast_mut(), text(curves, old));
                    }
                    merge_fields(o, props);
                    drop(props);
                    unset(o, c"ifcGuid".as_ptr().cast_mut());
                    unset(o, c"ifcPlatformGuid".as_ptr().cast_mut());
                    derived_finishes(p, w, o);
                    copy_face(p, w, o, &raw mut faces, start, i, false);
                    copy_face(p, w, o, &raw mut faces, start, i, true);
                }
                setpt(o, c"a".as_ptr().cast_mut(), e.a);
                setpt(o, c"b".as_ptr().cast_mut(), e.b);
                setnum(
                    o,
                    c"height".as_ptr().cast_mut(),
                    num(target, c"height".as_ptr().cast_mut()),
                );
                if merge {
                    if !get(copied, id(w)).is_null() && dist(pt(copied, id(w)), e.a) < 0.01f64 {
                        merge_derived_at(PlanEdit::from_raw(p), first, e.a);
                    }
                    setpt(copied, id(w), e.b);
                }
            }
            i += 1;
        }
    }
    if merge {
        {
            let mut i: i32 = 0;
            'cycle4: while i < first {
                {
                    let w: *mut Json = at(walls, i);
                    if !is(w, c"levelId".as_ptr().cast_mut(), id(from))
                        || !get(copied, id(w)).is_null()
                    {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let row = PlanRef::from_raw(w);
                    for joint in [row.point(c"a"), row.point(c"b")] {
                        merge_derived_at(PlanEdit::from_raw(p), first, joint);
                    }
                }
                i += 1;
            }
        }
    }
    drop(copied);
    free_faces(&raw mut faces);
    drop(curves);
}

fn wall_peak(w: PlanRef<'_>) -> f64 {
    w.num(c"height").max(w.num(c"heightB"))
}

#[derive(Debug, PartialEq)]
struct FloorRaise {
    index: i32,
    top: f64,
    hits: i32,
}

fn full_wall(wall: PlanRef<'_>) -> bool {
    !matches!(
        wall.text(c"kind").to_bytes(),
        b"divider" | b"deck-railing" | b"railing" | b"slab-footing"
    )
}

/// Only raised walls below an upper footprint count. Delay decoding the
/// undo snapshot and finding rooms until a candidate actually needs them.
fn find_floor_raise(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    saved: impl Fn() -> Option<json::Owned>,
) -> Option<FloorRaise> {
    let levels = drawing.field(c"levels");
    let walls = drawing.field(c"walls");
    let mut original = None;
    for index in 0..levels.count() - 1 {
        let level = levels.at(index);
        let above = levels.at(index + 1);
        if !level.is(c"kind", c"floor") || !above.is(c"kind", c"floor") {
            continue;
        }
        let mut footprint = None;
        let mut result = FloorRaise {
            index,
            top: 0.,
            hits: 0,
        };
        for (j, wall) in walls.children().enumerate() {
            let peak = wall_peak(wall);
            if !wall.is(c"levelId", level.id())
                || peak <= level.num(c"height") + 0.5
                || !full_wall(wall)
            {
                continue;
            }
            if original.is_none() {
                original = Some(saved()?)
            }
            let old = original.as_ref()?.view();
            let mut before = old.at(j as i32);
            if !before.is(c"id", wall.id()) {
                before = old.find_id(wall.id())
            }
            if before.is_null() || peak <= wall_peak(before) + 0.01 {
                continue;
            }
            let (rooms, rings) = footprint.get_or_insert_with(|| {
                let rooms = DetectedFaces::new(drawing, above.id());
                let rings = level_boundaries(library, drawing, &rooms);
                (rooms, rings)
            });
            let mid = mul(add(wall.point(c"a"), wall.point(c"b")), 0.5);
            if rooms.room_at(mid).is_some()
                || rings
                    .iter()
                    .any(|ring| touches_ring(ring.iter().copied(), mid))
            {
                result.top = result.top.max(peak);
                result.hits += 1;
            }
        }
        if result.hits > 0 {
            return Some(result);
        }
    }
    None
}

/// # Safety
/// The current plan, undo history and scene library must be readable.
unsafe fn floor_raise(doc: &Document) -> Option<FloorRaise> {
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(doc.plan),
        )
    };
    find_floor_raise(library, drawing, || unsafe { previous_walls(doc) })
}

/// # Safety
/// The input document must be null or live with an initialized history.
/// Each non-null output must be writable after the document has been read.
#[no_mangle]
pub unsafe extern "C" fn raised_floor(d: *mut Document, top: *mut f64, hits: *mut i32) -> i32 {
    let change = unsafe { d.as_ref() }.and_then(|doc| unsafe { floor_raise(doc) });
    if !top.is_null() {
        unsafe { top.write(change.as_ref().map_or(0., |c| c.top)) }
    }
    if !hits.is_null() {
        unsafe { hits.write(change.as_ref().map_or(0, |c| c.hits)) }
    }
    change.map_or(-1, |c| c.index)
}

fn follows_height(w: PlanRef<'_>, floor: PlanRef<'_>) -> bool {
    let old = floor.num(c"height");
    w.is(c"levelId", floor.id())
        && (w.num(c"height") - old).abs() < 1e-6
        && (w.number(c"heightB", old) - old).abs() < 1e-6
        && full_wall(w)
}

pub(crate) enum HeightDecision {
    Continue,
    Cancel,
    Superseded,
}

fn height_question(drawing: PlanRef<'_>, change: &FloorRaise) -> Option<[u16; 1024]> {
    let levels = drawing.field(c"levels");
    let name = |i| {
        let mut out = [0; 256];
        write_wide(&mut out, levels.at(i).text(c"name"));
        String::from_utf16_lossy(wide_content(&out))
    };
    let lower = name(change.index);
    let upper = name(change.index + 1);
    let height = plan_length_text(drawing, change.top);
    let hits = change.hits;
    let (noun, verb) = if hits == 1 {
        ("wall", "extends")
    } else {
        ("walls", "extend")
    };
    let mut note = [0; 1024];
    append_wide(&mut note, &format!(
        "{hits} {noun} on {lower} now {verb} into the floor above. Raise {upper} so the ceiling below it reaches {height}?\n\nChoose No to keep the floor where it is. Cancel undoes this edit."
    )).then_some(note)
}

/// # Safety
/// Run on the owning editor thread with a live drawing and undo history.
/// The host may deliver nested messages at either prompt.
pub(crate) unsafe fn confirm_floor_height() -> HeightDecision {
    use HeightDecision::*;
    let Some(change) = (unsafe { floor_raise(&app().doc.get()) }) else {
        return Continue;
    };
    let Some(before) = (unsafe { DocumentMark::capture() }) else {
        return Superseded;
    };
    let Some(mut note) = height_question(unsafe { PlanRef::from_raw(plan()) }, &change) else {
        return Cancel;
    };
    let _busy = EditorGuard::enter();
    // Both the question and the mark own their data. No drawing borrow
    // survives a call into the host, even if it closes or edits the plan.
    let answer = unsafe {
        native_prompt(
            app().main.get(),
            note.as_mut_ptr(),
            wide_ptr!("Floor Height"),
            3 | 32,
        )
    };
    if !unsafe { before.current() } {
        return Superseded;
    }
    match answer {
        7 => return Continue,
        6 => {}
        _ => return Cancel,
    }
    let mut options = json::Owned::empty_object();
    options.edit().set_number(c"height", change.top);
    if apply_floor_settings(
        unsafe { PlanEdit::from_raw(plan()) },
        change.index,
        options.view(),
    ) {
        return Continue;
    }
    unsafe {
        notice(wide_ptr!(
            "The floor cannot be raised to this height. The edit has been canceled."
        ))
    };
    if unsafe { before.current() } {
        Cancel
    } else {
        Superseded
    }
}

/// Capture only heights for this floor's full walls. A sloped wall or
/// railing keeps its own height when the floor changes.
fn required_clearance(plan: PlanRef<'_>, level: PlanRef<'_>) -> f64 {
    let walls = plan.field(c"walls");
    plan.field(c"openings")
        .children()
        .filter(|o| follows_height(walls.find_id(o.text(c"wallId")), level))
        .map(|o| o.num(c"sill") + o.num(c"height"))
        .fold(0., f64::max)
}

fn clearance_fits(height: f64, current: f64, required: impl FnOnce() -> f64) -> bool {
    (1.0..=12000.).contains(&height) && (height >= current || required() <= height + 0.001)
}

fn height_fits(plan: PlanRef<'_>, level: PlanRef<'_>, height: f64) -> bool {
    clearance_fits(height, level.num(c"height"), || {
        required_clearance(plan, level)
    })
}

fn change_height(mut plan: PlanEdit<'_>, index: i32, h: f64) {
    let (mut walls, levels) = plan.field_with(c"walls", c"levels");
    let level = levels.at(index);
    if (h - level.num(c"height")).abs() < 1e-7 {
        return;
    }
    let h = (h * 1000.).round() / 1000.;
    if h == level.num(c"height") {
        return;
    }
    for i in 0..walls.view().count() {
        let mut wall = walls.at(i);
        if !follows_height(wall.view(), level) {
            continue;
        }
        wall.set_number(c"height", h);
        if wall.view().has(c"heightB") {
            wall.set_number(c"heightB", h)
        }
    }
    plan.field(c"levels").at(index).set_number(c"height", h);
}

/// Resolve both heights and check every affected opening before changing
/// either floor. This also permits native options borrowed from the plan.
struct FloorSettings {
    index: i32,
    name: Option<std::ffi::CString>,
    thickness: f64,
    height: f64,
    below: Option<f64>,
}

impl FloorSettings {
    fn read(drawing: PlanRef<'_>, index: i32, options: PlanRef<'_>) -> Option<Self> {
        let levels = drawing.field(c"levels");
        let floor = levels.at(index);
        if floor.is_null() {
            return None;
        }
        let below = levels.at(index.checked_sub(1)?);
        let thickness = options.number(c"floorThickness", floor.num(c"floorThickness"));
        let mut height = options.number(c"height", floor.num(c"height"));
        let mut elevation = options.number(c"elevation", floor.num(c"elevation"));
        if !(thickness + elevation).is_finite() || !(0.0..=1200.).contains(&thickness) {
            return None;
        }
        let changed = options.has(c"_below") || (elevation - floor.num(c"elevation")).abs() > 1e-5;
        let living = floor.is(c"kind", c"floor");
        let adjacent = living && below.is(c"kind", c"floor");
        let under = if changed {
            if !adjacent {
                return None;
            }
            let h = options.number(c"_below", elevation - below.num(c"elevation") - thickness);
            if h < 24. || !height_fits(drawing, below, h) {
                return None;
            }
            h
        } else {
            below.num(c"height")
        };
        if adjacent {
            elevation = below.num(c"elevation") + under + thickness
        }
        if options.has(c"_ceiling") {
            height = options.num(c"_ceiling") - elevation
        }
        if !height_fits(drawing, floor, height)
            || (height < 24. && living && height != floor.num(c"height"))
        {
            return None;
        }
        let bytes = options.text(c"name").to_bytes();
        let visible = |b: &u8| !matches!(b, b' ' | b'\n' | b'\r' | b'\t');
        let name = bytes.iter().position(visible).and_then(|first| {
            let last = bytes.iter().rposition(visible)?;
            std::ffi::CString::new(&bytes[first..=last]).ok()
        });
        Some(Self {
            index,
            name,
            thickness,
            height,
            below: changed.then_some(under),
        })
    }

    fn apply(self, mut plan: PlanEdit<'_>) {
        if let Some(under) = self.below {
            change_height(plan.reborrow(), self.index - 1, under)
        }
        change_height(plan.reborrow(), self.index, self.height);
        let mut levels = plan.field(c"levels");
        let mut level = levels.at(self.index);
        level.set_number(c"floorThickness", self.thickness);
        if let Some(name) = self.name {
            level.set_text(c"name", &name)
        }
        stack_levels(&mut levels);
    }
}

pub(crate) fn apply_floor_settings(plan: PlanEdit<'_>, index: i32, options: PlanRef<'_>) -> bool {
    let Some(edit) = FloorSettings::read(plan.view(), index, options) else {
        return false;
    };
    edit.apply(plan);
    true
}

/// # Safety
/// The plan must be exclusively editable. Options must be readable during
/// validation and may be part of the plan. Null inputs are accepted.
#[no_mangle]
pub unsafe extern "C" fn floor_settings(p: *mut Json, index: i32, options: *mut Json) -> bool {
    // SAFETY: read any aliased inputs first, then edit using owned values.
    let Some(edit) =
        (unsafe { FloorSettings::read(PlanRef::from_raw(p), index, PlanRef::from_raw(options)) })
    else {
        return false;
    };
    edit.apply(unsafe { PlanEdit::from_raw(p) });
    true
}

#[derive(Clone, Copy)]
struct FloorMeasures {
    elevation: f64,
    height: f64,
    thickness: f64,
    under: f64,
}

struct UpperLevel {
    name: std::ffi::CString,
    elevation: f64,
    thickness: f64,
}

/// A floor dialog can outlive the original rows. Keep dimensions, limits
/// and labels here so neither the preview nor a dependent field needs to
/// read neighboring floors from the open document.
struct FloorPanel {
    initial: FloorMeasures,
    current: std::cell::Cell<FloorMeasures>,
    living: bool,
    movable: bool,
    below: Option<f64>,
    above: Option<UpperLevel>,
    clearance: f64,
    lower_clearance: f64,
    format: LengthFormat,
}

impl FloorPanel {
    fn read(drawing: PlanRef<'_>, index: i32) -> Option<Self> {
        let levels = drawing.field(c"levels");
        let level = levels.at(index);
        if level.is_null() {
            return None;
        }
        let below = levels.at(index.checked_sub(1)?);
        let above = levels.at(index.checked_add(1)?);
        let living = level.is(c"kind", c"floor");
        let movable = living && below.is(c"kind", c"floor");
        let initial = FloorMeasures {
            elevation: level.num(c"elevation"),
            height: level.num(c"height"),
            thickness: level.num(c"floorThickness"),
            under: below.num(c"height"),
        };
        Some(Self {
            initial,
            current: std::cell::Cell::new(initial),
            living,
            movable,
            below: (!below.is_null()).then(|| below.num(c"elevation")),
            above: (!above.is_null()).then(|| UpperLevel {
                name: above.text(c"name").to_owned(),
                elevation: above.num(c"elevation"),
                thickness: above.num(c"floorThickness"),
            }),
            clearance: required_clearance(drawing, level),
            lower_clearance: if movable {
                required_clearance(drawing, below)
            } else {
                0.
            },
            format: LengthFormat::of(drawing),
        })
    }

    fn length(&self, x: f64) -> std::ffi::CString {
        std::ffi::CString::new(self.format.text(x).as_bytes()).unwrap_or_default()
    }

    fn info(&self, above: &UpperLevel, elevation: f64) -> std::ffi::CString {
        bounded_label(&[&above.name, c" at ", &self.length(elevation)], 383)
    }

    fn calculate(&self, edits: PlanRef<'_>) -> Result<FloorMeasures, &'static [u16]> {
        let old = self.current.get();
        let mut height = edits.number(c"height", old.height);
        let mut elevation = edits.number(c"elevation", old.elevation);
        let thickness = edits.number(c"floorThickness", old.thickness);
        let mut under = edits.number(c"_below", old.under);
        let mut error: Option<&'static [u16]> = None;
        if let Some(lower) = self.below.filter(|_| self.movable) {
            if (elevation - old.elevation).abs() > 1e-7 {
                under = elevation - lower - thickness;
            } else {
                elevation = lower + under + thickness;
            }
            if !(24.0..=12000.).contains(&under) && (under - self.initial.under).abs() > 1e-7 {
                error = Some(wide_str!(
                    "Check the elevation and floor structure against the ceiling height below."
                ));
            } else if !clearance_fits(under, self.initial.under, || self.lower_clearance) {
                error = Some(wide_str!(
                    "The ceiling below would cut through a door or window."
                ));
            }
        } else if let Some(above) = self.above.as_ref().filter(|_| !self.living) {
            elevation = above.elevation - above.thickness - height;
        }
        if edits.has(c"_ceiling") {
            let ceiling = edits.num(c"_ceiling");
            if (ceiling - (old.elevation + old.height)).abs() > 1e-7 {
                height = ceiling - elevation;
            }
        }
        if self.living
            && !(24.0..=12000.).contains(&height)
            && (height - self.initial.height).abs() > 1e-7
        {
            return Err(wide_str!(
                "Choose a ceiling elevation within the allowed height above this floor."
            ));
        }
        if !clearance_fits(height, self.initial.height, || self.clearance) {
            return Err(wide_str!("The ceiling would cut through a door or window."));
        }
        if let Some(message) = error {
            return Err(message);
        }
        Ok(FloorMeasures {
            elevation,
            height,
            thickness,
            under,
        })
    }

    fn update(
        &self,
        mut edits: PlanEdit<'_>,
    ) -> Result<Vec<&'static std::ffi::CStr>, &'static [u16]> {
        let next = self.calculate(edits.view())?;
        let old = self.current.replace(next);
        let mut changed = Vec::new();
        let mut set = |key: &'static std::ffi::CStr, prior: f64, value: f64| {
            if (edits.view().number(key, prior) - value).abs() > 1e-7 {
                changed.push(key)
            }
            edits.set_number(key, value);
        };
        set(c"height", old.height, next.height);
        set(c"floorThickness", old.thickness, next.thickness);
        if self.living {
            set(
                c"_ceiling",
                old.elevation + old.height,
                next.elevation + next.height,
            );
        }
        if self.movable {
            set(c"elevation", old.elevation, next.elevation);
            set(c"_below", old.under, next.under);
        }
        Ok(changed)
    }

    fn fields(&self, mut draft: PlanEdit<'_>) -> InspectorFields {
        let page = wide_str!("Structure");
        let mut fields = InspectorFields::default();
        let start = self.initial;
        fields.add(page, c"name", wide_str!("Floor name"), LABEL);
        if self.movable {
            fields
                .add(page, c"elevation", wide_str!("Floor elevation"), DISTANCE)
                .range(start.elevation, -10000000., 10000000.);
        } else {
            let caption: &[u16] = if self.living {
                wide_str!("Floor 1 datum")
            } else {
                wide_str!("Foundation elevation")
            };
            fields
                .add(page, c"_floor", caption, READ_FIELD)
                .options(&self.length(start.elevation));
        }
        if self.living {
            let ceiling = start.elevation + start.height;
            fields
                .add(page, c"_ceiling", wide_str!("Ceiling elevation"), DISTANCE)
                .range(ceiling, -10000000., 10000000.);
            draft.set_number(c"_ceiling", ceiling);
        }
        fields
            .add(page, c"height", wide_str!("Rough ceiling height"), POSITIVE)
            .range(96., if self.living { 24. } else { 1. }, 12000.);
        if self.movable {
            fields
                .add(page, c"_below", wide_str!("Ceiling height below"), POSITIVE)
                .range(start.under, 24., 12000.);
            draft.set_number(c"_below", start.under);
        }
        if let Some(above) = &self.above {
            fields
                .add(page, c"_above", wide_str!("Floor above"), READ_FIELD)
                .options(&self.info(above, above.elevation));
        }
        let label: &[u16] = if self.living {
            wide_str!("Floor structure")
        } else {
            wide_str!("Slab thickness")
        };
        fields
            .add(page, c"floorThickness", label, DISTANCE)
            .range(12., 0., 1200.);
        fields
            .add(
                page,
                c"_walls",
                wide_str!("Default wall heights"),
                READ_FIELD,
            )
            .options(c"Follow this floor's rough ceiling");
        fields
    }
}

struct FloorDiagram {
    depth: f64,
    below: bool,
    platform: Option<f64>,
    edit: Option<FloorPanel>,
}

impl FloorDiagram {
    fn new(
        drawing: PlanRef<'_>,
        active: PlanRef<'_>,
        index: i32,
        edit: Option<FloorPanel>,
    ) -> Self {
        let levels = drawing.field(c"levels");
        let above = levels.at(if edit.is_some() {
            index.saturating_add(1)
        } else {
            index
        });
        Self {
            depth: FramingStock::joist(drawing, active, true).depth(),
            below: !levels.at(index.saturating_sub(1)).is_null(),
            platform: (!above.is_null()).then(|| above.num(c"floorThickness")),
            edit,
        }
    }

    fn diagram(&self, draft: PlanRef<'_>) -> RoomSection {
        let ceiling = draft.num(c"height");
        let platform = self.platform.unwrap_or(0.);
        RoomSection {
            valid: true,
            below: self.below,
            above: self.platform.is_some(),
            floor: 0.75,
            floor_finish: 0.75,
            slab: (draft.num(c"floorThickness") - 0.75).max(0.),
            ceiling,
            finish: 0.5,
            depth: self.depth,
            peak: ceiling,
            upper: ceiling + platform,
            platform,
            ..Default::default()
        }
    }
}
/// # Safety
/// The inspector lends its drawing surface and a private draft for this
/// paint. Its modal guard keeps the current plan alive through GDI calls.
unsafe extern "C" fn floor_diagram(
    dc: *mut c_void,
    r: tagRECT,
    draft: *mut Json,
    context: *mut c_void,
) {
    let Some(panel) = InspectorContext::<FloorDiagram>::lookup(context) else {
        return;
    };
    let view = SpecPreview {
        plan: plan(),
        scale: 1.,
        technique: 4,
        room: panel.diagram(unsafe { PlanRef::from_raw(draft) }),
        ..Default::default()
    };
    unsafe {
        paint_spec_preview(view, dc, r);
    }
}

extern "C" fn floor_edits(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(panel) = InspectorContext::<FloorDiagram>::lookup(context) else {
        return;
    };
    let Some(panel) = &panel.edit else { return };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some(result) = ui.edit(|changes| panel.update(changes)) else {
        return;
    };
    let changed = match result {
        Ok(changed) => changed,
        Err(message) => {
            ui.validation(Some(message));
            return;
        }
    };
    ui.validation(None);
    for key in changed {
        ui.refresh(key)
    }
    let value = panel.current.get();
    if !panel.living {
        ui.readout(c"_floor", &panel.length(value.elevation));
    }
    if let Some(above) = &panel.above {
        ui.readout(
            c"_above",
            &panel.info(above, value.elevation + value.height + above.thickness),
        );
    }
}

/// # Safety
/// The editor owns an editable plan. Revalidate its contents after
/// returning from the modal inspector before applying either height.
unsafe fn edit_floor() {
    let Some(before) = (unsafe { DocumentMark::capture() }) else {
        return;
    };
    let index = app().level.get();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(panel) = FloorPanel::read(drawing, index) else {
        return;
    };
    let level = drawing.field(c"levels").at(index);
    let Some(mut draft) = level.duplicate() else {
        return;
    };
    let title = bounded_label(&[level.text(c"name"), c" Defaults"], 511);
    let mut wide_title = [0; 512];
    write_wide(&mut wide_title, &title);
    let mut fields = panel.fields(draft.edit());
    let initial = panel.initial;
    let movable = panel.movable;
    let panel = FloorDiagram::new(drawing, level, index, Some(panel));
    let Some(context) = InspectorContext::register(std::rc::Rc::new(panel)) else {
        return;
    };
    let ui = Inspector {
        diagram: Some(floor_diagram), context: context.token(), on_edit: Some(floor_edits),
        help: wide_ptr!("The rough ceiling sets the usual height for rooms and walls on this floor. The floor above sits on this ceiling plus its floor structure. Raising the ceiling raises all floors above it. Floor 1 stays at zero. Editing an upper floor's elevation changes the ceiling below it."),
        ..Default::default()
    };
    if !unsafe { fields.edit_using(&wide_title, &mut draft, ui) } || !unsafe { before.current() } {
        return;
    }
    draft.edit().unset(c"_ceiling");
    if !movable || (draft.view().num(c"_below") - initial.under).abs() < 1e-7 {
        draft.edit().unset(c"_below");
    }
    let ok = apply_floor_settings(unsafe { PlanEdit::from_raw(plan()) }, index, draft.view());
    unsafe { changed(ok) }
}

fn level_choices(levels: PlanRef<'_>, blank: bool) -> json::Owned {
    let mut choices = json::Owned::empty_array();
    let mut add = |id: Option<&std::ffi::CStr>, label: &std::ffi::CStr| {
        let mut row = json::Owned::empty_object();
        row.edit().set_text(c"label", label);
        row.edit().set_text(c"hint", c"");
        if let Some(id) = id {
            row.edit().set_text(c"id", id);
        }
        choices.edit().append_owned(row);
    };
    if blank {
        add(Some(c"blank"), c"Blank floor")
    } else {
        add(None, c"Automatic (below, or above on the lowest floor)")
    }
    for level in levels.children() {
        add(Some(level.id()), level.text(c"name"));
    }
    choices
}

const FLOOR_METHOD: &std::ffi::CStr = c"levels.newFloorMethod";

fn new_level_form(
    drawing: PlanRef<'_>,
    index: i32,
    insert: bool,
    blank: bool,
) -> (json::Owned, InspectorFields) {
    let levels = drawing.field(c"levels");
    let mut options = json::Owned::empty_object();
    let source = if insert {
        index
    } else {
        index.saturating_sub(1)
    };
    options.edit().set_text(
        c"from",
        if blank {
            c"blank"
        } else {
            levels.at(source).id()
        },
    );
    options
        .edit()
        .set_number(c"height", drawing.settings().num(c"ceilingHeight"));
    options
        .edit()
        .set_number(c"floorThickness", drawing.settings().num(c"floorThickness"));
    let page = wide_str!("Floor");
    let mut fields = InspectorFields::default();
    fields
        .add(
            page,
            c"from",
            wide_str!("Derive exterior walls from"),
            CHOICE,
        )
        .items(level_choices(levels, true));
    fields.add(page, c"name", wide_str!("Name (blank to number)"), LABEL);
    fields
        .add(page, c"height", wide_str!("Ceiling height"), POSITIVE)
        .range(96., 24., 12000.);
    fields
        .add(
            page,
            c"floorThickness",
            wide_str!("Floor structure below"),
            POSITIVE,
        )
        .range(12., 0.01, 1200.);
    (options, fields)
}

/// # Safety
/// The editor owns the current drawing and preferences. The modal
/// inspector borrows only independent choices and a private draft.
unsafe fn build_floor(insert: bool) {
    let Some(before) = (unsafe { DocumentMark::capture() }) else {
        return;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let levels = drawing.field(c"levels");
    let active = levels.at(app().level.get());
    if insert && !active.is(c"kind", c"floor") {
        unsafe {
            notice(wide_ptr!(
                "Choose a living floor to insert a floor below it."
            ))
        };
        return;
    }
    let index = if insert {
        app().level.get()
    } else {
        levels.count()
    };
    let blank = unsafe { PlanRef::from_raw(app().prefs.get()) }.is(FLOOR_METHOD, c"blank");
    let (mut options, mut fields) = new_level_form(drawing, index, insert, blank);
    let section = FloorDiagram::new(drawing, active, index, None);
    let Some(context) = InspectorContext::register(std::rc::Rc::new(section)) else {
        return;
    };
    let title: &[u16] = if insert {
        wide_str!("Insert New Floor")
    } else {
        wide_str!("Build New Floor")
    };
    let ui = Inspector {
        diagram: Some(floor_diagram),
        context: context.token(),
        ..Default::default()
    };
    if !unsafe { fields.edit_using(title, &mut options, ui) } || !unsafe { before.current() } {
        return;
    }
    let name = trimmed_name(options.view().text(c"name"));
    options.edit().set_text(c"name", &name);
    let source = options.view().text(c"from");
    let from = if source == c"blank" {
        null_mut()
    } else {
        unsafe { PlanRef::from_raw(plan()) }
            .field(c"levels")
            .find_id(source)
            .as_ptr()
            .cast_mut()
    };
    // The source was just resolved in this plan and the options are owned.
    let added = !unsafe { new_floor(plan(), index, from, options.as_mut_ptr()) }.is_null();
    if added {
        unsafe { PlanEdit::from_raw(app().prefs.get()) }.set_text(
            FLOOR_METHOD,
            if from.is_null() { c"blank" } else { c"derive" },
        );
        unsafe { preferences_save() };
        app().level.set(index);
        app().clear_selection();
    }
    unsafe { changed(added) }
}

/// Resolve both reference floors in the current drawing. A stale name
/// or a reference to the active floor falls back to the adjacent level.
pub(crate) fn reference_levels<'a>(
    drawing: PlanRef<'a>,
    editor: &App,
) -> (PlanRef<'a>, PlanRef<'a>) {
    let levels = drawing.field(c"levels");
    let index = editor.level.get();
    let higher = if editor.above.get() {
        levels.at(index.saturating_add(1))
    } else {
        PlanRef::empty()
    };
    if !editor.ghost.get() {
        return (PlanRef::empty(), higher);
    }
    let buffer = editor.reference_level.get();
    let key = fixed_cstr(&buffer);
    let chosen = if key.is_empty() {
        PlanRef::empty()
    } else {
        levels.find_id(key)
    };
    if !chosen.is_null() && !chosen.same_node(levels.at(index)) {
        (chosen, higher)
    } else {
        let next = if index == 0 {
            1
        } else {
            index.saturating_sub(1)
        };
        (levels.at(next), higher)
    }
}

/// # Safety
/// The current drawing must be readable. The returned row belongs to
/// that drawing, and is only valid until the next change.
#[no_mangle]
pub unsafe extern "C" fn reference_floor() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    reference_levels(unsafe { PlanRef::from_raw(plan()) }, &app())
        .0
        .as_ptr()
        .cast_mut()
}

#[derive(PartialEq, Eq)]
struct ReferenceOptions {
    below: bool,
    above: bool,
    reference: [i8; 512],
}

impl ReferenceOptions {
    fn from_editor(editor: &App) -> Self {
        Self {
            below: editor.ghost.get(),
            above: editor.above.get(),
            reference: editor.reference_level.get(),
        }
    }

    fn form(&self, levels: PlanRef<'_>, index: i32) -> Option<(json::Owned, InspectorFields)> {
        let active = levels.at(index);
        if active.is_null() {
            return None;
        }
        let mut draft = json::Owned::empty_object();
        draft.edit().set_text(c"current", active.id());
        draft.edit().set_flag(c"below", self.below);
        draft.edit().set_flag(c"above", self.above);
        draft
            .edit()
            .set_text(c"reference", fixed_cstr(&self.reference));
        let page = wide_str!("Floor");
        let mut fields = InspectorFields::default();
        fields
            .add(page, c"current", wide_str!("Current floor"), CHOICE)
            .items(levels.duplicate()?);
        fields.add(page, c"below", wide_str!("Show reference floor"), CHECK_BOX);
        fields.add(
            page,
            c"above",
            wide_str!("Also show floor above"),
            CHECK_BOX,
        );
        fields
            .add(page, c"reference", wide_str!("Reference floor"), CHOICE)
            .items(level_choices(levels, false));
        Some((draft, fields))
    }
}

extern "C" fn reference_edit(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(initial) = InspectorContext::<ReferenceOptions>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    if let Some(enabled) = ui.edit(|changes| changes.view().option(c"below", initial.below)) {
        ui.enable(c"reference", enabled);
    }
}

/// # Safety
/// The editor owns its preferences and current drawing. The dialog gets
/// copies of the choices, including the list of available levels.
unsafe fn change_reference() {
    let Some(before) = (unsafe { DocumentMark::capture() }) else {
        return;
    };
    let initial = std::rc::Rc::new(ReferenceOptions::from_editor(&app()));
    let levels = unsafe { PlanRef::from_raw(plan()) }.field(c"levels");
    let Some((mut draft, mut fields)) = initial.form(levels, app().level.get()) else {
        return;
    };
    let Some(context) = InspectorContext::register(initial.clone()) else {
        return;
    };
    let ui = Inspector {
        context: context.token(),
        on_edit: Some(reference_edit),
        ..Default::default()
    };
    if !unsafe { fields.edit_using(wide_str!("Change Floor and Reference"), &mut draft, ui) }
        || !unsafe { before.current() }
        || *initial != ReferenceOptions::from_editor(&app())
    {
        return;
    }
    let options = draft.view();
    let Some(index) = unsafe { PlanRef::from_raw(plan()) }
        .field(c"levels")
        .id_index(options.text(c"current"))
    else {
        return;
    };
    app()
        .reference_level
        .set(fixed_text(options.text(c"reference")));
    let below = options.flag(c"below");
    let above = options.flag(c"above");
    if below != initial.below || above != initial.above {
        let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
        prefs.set_flag(c"showBelow", below);
        prefs.set_flag(c"showAbove", above);
        unsafe {
            preferences_apply();
            preferences_save();
        }
    }
    if app().level.get() != index {
        unsafe { change_floor(index) }
    }
    unsafe {
        update_ui();
        redraw();
    }
}

/// # Safety
/// The active editor must own the drawing and modal dialog host.
#[no_mangle]
pub unsafe extern "C" fn level_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    match cmd {
        FLOOR_SPEC => unsafe { edit_floor() },
        NEW_FLOOR | INSERT_LEVEL => unsafe { build_floor(cmd == INSERT_LEVEL) },
        GO_TO_LEVEL => unsafe { change_reference() },
        _ => return false,
    }
    true
}

#[cfg(test)]
mod floor_tests {
    use super::*;
    fn drawing() -> json::Owned {
        json::Owned::from_bytes(br#"{"levels":[{"id":"L","name":"Lower","kind":"floor","height":96,"elevation":0},{"id":"U","name":"Upper","kind":"floor","height":108,"floorThickness":12,"elevation":108}],"walls":[{"id":"a","levelId":"L","height":96,"heightB":96},{"id":"b","levelId":"U","height":108},{"id":"c","levelId":"L","height":96,"heightB":125},{"id":"d","levelId":"L","height":96,"kind":"railing"}],"openings":[{"wallId":"a","sill":30,"height":54},{"wallId":"b","sill":0,"height":80}]}"#).unwrap()
    }

    #[test]
    fn dependent_heights_use_the_last_valid_edit_even_after_the_source_is_gone() {
        let form = FloorPanel::read(drawing().view(), 1).unwrap();
        let mut edits = json::Owned::empty_object();
        edits.edit().set_number(c"elevation", 95.);
        assert!(form.update(edits.edit()).is_err());
        assert!(!edits.view().has(c"height"));
        assert_eq!(form.current.get().under, 96.);
        edits.edit().set_number(c"elevation", 120.);
        assert_eq!(form.update(edits.edit()).unwrap(), [c"_ceiling", c"_below"]);
        assert_eq!(edits.view().num(c"_below"), 108.);
        assert_eq!(edits.view().num(c"_ceiling"), 228.);
        edits.edit().set_number(c"_ceiling", 240.);
        assert_eq!(form.update(edits.edit()).unwrap(), [c"height"]);
        edits.edit().set_number(c"floorThickness", 14.);
        assert_eq!(
            form.update(edits.edit()).unwrap(),
            [c"_ceiling", c"elevation"]
        );
        assert_eq!(edits.view().num(c"_ceiling"), 242.);
        assert_eq!(edits.view().num(c"elevation"), 122.);
        assert_eq!(form.current.get().height, 120.);
    }

    #[test]
    fn a_foundation_moves_under_the_next_level_and_keeps_its_section_preview() {
        let mut d = drawing();
        d.edit()
            .into_field(c"levels")
            .into_at(0)
            .set_text(c"kind", c"foundation");
        let form = FloorPanel::read(d.view(), 0).unwrap();
        assert!(!form.movable && !form.living);
        let mut edits = json::Owned::empty_object();
        edits.edit().set_number(c"height", 90.);
        assert!(form.update(edits.edit()).unwrap().is_empty());
        assert_eq!(form.current.get().elevation, 6.);
        let section = FloorDiagram::new(d.view(), d.view().field(c"levels").at(0), 0, Some(form))
            .diagram(edits.view());
        assert!(section.above && !section.below);
        assert_eq!(
            (section.ceiling, section.upper, section.platform),
            (90., 102., 12.)
        );
        assert!(!edits.view().has(c"_ceiling"));
        assert!(FloorPanel::read(d.view(), i32::MIN).is_none());
    }

    #[test]
    fn reference_levels_resolve_against_live_rows_and_drop_unknown_ids() {
        let d = drawing();
        let editor = app();
        editor.ghost.set(true);
        editor.above.set(true);
        editor.level.set(0);
        for id in [c"", c"L", c"U", c"removed"] {
            editor.reference_level.set(fixed_text(id));
            let (ghost, above) = reference_levels(d.view(), &editor);
            assert_eq!(ghost.id(), c"U");
            assert!(above.same_node(ghost));
        }
        editor.level.set(1);
        editor.reference_level.set([88; 512]);
        let (ghost, above) = reference_levels(d.view(), &editor);
        assert_eq!(ghost.id(), c"L");
        assert!(above.is_null());
        for invalid in [i32::MIN, i32::MAX] {
            editor.level.set(invalid);
            let (ghost, above) = reference_levels(d.view(), &editor);
            assert!(ghost.is_null() && above.is_null());
        }
        editor.reference_level.set([0; 512]);
        editor.level.set(0);
        editor.ghost.set(false);
        editor.above.set(false);
    }

    #[test]
    fn validate_both_floors_before_applying_any_changes() {
        let mut d = drawing();
        let before = d.view().stamp(0);
        for (i, opts) in [
            (i32::MIN, r#"{}"#),
            (i32::MAX, "{}"),
            (-1, "{}"),
            (2, "{}"),
            (0, r#"{"_below":88}"#),
            (1, r#"{"_below":83,"height":112}"#),
            (1, r#"{"_below":105,"height":79,"name":"new"}"#),
            (1, r#"{"floorThickness":1201}"#),
        ] {
            let options = json::Owned::from_bytes(opts.as_bytes()).unwrap();
            assert!(!apply_floor_settings(d.edit(), i, options.view()));
            assert_eq!(d.view().stamp(0), before);
        }
        let opts = json::Owned::from_bytes(
            br#"{"name":"  Room 2\t","_below":91.2356,"_ceiling":204,"floorThickness":12}"#,
        )
        .unwrap();
        assert!(apply_floor_settings(d.edit(), 1, opts.view()));
        let levels = d.view().field(c"levels");
        assert_eq!(levels.at(0).num(c"height"), 91.236);
        assert!((levels.at(1).num(c"elevation") - 103.236).abs() < 1e-6);
        assert_eq!(levels.at(1).num(c"height"), 100.764);
        assert_eq!(levels.at(1).text(c"name"), c"Room 2");
        let walls = d.view().field(c"walls");
        assert_eq!(walls.at(0).num(c"heightB"), 91.236);
        assert_eq!(walls.at(1).num(c"height"), 100.764);
        assert_eq!(walls.at(2).num(c"heightB"), 125.);
        assert_eq!(walls.at(3).num(c"height"), 96.);
    }

    #[test]
    fn no_raised_wall_needs_no_history_or_room_graph() {
        let mut d = drawing();
        d.edit().field(c"walls").at(2).set_number(c"heightB", 96.5);
        assert!(
            find_floor_raise(PlanRef::empty(), d.view(), || panic!("unexpected snapshot"))
                .is_none()
        );
    }
}
