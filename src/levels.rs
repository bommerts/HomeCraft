use crate::*;
#[no_mangle]
pub unsafe extern "C" fn building_room(p: *mut Json, r: *mut Room) -> bool {
    if r.is_null() {
        return false;
    }
    let kind: *mut i8 = room_kind(app.lib, p, (*r).tag);
    return !(strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0)
        && !(strcmp(kind, c"porch".as_ptr().cast_mut()) == 0);
}

unsafe fn outside(p: *mut Json, f: *mut Faces, e: Stretch) -> i32 {
    let left: bool =
        e.left >= 0 && (building_room(p, (*f).room.offset(e.left as isize)) as i32) != 0;
    let right: bool =
        e.right >= 0 && (building_room(p, (*f).room.offset(e.right as isize)) as i32) != 0;
    return (left as i32) - (right as i32);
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

unsafe fn merge_derived_at(p: *mut Json, walls: *mut Json, first: i32, point0: V) {
    {
        let mut i: i32 = first;
        'cycle1: while i < count(walls) {
            {
                let a: *mut Json = at(walls, i);
                if dist(pt(a, c"a".as_ptr().cast_mut()), point0) > 0.01f64
                    && dist(pt(a, c"b".as_ptr().cast_mut()), point0) > 0.01f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = i + 1;
                    while j < count(walls) {
                        {
                            let b: *mut Json = at(walls, j);
                            if ((dist(pt(b, c"a".as_ptr().cast_mut()), point0) < 0.01f64
                                || dist(pt(b, c"b".as_ptr().cast_mut()), point0) < 0.01f64)
                                && (join_wall(p, a, b) as i32) != 0)
                            {
                                return;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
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
                            unset(props, *(&raw mut strip as *mut *mut i8).offset(j as isize));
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
                        merge_derived_at(p, walls, first, e.a);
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
                    merge_derived_at(p, walls, first, pt(w, c"a".as_ptr().cast_mut()));
                    merge_derived_at(p, walls, first, pt(w, c"b".as_ptr().cast_mut()));
                }
                i += 1;
            }
        }
    }
    drop(copied);
    free_faces(&raw mut faces);
    drop(curves);
}

unsafe fn wall_peak(w: *mut Json) -> f64 {
    return fmax(
        num(w, c"height".as_ptr().cast_mut()),
        num(w, c"heightB".as_ptr().cast_mut()),
    );
}

// Compare only raised walls, using the last saved undo step as the baseline.
// A tall wall outside the upper footprint is allowed to continue past it.

#[no_mangle]
pub unsafe extern "C" fn raised_floor(d: *mut Document, top: *mut f64, hits: *mut i32) -> i32 {
    let p: *mut Json = (*d).plan;
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut original: *mut Json = null_mut::<Json>();
    (*top) = 0.0f64;
    (*hits) = 0;
    let mut result: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i + 1 < count(levels) {
            {
                let floor0: *mut Json = at(levels, i);
                let above: *mut Json = at(levels, i + 1);
                if !is(
                    floor0,
                    c"kind".as_ptr().cast_mut(),
                    c"floor".as_ptr().cast_mut(),
                ) || !is(
                    above,
                    c"kind".as_ptr().cast_mut(),
                    c"floor".as_ptr().cast_mut(),
                ) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut rooms: Faces = zeroed::<Faces>();
                let mut outlines: *mut Json = null_mut::<Json>();
                let mut ready: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(walls) {
                        {
                            let w: *mut Json = at(walls, j);
                            if (!is(w, c"levelId".as_ptr().cast_mut(), id(floor0))
                                || wall_peak(w)
                                    <= num(floor0, c"height".as_ptr().cast_mut()) + 0.5f64
                                || (is(
                                    w,
                                    c"kind".as_ptr().cast_mut(),
                                    c"divider".as_ptr().cast_mut(),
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
                                    c"railing".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                || (is(
                                    w,
                                    c"kind".as_ptr().cast_mut(),
                                    c"slab-footing".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0)
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if original.is_null() {
                                original = saved_walls(d);
                                if original.is_null() {
                                    return -1i32;
                                }
                            }
                            let mut before: *mut Json = at(original, j);
                            if !is(before, c"id".as_ptr().cast_mut(), id(w)) {
                                before = find_id(original, id(w));
                            }
                            if before.is_null() || wall_peak(w) <= wall_peak(before) + 0.01f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !ready {
                                rooms = detect(p, id(above));
                                outlines = level_footprints(p, &raw mut rooms);
                                ready = true;
                            }
                            let mid: V = mul(
                                add(
                                    pt(w, c"a".as_ptr().cast_mut()),
                                    pt(w, c"b".as_ptr().cast_mut()),
                                ),
                                0.5f64,
                            );
                            let mut over: bool = room_at(&raw mut rooms, mid) >= 0;
                            {
                                let mut k: i32 = 0;
                                'cycle3: while k < count(outlines) {
                                    if in_outline(at(outlines, k), mid) {
                                        over = true;
                                        break 'cycle3;
                                    }
                                    k += 1;
                                }
                            }
                            if over {
                                (*top) = fmax(*top, wall_peak(w));
                                *hits += 1;
                            }
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut rooms);
                drop(outlines);
                if (*hits) != 0 {
                    result = i;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    drop(original);
    return result;
}

unsafe fn follows_height(w: *mut Json, l: *mut Json) -> bool {
    let old: f64 = num(l, c"height".as_ptr().cast_mut());
    return ((is(w, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
        && fabs(num(w, c"height".as_ptr().cast_mut()) - old) < 1e-06f64
        && fabs(number(w, c"heightB".as_ptr().cast_mut(), old) - old) < 1e-06f64
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        ));
}

unsafe fn height_fits(p: *mut Json, l: *mut Json, h: f64) -> bool {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, h as f64) <= 0) || h < 1.0f64 || h > 12000.0f64) {
        return false;
    }
    if h >= num(l, c"height".as_ptr().cast_mut()) {
        return true;
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if num(o, c"sill".as_ptr().cast_mut()) + num(o, c"height".as_ptr().cast_mut())
                    > h + 0.001f64
                    && (follows_height(host(p, o), l) as i32) != 0
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn change_height(p: *mut Json, l: *mut Json, mut h: f64) {
    if fabs(h - num(l, c"height".as_ptr().cast_mut())) < 1e-07f64 {
        return;
    }
    h = round(h * 1000.0f64) / 1000.0f64;
    if h == num(l, c"height".as_ptr().cast_mut()) {
        return;
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !follows_height(w, l) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                setnum(w, c"height".as_ptr().cast_mut(), h);
                if !get(w, c"heightB".as_ptr().cast_mut()).is_null() {
                    setnum(w, c"heightB".as_ptr().cast_mut(), h);
                }
            }
            i += 1;
        }
    }
    setnum(l, c"height".as_ptr().cast_mut(), h);
}

#[no_mangle]
pub unsafe extern "C" fn floor_settings(p: *mut Json, index: i32, options: *mut Json) -> bool {
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = at(a, index);
    let below: *mut Json = at(a, index - 1);
    if l.is_null() {
        return false;
    }
    let thickness: f64 = number(
        options,
        c"floorThickness".as_ptr().cast_mut(),
        num(l, c"floorThickness".as_ptr().cast_mut()),
    );
    let mut h: f64 = number(
        options,
        c"height".as_ptr().cast_mut(),
        num(l, c"height".as_ptr().cast_mut()),
    );
    let mut elev: f64 = number(
        options,
        c"elevation".as_ptr().cast_mut(),
        num(l, c"elevation".as_ptr().cast_mut()),
    );
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, (thickness + elev) as f64) <= 0)
        || thickness < 0.0f64
        || thickness > 1200.0f64)
    {
        return false;
    }
    let explicit_floor: bool = fabs(elev - num(l, c"elevation".as_ptr().cast_mut())) > 1e-05f64;
    let below_changed: bool =
        !get(options, c"_below".as_ptr().cast_mut()).is_null() || (explicit_floor as i32) != 0;
    let mut under: f64 = num(below, c"height".as_ptr().cast_mut());
    if below_changed {
        if !is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut())
            || !is(
                below,
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            )
        {
            return false;
        }
        under = number(
            options,
            c"_below".as_ptr().cast_mut(),
            elev - num(below, c"elevation".as_ptr().cast_mut()) - thickness,
        );
        if under < 24.0f64 || !height_fits(p, below, under) {
            return false;
        }
    }
    if (is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut()) as i32) != 0
        && (is(
            below,
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        elev = num(below, c"elevation".as_ptr().cast_mut()) + under + thickness;
    }
    if !get(options, c"_ceiling".as_ptr().cast_mut()).is_null() {
        h = num(options, c"_ceiling".as_ptr().cast_mut()) - elev;
    }
    if (!height_fits(p, l, h)
        || (h < 24.0f64
            && (is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut()) as i32) != 0
            && h != num(l, c"height".as_ptr().cast_mut())))
    {
        return false;
    }
    if below_changed {
        change_height(p, below, under);
    }
    change_height(p, l, h);
    setnum(l, c"floorThickness".as_ptr().cast_mut(), thickness);
    let mut name: *mut i8 = text(options, c"name".as_ptr().cast_mut());
    {
        let place = &raw mut name;
        *place = (*place).offset(strspn(name, c" \n\r\t".as_ptr().cast_mut()) as isize);
        *place
    };
    if (*name) != 0 {
        let mut n: usize = strlen(name);
        let clean: *mut i8 = (resize(null_mut::<c_void>(), n + 1usize) as *mut i8);
        memcpy(clean as *mut c_void, name as *mut c_void, n + 1usize);
        while n != 0
            && !strchr(
                c" \n\r\t".as_ptr().cast_mut(),
                *clean.offset((n - 1usize) as isize) as i32,
            )
            .is_null()
        {
            (*clean.offset({
                let place = &raw mut n;
                *place -= 1;
                *place
            } as isize)) = 0 as i8;
        }
        setstr(l, c"name".as_ptr().cast_mut(), clean);
        free(clean as *mut c_void);
    }
    restack(p);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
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
        ..zeroed()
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
        depth: (*joist_stock(plan(), floor_data(), true)).depth,
        peak: height,
        upper: height + platform,
        platform: platform,
        ..zeroed()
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
        } else if !height_fits(plan(), below, under) {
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
    } else if !height_fits(plan(), l, height) {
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
    let below: *mut Json = at(levels, app.level - 1);
    let above: *mut Json = at(levels, app.level + 1);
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
    wide(
        &raw mut wide_title as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
        &raw mut title as *mut i8,
    );
    let mut fields: [Setting; 9] = [zeroed::<Setting>(); 9];
    let mut n: i32 = 0;
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Structure"),
        path: c"name".as_ptr().cast_mut(),
        label: wide_ptr!("Floor name"),
        type_: LABEL,
        ..zeroed()
    };
    if can {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Structure"),
            path: c"elevation".as_ptr().cast_mut(),
            label: wide_ptr!("Floor elevation"),
            type_: DISTANCE,
            initial: z,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        };
    } else {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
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
            ..zeroed()
        };
    }
    if floor0 {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Structure"),
            path: c"_ceiling".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling elevation"),
            type_: DISTANCE,
            initial: z + num(l, c"height".as_ptr().cast_mut()),
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Structure"),
        path: c"height".as_ptr().cast_mut(),
        label: wide_ptr!("Rough ceiling height"),
        type_: POSITIVE,
        initial: 96.0f64,
        min: (if (floor0 as i32) != 0 { 24 } else { 1 }) as f64,
        max: 12000.0f64,
        ..zeroed()
    };
    if can {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Structure"),
            path: c"_below".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling height below"),
            type_: POSITIVE,
            initial: num(below, c"height".as_ptr().cast_mut()),
            min: 24.0f64,
            max: 12000.0f64,
            ..zeroed()
        };
    }
    if !above.is_null() {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Structure"),
            path: c"_above".as_ptr().cast_mut(),
            label: wide_ptr!("Floor above"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut info as *mut i8,
            ..zeroed()
        };
    }
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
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
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Structure"),
        path: c"_walls".as_ptr().cast_mut(),
        label: wide_ptr!("Default wall heights"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Follow this floor's rough ceiling".as_ptr().cast_mut(),
        ..zeroed()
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
        ..zeroed()
    };
    let mut ui: Inspector = Inspector { title:   &raw mut wide_title  as *mut u16 , target: temp, fields:   &raw mut fields  as *mut Setting , count: n, diagram:  floor_diagram as *mut c_void , context:   &raw mut e  as *mut c_void , on_edit:  floor_edits as *mut c_void , help: wide_ptr!("The rough ceiling sets the usual height for rooms and walls on this floor. The floor above sits on this ceiling plus its floor structure. Raising the ceiling raises all floors above it. Floor 1 stays at zero. Editing an upper floor's elevation changes the ceiling below it."), ..zeroed() };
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
        changed(floor_settings(plan(), app.level, temp));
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
        app.level
    } else {
        count(a)
    };
    let method: *mut i8 = c"levels.newFloorMethod".as_ptr().cast_mut();
    setstr(
        options,
        c"from".as_ptr().cast_mut(),
        if (is(app.prefs, method, c"blank".as_ptr().cast_mut()) as i32) != 0 {
            c"blank".as_ptr().cast_mut()
        } else {
            id(at(
                a,
                if (insert as i32) != 0 {
                    app.level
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
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling height"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: 24.0f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Floor structure below"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 0.01f64,
            max: 1200.0f64,
            ..zeroed()
        },
    ];
    let mut e: FloorEdit = FloorEdit {
        below: at(a, index - 1),
        above: at(a, index),
        ..zeroed()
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
        diagram: floor_diagram as *mut c_void,
        context: &raw mut e as *mut c_void,
        ..zeroed()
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
                app.prefs,
                method,
                if !from.is_null() {
                    c"derive".as_ptr().cast_mut()
                } else {
                    c"blank".as_ptr().cast_mut()
                },
            );
            preferences_save();
            app.level = index;
            select_one(null_mut::<Json>());
        }
        changed((l != (null_mut::<c_void>() as *mut Json)));
    }
    drop(sources);
    drop(options);
}

