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

fn height_fits(plan: PlanRef<'_>, level: PlanRef<'_>, height: f64) -> bool {
    if !(1.0..=12000.).contains(&height) {
        return false;
    }
    if height >= level.num(c"height") {
        return true;
    }
    let walls = plan.field(c"walls");
    !plan.field(c"openings").children().any(|o| {
        o.num(c"sill") + o.num(c"height") > height + 0.001
            && follows_height(walls.find_id(o.text(c"wallId")), level)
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

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct FloorEdit {
    pub ui: *mut Inspector,
    pub below: *mut Json,
    pub above: *mut Json,
    pub location: *mut i8,
    pub above_text: *mut i8,
}
unsafe extern "C" fn floor_diagram(
    dc: *mut c_void,
    r: tagRECT,
    draft: *mut Json,
    context: *mut c_void,
) {
    let e: *mut FloorEdit = context as *mut FloorEdit;
    let height: f64 = num(draft, c"height".as_ptr().cast_mut());
    let thickness: f64 = num(draft, c"floorThickness".as_ptr().cast_mut());
    let platform: f64 = num((*e).above, c"floorThickness".as_ptr().cast_mut());
    let mut preview: SpecPreview = SpecPreview {
        plan: plan(),
        scale: 1.0f64,
        technique: 4,
        ..Default::default()
    };
    preview.room = RoomSection {
        valid: true,
        below: ((*e).below != (null_mut::<c_void>() as *mut Json)),
        above: ((*e).above != (null_mut::<c_void>() as *mut Json)),
        floor: 0.75f64,
        floor_finish: 0.75f64,
        slab: fmax(0.0f64, thickness - 0.75f64),
        ceiling: height,
        finish: 0.5f64,
        depth: FramingStock::joist(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(floor_data()),
            true,
        )
        .depth(),
        peak: height,
        upper: height + platform,
        platform: platform,
        ..Default::default()
    };
    preview_paint(&raw mut preview, dc, r);
}

unsafe fn floor_value(
    h: *mut c_void,
    edits: *mut Json,
    draft: *mut Json,
    key: *mut i8,
    value: f64,
) {
    let prior: f64 = number(edits, key, num(draft, key));
    unset(edits, key);
    setnum(draft, key, value);
    if fabs(prior - value) > 1e-07f64 {
        refresh_inspector_field(h, key);
    }
}

unsafe extern "C" fn floor_edits(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let e: *mut FloorEdit = context as *mut FloorEdit;
    let draft: *mut Json = (*(*e).ui).target;
    let l: *mut Json = floor_data();
    let below: *mut Json = (*e).below;
    (*(*e).ui).validation_error = null_mut::<u16>();
    let living: bool = is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut());
    let movable: bool = (living as i32) != 0
        && (is(
            below,
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let mut height: f64 = number(
        edits,
        c"height".as_ptr().cast_mut(),
        num(draft, c"height".as_ptr().cast_mut()),
    );
    let mut z: f64 = number(
        edits,
        c"elevation".as_ptr().cast_mut(),
        num(draft, c"elevation".as_ptr().cast_mut()),
    );
    let t: f64 = number(
        edits,
        c"floorThickness".as_ptr().cast_mut(),
        num(draft, c"floorThickness".as_ptr().cast_mut()),
    );
    let mut under: f64 = number(
        edits,
        c"_below".as_ptr().cast_mut(),
        num(draft, c"_below".as_ptr().cast_mut()),
    );
    if movable {
        if fabs(z - num(draft, c"elevation".as_ptr().cast_mut())) > 1e-07f64 {
            under = z - num(below, c"elevation".as_ptr().cast_mut()) - t;
        } else {
            z = num(below, c"elevation".as_ptr().cast_mut()) + under + t;
        }
        if (under < 24.0f64 || under > 12000.0f64)
            && fabs(under - num(below, c"height".as_ptr().cast_mut())) > 1e-07f64
        {
            (*(*e).ui).validation_error = wide_ptr!(
                "Check the elevation and floor structure against the ceiling height below."
            );
        } else if !height_fits(PlanRef::from_raw(plan()), PlanRef::from_raw(below), under) {
            (*(*e).ui).validation_error =
                wide_ptr!("The ceiling below would cut through a door or window.");
        }
    } else if !living && !(*e).above.is_null() {
        z = num((*e).above, c"elevation".as_ptr().cast_mut())
            - num((*e).above, c"floorThickness".as_ptr().cast_mut())
            - height;
    }
    if !get(edits, c"_ceiling".as_ptr().cast_mut()).is_null()
        && fabs(
            num(edits, c"_ceiling".as_ptr().cast_mut())
                - num(draft, c"_ceiling".as_ptr().cast_mut()),
        ) > 1e-07f64
    {
        height = num(edits, c"_ceiling".as_ptr().cast_mut()) - z;
    }
    if ((living as i32) != 0
        && (height < 24.0f64 || height > 12000.0f64)
        && fabs(height - num(l, c"height".as_ptr().cast_mut())) > 1e-07f64)
    {
        (*(*e).ui).validation_error =
            wide_ptr!("Choose a ceiling elevation within the allowed height above this floor.");
    } else if !height_fits(PlanRef::from_raw(plan()), PlanRef::from_raw(l), height) {
        (*(*e).ui).validation_error = wide_ptr!("The ceiling would cut through a door or window.");
    }
    if !(*(*e).ui).validation_error.is_null() {
        return;
    }
    floor_value(h, edits, draft, c"height".as_ptr().cast_mut(), height);
    floor_value(h, edits, draft, c"floorThickness".as_ptr().cast_mut(), t);
    if living {
        floor_value(h, edits, draft, c"_ceiling".as_ptr().cast_mut(), z + height);
    }
    if movable {
        floor_value(h, edits, draft, c"elevation".as_ptr().cast_mut(), z);
        floor_value(h, edits, draft, c"_below".as_ptr().cast_mut(), under);
    } else if !living {
        plan_length((*e).location, z, plan());
        refresh_inspector_field(h, c"_floor".as_ptr().cast_mut());
    }
    if !(*e).above.is_null() {
        let mut higher: [i8; 64] = [0; 64];
        plan_length(
            &raw mut higher as *mut i8,
            z + height + num((*e).above, c"floorThickness".as_ptr().cast_mut()),
            plan(),
        );
        snprintf(
            (*e).above_text,
            384usize,
            c"%s at %s".as_ptr().cast_mut(),
            text((*e).above, c"name".as_ptr().cast_mut()),
            &raw mut higher as *mut i8,
        );
        refresh_inspector_field(h, c"_above".as_ptr().cast_mut());
    }
}

unsafe fn edit_floor() {
    let l: *mut Json = floor_data();
    let temp: *mut Json = copy(l);
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let below: *mut Json = at(levels, app().level.get() - 1);
    let above: *mut Json = at(levels, app().level.get() + 1);
    let floor0: bool = is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut());
    let can: bool = (floor0 as i32) != 0
        && (is(
            below,
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let z: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let mut location: [i8; 64] = [0; 64];
    let mut higher: [i8; 64] = [0; 64];
    let mut info: [i8; 384] = [0; 384];
    let mut title: [i8; 512] = [0; 512];
    plan_length(&raw mut location as *mut i8, z, plan());
    plan_length(
        &raw mut higher as *mut i8,
        num(above, c"elevation".as_ptr().cast_mut()),
        plan(),
    );
    snprintf(
        &raw mut info as *mut i8,
        size_of::<[i8; 384]>(),
        c"%s at %s".as_ptr().cast_mut(),
        text(above, c"name".as_ptr().cast_mut()),
        &raw mut higher as *mut i8,
    );
    snprintf(
        &raw mut title as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s Defaults".as_ptr().cast_mut(),
        text(l, c"name".as_ptr().cast_mut()),
    );
    let mut wide_title: [u16; 512] = [0; 512];
    write_wide(&mut wide_title, fixed_cstr(&title));
    let mut fields: [Setting; 9] = [Setting::default(); 9];
    let mut n: i32 = 0;
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Structure"),
        path: c"name".as_ptr().cast_mut(),
        label: wide_ptr!("Floor name"),
        type_: LABEL,
        ..Default::default()
    };
    if can {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Structure"),
            path: c"elevation".as_ptr().cast_mut(),
            label: wide_ptr!("Floor elevation"),
            type_: DISTANCE,
            initial: z,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
    } else {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Structure"),
            path: c"_floor".as_ptr().cast_mut(),
            label: if (floor0 as i32) != 0 {
                wide_ptr!("Floor 1 datum")
            } else {
                wide_ptr!("Foundation elevation")
            },
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut location as *mut i8,
            ..Default::default()
        };
    }
    if floor0 {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Structure"),
            path: c"_ceiling".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling elevation"),
            type_: DISTANCE,
            initial: z + num(l, c"height".as_ptr().cast_mut()),
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
    }
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Structure"),
        path: c"height".as_ptr().cast_mut(),
        label: wide_ptr!("Rough ceiling height"),
        type_: POSITIVE,
        initial: 96.0f64,
        min: (if (floor0 as i32) != 0 { 24 } else { 1 }) as f64,
        max: 12000.0f64,
        ..Default::default()
    };
    if can {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Structure"),
            path: c"_below".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling height below"),
            type_: POSITIVE,
            initial: num(below, c"height".as_ptr().cast_mut()),
            min: 24.0f64,
            max: 12000.0f64,
            ..Default::default()
        };
    }
    if !above.is_null() {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Structure"),
            path: c"_above".as_ptr().cast_mut(),
            label: wide_ptr!("Floor above"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut info as *mut i8,
            ..Default::default()
        };
    }
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Structure"),
        path: c"floorThickness".as_ptr().cast_mut(),
        label: if (floor0 as i32) != 0 {
            wide_ptr!("Floor structure")
        } else {
            wide_ptr!("Slab thickness")
        },
        type_: DISTANCE,
        initial: 12.0f64,
        min: 0.0f64,
        max: 1200.0f64,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Structure"),
        path: c"_walls".as_ptr().cast_mut(),
        label: wide_ptr!("Default wall heights"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Follow this floor's rough ceiling".as_ptr().cast_mut(),
        ..Default::default()
    };
    if floor0 {
        setnum(
            temp,
            c"_ceiling".as_ptr().cast_mut(),
            z + num(l, c"height".as_ptr().cast_mut()),
        );
    }
    if can {
        setnum(
            temp,
            c"_below".as_ptr().cast_mut(),
            num(below, c"height".as_ptr().cast_mut()),
        );
    }
    let mut e: FloorEdit = FloorEdit {
        below: below,
        above: above,
        location: &raw mut location as *mut i8,
        above_text: &raw mut info as *mut i8,
        ..Default::default()
    };
    let mut ui: Inspector = Inspector { title:   &raw mut wide_title  as *mut u16 , target: temp, fields:   &raw mut fields  as *mut Setting , count: n, diagram:  Some(floor_diagram), context:   &raw mut e  as *mut c_void , on_edit:  Some(floor_edits), help: wide_ptr!("The rough ceiling sets the usual height for rooms and walls on this floor. The floor above sits on this ceiling plus its floor structure. Raising the ceiling raises all floors above it. Floor 1 stays at zero. Editing an upper floor's elevation changes the ceiling below it."), ..Default::default() };
    e.ui = &raw mut ui;
    if inspect_settings(&raw mut ui) {
        unset(temp, c"_ceiling".as_ptr().cast_mut());
        if !can
            || fabs(
                num(temp, c"_below".as_ptr().cast_mut())
                    - num(below, c"height".as_ptr().cast_mut()),
            ) < 1e-07f64
        {
            unset(temp, c"_below".as_ptr().cast_mut());
        }
        changed(floor_settings(plan(), app().level.get(), temp));
    }
    drop(temp);
}

unsafe fn build_floor(insert: bool) {
    if (insert as i32) != 0
        && !is(
            floor_data(),
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        )
    {
        notice(wide_ptr!(
            "Choose a living floor to insert a floor below it."
        ));
        return;
    }
    let p: *mut Json = plan();
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let options: *mut Json = node(OBJECT);
    let sources: *mut Json = node(ARRAY);
    let blank: *mut Json = list_row(
        sources,
        c"Blank floor".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    setstr(
        blank,
        c"id".as_ptr().cast_mut(),
        c"blank".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let l: *mut Json = at(a, i);
                let row: *mut Json = list_row(
                    sources,
                    text(l, c"name".as_ptr().cast_mut()),
                    c"".as_ptr().cast_mut(),
                );
                setstr(row, c"id".as_ptr().cast_mut(), id(l));
            }
            i += 1;
        }
    }
    let index: i32 = if (insert as i32) != 0 {
        app().level.get()
    } else {
        count(a)
    };
    let method: *mut i8 = c"levels.newFloorMethod".as_ptr().cast_mut();
    setstr(
        options,
        c"from".as_ptr().cast_mut(),
        if (is(app().prefs.get(), method, c"blank".as_ptr().cast_mut()) as i32) != 0 {
            c"blank".as_ptr().cast_mut()
        } else {
            id(at(
                a,
                if (insert as i32) != 0 {
                    app().level.get()
                } else {
                    (count(a) - 1)
                },
            ))
        },
    );
    setnum(
        options,
        c"height".as_ptr().cast_mut(),
        num(settings(p), c"ceilingHeight".as_ptr().cast_mut()),
    );
    setnum(
        options,
        c"floorThickness".as_ptr().cast_mut(),
        num(settings(p), c"floorThickness".as_ptr().cast_mut()),
    );
    let mut fields: [Setting; 4] = [
        Setting {
            page: wide_ptr!("Floor"),
            path: c"from".as_ptr().cast_mut(),
            label: wide_ptr!("Derive exterior walls from"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: sources,
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name (blank to number)"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling height"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: 24.0f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Floor structure below"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 0.01f64,
            max: 1200.0f64,
            ..Default::default()
        },
    ];
    let mut e: FloorEdit = FloorEdit {
        below: at(a, index - 1),
        above: at(a, index),
        ..Default::default()
    };
    let mut ui: Inspector = Inspector {
        title: if (insert as i32) != 0 {
            wide_ptr!("Insert New Floor")
        } else {
            wide_ptr!("Build New Floor")
        },
        target: options,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32),
        diagram: Some(floor_diagram),
        context: &raw mut e as *mut c_void,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let from: *mut Json = (if (is(
            options,
            c"from".as_ptr().cast_mut(),
            c"blank".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            null_mut::<Json>()
        } else {
            find_id(a, text(options, c"from".as_ptr().cast_mut()))
        });
        trim_field(options, c"name".as_ptr().cast_mut());
        let l: *mut Json = new_floor(p, index, from, options);
        if !l.is_null() {
            setstr(
                app().prefs.get(),
                method,
                if !from.is_null() {
                    c"derive".as_ptr().cast_mut()
                } else {
                    c"blank".as_ptr().cast_mut()
                },
            );
            preferences_save();
            app().level.set(index);
            select_one(null_mut::<Json>());
        }
        changed((l != (null_mut::<c_void>() as *mut Json)));
    }
    drop(sources);
    drop(options);
}

#[no_mangle]
pub unsafe extern "C" fn reference_floor() -> *mut Json {
    if !app().ghost.get() {
        return null_mut::<Json>();
    }
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let chosen: *mut Json = (if (*(app().reference_level.as_ptr().cast::<i8>()) as i32) != 0 {
        find_id(levels, app().reference_level.as_ptr().cast::<i8>())
    } else {
        null_mut::<Json>()
    });
    if !chosen.is_null() && chosen != floor_data() {
        return chosen;
    }
    return at(
        levels,
        if app().level.get() != 0 {
            (app().level.get() - 1)
        } else {
            1
        },
    );
}

unsafe extern "C" fn reference_edit(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    enable_inspector_field(
        h,
        c"reference".as_ptr().cast_mut(),
        option(
            changes,
            c"below".as_ptr().cast_mut(),
            flag(context as *mut Json, c"below".as_ptr().cast_mut()),
        ),
    );
}

unsafe fn change_reference() {
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let opts: *mut Json = node(OBJECT);
    let choices: *mut Json = node(ARRAY);
    list_row(
        choices,
        c"Automatic (below, or above on the lowest floor)"
            .as_ptr()
            .cast_mut(),
        c"".as_ptr().cast_mut(),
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
                        c"".as_ptr().cast_mut(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(l),
                );
            }
            i += 1;
        }
    }
    setstr(opts, c"current".as_ptr().cast_mut(), level_id());
    setbool(opts, c"below".as_ptr().cast_mut(), app().ghost.get());
    setbool(opts, c"above".as_ptr().cast_mut(), app().above.get());
    setstr(
        opts,
        c"reference".as_ptr().cast_mut(),
        app().reference_level.as_ptr().cast::<i8>(),
    );
    let mut f: [Setting; 4] = [
        Setting {
            page: wide_ptr!("Floor"),
            path: c"current".as_ptr().cast_mut(),
            label: wide_ptr!("Current floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: levels,
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"below".as_ptr().cast_mut(),
            label: wide_ptr!("Show reference floor"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"above".as_ptr().cast_mut(),
            label: wide_ptr!("Also show floor above"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"reference".as_ptr().cast_mut(),
            label: wide_ptr!("Reference floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Change Floor and Reference"),
        target: opts,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32),
        context: opts as *mut c_void,
        on_edit: Some(reference_edit),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        snprintf(
            app().reference_level.as_ptr().cast::<i8>(),
            size_of::<[i8; 512]>(),
            c"%s".as_ptr().cast_mut(),
            text(opts, c"reference".as_ptr().cast_mut()),
        );
        if (flag(opts, c"below".as_ptr().cast_mut()) as i32) != (app().ghost.get() as i32)
            || (flag(opts, c"above".as_ptr().cast_mut()) as i32) != (app().above.get() as i32)
        {
            setbool(
                app().prefs.get(),
                c"showBelow".as_ptr().cast_mut(),
                flag(opts, c"below".as_ptr().cast_mut()),
            );
            setbool(
                app().prefs.get(),
                c"showAbove".as_ptr().cast_mut(),
                flag(opts, c"above".as_ptr().cast_mut()),
            );
            preferences_apply();
            preferences_save();
        }
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(levels) {
                if is(opts, c"current".as_ptr().cast_mut(), id(at(levels, i))) {
                    if app().level.get() != i {
                        change_floor(i);
                    }
                    break 'cycle2;
                }
                i += 1;
            }
        }
        update_ui();
        redraw();
    }
    drop(choices);
    drop(opts);
}

#[no_mangle]
pub unsafe extern "C" fn level_command(cmd: i32) -> bool {
    'cases1: {
        match cmd {
            FLOOR_SPEC => {
                edit_floor();
                return true;
            }
            NEW_FLOOR | INSERT_LEVEL => {
                build_floor(cmd == INSERT_LEVEL);
                return true;
            }
            GO_TO_LEVEL => {
                change_reference();
                return true;
            }
            _ => {
                return false;
            }
        }
    }
}

#[cfg(test)]
mod floor_tests {
    use super::*;
    fn drawing() -> json::Owned {
        json::Owned::from_bytes(br#"{"levels":[{"id":"L","name":"Lower","kind":"floor","height":96,"elevation":0},{"id":"U","name":"Upper","kind":"floor","height":108,"floorThickness":12,"elevation":108}],"walls":[{"id":"a","levelId":"L","height":96,"heightB":96},{"id":"b","levelId":"U","height":108},{"id":"c","levelId":"L","height":96,"heightB":125},{"id":"d","levelId":"L","height":96,"kind":"railing"}],"openings":[{"wallId":"a","sill":30,"height":54},{"wallId":"b","sill":0,"height":80}]}"#).unwrap()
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