#[no_mangle]
pub unsafe extern "C" fn reference_floor() -> *mut Json {
    if !app.ghost {
        return null_mut::<Json>();
    }
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let chosen: *mut Json = (if (*(&raw mut app.reference_level as *mut i8) as i32) != 0 {
        find_id(levels, &raw mut app.reference_level as *mut i8)
    } else {
        null_mut::<Json>()
    });
    if !chosen.is_null() && chosen != floor_data() {
        return chosen;
    }
    return at(levels, if app.level != 0 { (app.level - 1) } else { 1 });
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
    setbool(opts, c"below".as_ptr().cast_mut(), app.ghost);
    setbool(opts, c"above".as_ptr().cast_mut(), app.above);
    setstr(
        opts,
        c"reference".as_ptr().cast_mut(),
        &raw mut app.reference_level as *mut i8,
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
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"above".as_ptr().cast_mut(),
            label: wide_ptr!("Also show floor above"),
            type_: CHECK_BOX,
            ..zeroed()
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
        on_edit: reference_edit as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        snprintf(
            &raw mut app.reference_level as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s".as_ptr().cast_mut(),
            text(opts, c"reference".as_ptr().cast_mut()),
        );
        if (flag(opts, c"below".as_ptr().cast_mut()) as i32) != (app.ghost as i32)
            || (flag(opts, c"above".as_ptr().cast_mut()) as i32) != (app.above as i32)
        {
            setbool(
                app.prefs,
                c"showBelow".as_ptr().cast_mut(),
                flag(opts, c"below".as_ptr().cast_mut()),
            );
            setbool(
                app.prefs,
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
                    if app.level != i {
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
