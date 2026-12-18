use crate::*;
const SKIP_SPACE: i32 = 0;
const PORCH_SPACE: i32 = 1;
const GARAGE_SPACE: i32 = 2;
const KITCHEN_SPACE: i32 = 3;
const BATH_SPACE: i32 = 4;
const LAUNDRY_SPACE: i32 = 5;
const CLOSET_SPACE: i32 = 6;
const HALL_SPACE: i32 = 7;
const DINING_SPACE: i32 = 8;
const BED_SPACE: i32 = 9;
const LIVING_SPACE: i32 = 10;
const UTILITY_SPACE: i32 = 11;
const GENERAL_SPACE: i32 = 12;
const NO_FIXTURE: i32 = 0;
const BASE_UNIT: i32 = 1;
const SINK_UNIT: i32 = 2;
const TALL_UNIT: i32 = 3;
const FRIDGE_UNIT: i32 = 4;
const RANGE_UNIT: i32 = 5;
const DRYER_UNIT: i32 = 6;
const WASHER_UNIT: i32 = 7;
unsafe fn words(s: *mut i8, keys: *mut i8) -> bool {
    {
        let mut p: *mut i8 = keys;
        while (*p) != 0 {
            let n: usize = strcspn(p, c"|".as_ptr().cast_mut());
            {
                let mut x: *mut i8 = s;
                while (*x) != 0 {
                    if _strnicmp(x, p, n) == 0 {
                        return true;
                    }
                    x = x.add(1);
                }
            }
            {
                let place = &raw mut p;
                *place = (*place).offset(n as isize);
                *place
            };
            if (*p) != 0 {
                p = p.add(1);
            }
        }
    }
    return false;
}

unsafe fn usage(p: *mut Json, tag: *mut Json) -> i32 {
    let kind: *mut i8 = room_kind(app.lib, p, tag);
    if strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"attic".as_ptr().cast_mut()) == 0
    {
        return SKIP_SPACE;
    }
    if strcmp(kind, c"porch".as_ptr().cast_mut()) == 0 {
        return PORCH_SPACE;
    }
    if strcmp(kind, c"garage".as_ptr().cast_mut()) == 0 {
        return GARAGE_SPACE;
    }
    let mut keys: [*mut i8; 9] = [
        c"kitchen".as_ptr().cast_mut(),
        c"bath|powder|toilet|shower|wc".as_ptr().cast_mut(),
        c"laundry".as_ptr().cast_mut(),
        c"closet|pantry|wic|storage".as_ptr().cast_mut(),
        c"hall|corridor|foyer|entry|vestibule".as_ptr().cast_mut(),
        c"dining|nook|breakfast".as_ptr().cast_mut(),
        c"bed|primary|master|guest|nursery".as_ptr().cast_mut(),
        c"living|family|great|den|media|rec|lounge"
            .as_ptr()
            .cast_mut(),
        c"utility|mechanical|furnace".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            if (words(
                text(tag, c"type".as_ptr().cast_mut()),
                *(&raw mut keys as *mut *mut i8).offset(i as isize),
            ) as i32)
                != 0
                || (words(
                    room_name(app.lib, p, tag),
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                ) as i32)
                    != 0
            {
                return KITCHEN_SPACE + i;
            }
            i += 1;
        }
    }
    return GENERAL_SPACE;
}

unsafe fn wet(u: i32) -> bool {
    return u == BATH_SPACE || u == LAUNDRY_SPACE || u == GARAGE_SPACE || u == UTILITY_SPACE;
}

unsafe fn fixture_kind(o: *mut Json) -> i32 {
    if num(o, c"elevation".as_ptr().cast_mut()) > 8.0f64 {
        return NO_FIXTURE;
    }
    let key: *mut i8 = text(o, c"catalogId".as_ptr().cast_mut());
    if words(key, c"fridge|refrigerator|freezer".as_ptr().cast_mut()) {
        return FRIDGE_UNIT;
    }
    if words(key, c"hood|microwave|dishwasher".as_ptr().cast_mut()) {
        return NO_FIXTURE;
    }
    if cabinet_type(o).is_null() {
        if (words(key, c"-range|-oven".as_ptr().cast_mut()) as i32) != 0
            && !words(key, c"wood-stove".as_ptr().cast_mut())
        {
            return RANGE_UNIT;
        }
        if words(key, c"dryer".as_ptr().cast_mut()) {
            return DRYER_UNIT;
        }
        if words(key, c"washer|washing-machine".as_ptr().cast_mut()) {
            return WASHER_UNIT;
        }
        return NO_FIXTURE;
    }
    if num(o, c"height".as_ptr().cast_mut()) > 60.0f64 {
        return TALL_UNIT;
    }
    if num(o, c"height".as_ptr().cast_mut()) < 24.0f64
        || num(o, c"height".as_ptr().cast_mut()) > 44.0f64
    {
        return NO_FIXTURE;
    }
    return if (words(key, c"sink|vanity".as_ptr().cast_mut()) as i32) != 0
        || ((*text(
            get(o, c"props".as_ptr().cast_mut()),
            c"sink".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !is(
                get(o, c"props".as_ptr().cast_mut()),
                c"sink".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ))
    {
        SINK_UNIT
    } else {
        BASE_UNIT
    };
}

unsafe fn valid_host(w: *mut Json) -> bool {
    return !is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"divider".as_ptr().cast_mut(),
    ) && !is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"railing".as_ptr().cast_mut(),
    ) && !is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"deck-railing".as_ptr().cast_mut(),
    ) && !is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"slab-footing".as_ptr().cast_mut(),
    );
}

unsafe fn catalog(key: *mut i8) -> *mut Json {
    return get(get(app.lib.data, c"items".as_ptr().cast_mut()), key);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Context {
    pub p: *mut Json,
    pub level: *mut Json,
    pub cfg: *mut Json,
    pub faces: *mut Faces,
    pub before: i32,
    pub automatic: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Mount {
    pub w: *mut Json,
    pub cab: *mut Json,
    pub point: V,
    pub n: V,
    pub distance: f64,
    pub x: f64,
    pub room: i32,
    pub exterior: bool,
}
unsafe fn mount_near(ctx: *mut Context, p: V, radius: f64) -> Mount {
    let walls: *mut Json = get((*ctx).p, c"walls".as_ptr().cast_mut());
    let mut m: Mount = Mount {
        distance: radius,
        room: -1i32,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), id((*ctx).level)) || !valid_host(w) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let u: V = unit(vec(w));
                let delta: V = sub(p, pt(w, c"a".as_ptr().cast_mut()));
                let mut x: f64 = dot(delta, u);
                let len: f64 = length(vec(w));
                if x <= 0.0f64 || x >= len || len < 2.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let h: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                let d: f64 = cross(u, delta);
                let gap: f64 = fabs(d) - h;
                if gap > m.distance {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                x = clamp(round(x), 1.0f64, len - 1.0f64);
                let n: V = mul(perp(u), ((if d < 0.0f64 { (-1i32) } else { 1 }) as f64));
                let q: V = add(along(w, x), mul(n, h));
                let r: i32 = room_at((*ctx).faces, add(q, mul(n, 6.0f64)));
                let kind: *mut i8 = (if r < 0 {
                    c"exterior".as_ptr().cast_mut()
                } else {
                    room_kind(
                        app.lib,
                        (*ctx).p,
                        (*(*(*ctx).faces).room.offset(r as isize)).tag,
                    )
                });
                m = Mount {
                    w: w,
                    cab: null_mut::<Json>(),
                    point: q,
                    n: n,
                    distance: gap,
                    x: x,
                    room: r,
                    exterior: strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
                        || strcmp(kind, c"porch".as_ptr().cast_mut()) == 0,
                };
            }
            i += 1;
        }
    }
    return m;
}

unsafe fn counter_at(ctx: *mut Context, m: Mount) -> *mut Json {
    let objs: *mut Json = get((*ctx).p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objs) {
            {
                let o: *mut Json = at(objs, i);
                let k: i32 = fixture_kind(o);
                if (k != BASE_UNIT && k != SINK_UNIT)
                    || !is(o, c"levelId".as_ptr().cast_mut(), id((*ctx).level))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let c: Cabinet = cabinet((*ctx).p, o);
                let r: V = sub(m.point, sub(c.center, mul(c.d, c.depth * 0.5f64)));
                if dot(c.d, m.n) > 0.9f64
                    && fabs(dot(r, c.d)) <= 4.0f64
                    && fabs(dot(r, c.u)) <= c.width * 0.5f64
                {
                    return o;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn cabinet_side(ctx: *mut Context, p: V) -> Mount {
    let mut best: Mount = Mount {
        distance: 8.0f64,
        ..zeroed()
    };
    let objs: *mut Json = get((*ctx).p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objs) {
            {
                let o: *mut Json = at(objs, i);
                if cabinet_type(o).is_null()
                    || !is(o, c"levelId".as_ptr().cast_mut(), id((*ctx).level))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let c: Cabinet = cabinet((*ctx).p, o);
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < 3 {
                        {
                            let n: V = if j == 2 {
                                mul(c.d, -1i32 as f64)
                            } else {
                                mul(c.u, (if j != 0 { (-1i32) } else { 1 }) as f64)
                            };
                            let u: V = perp(n);
                            let half: f64 = (if j == 2 { c.width } else { c.depth }) * 0.5f64;
                            let depth: f64 = (if j == 2 { c.depth } else { c.width }) * 0.5f64;
                            let mid: V = add(c.center, mul(n, depth));
                            let d: V = sub(p, mid);
                            let out: f64 = dot(d, n);
                            if (out < (-1i32 as f64)
                                || out > best.distance
                                || fabs(dot(d, u)) > half
                                || half < 3.0f64)
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let spot: V =
                                add(mid, mul(u, clamp(dot(d, u), 3.0f64 - half, half - 3.0f64)));
                            let probe: V = add(spot, mul(n, 0.75f64));
                            if !mount_near(ctx, probe, 1.5f64).w.is_null() {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut blocked: bool = false;
                            {
                                let mut k: i32 = 0;
                                'cycle3: while k < count(objs) {
                                    {
                                        let other: *mut Json = at(objs, k);
                                        if k == i
                                            || cabinet_type(other).is_null()
                                            || !is(
                                                other,
                                                c"levelId".as_ptr().cast_mut(),
                                                id((*ctx).level),
                                            )
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let a: Cabinet = cabinet((*ctx).p, other);
                                        if fabs(dot(sub(probe, a.center), a.u)) < a.width * 0.5f64
                                            && fabs(dot(sub(probe, a.center), a.d))
                                                < a.depth * 0.5f64
                                        {
                                            blocked = true;
                                            break 'cycle3;
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            if !blocked {
                                best = Mount {
                                    cab: o,
                                    point: spot,
                                    n: n,
                                    distance: out,
                                    ..zeroed()
                                };
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return best;
}

unsafe fn conflict(ctx: *mut Context, m: Mount, it: *mut Json, center: f64) -> bool {
    let ops: *mut Json = get((*ctx).p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(m.w))
                    || fabs(m.x - num(o, c"offset".as_ptr().cast_mut()))
                        >= (num(it, c"width".as_ptr().cast_mut())
                            + num(o, c"width".as_ptr().cast_mut()))
                            * 0.5f64
                            + 1.0f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let h: f64 = 0.5f64 * num(it, c"height".as_ptr().cast_mut());
                if !is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"window".as_ptr().cast_mut(),
                ) || (center + h > num(o, c"sill".as_ptr().cast_mut()) - 0.5f64
                    && center - h
                        < num(o, c"sill".as_ptr().cast_mut())
                            + num(o, c"height".as_ptr().cast_mut())
                            + 0.5f64)
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn drag_device(o: *mut Json, pos: V) -> bool {
    if !is(
        device_meta(o),
        c"mount".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    ) {
        return false;
    }
    let mut ctx: Context = Context {
        p: plan(),
        level: floor_data(),
        cfg: get(settings(plan()), c"electrical".as_ptr().cast_mut()),
        faces: &raw mut app.faces,
        before: 0,
        ..zeroed()
    };
    let m: Mount = mount_near(&raw mut ctx, pos, 36.0f64);
    if m.w.is_null()
        || (conflict(
            &raw mut ctx,
            m,
            o,
            num(o, c"elevation".as_ptr().cast_mut())
                + num(o, c"height".as_ptr().cast_mut()) * 0.5f64,
        ) as i32)
            != 0
    {
        return false;
    }
    attach_device(
        o,
        m.w,
        ((if cross(vec(m.w), m.n) < 0.0f64 {
            (-1i32)
        } else {
            1
        }) as f64),
        m.x,
    );
    return true;
}

unsafe fn place(
    ctx: *mut Context,
    it: *mut Json,
    slot: *mut i8,
    q: V,
    rotation: f64,
    preview: bool,
) -> *mut Json {
    if it.is_null()
        || (flag(
            get((*ctx).p, c"layerLocks".as_ptr().cast_mut()),
            text(it, c"layer".as_ptr().cast_mut()),
        ) as i32)
            != 0
    {
        return null_mut::<Json>();
    }
    if ((*ctx).automatic as i32) != 0
        && count(get((*ctx).p, c"objects".as_ptr().cast_mut())) - (*ctx).before >= 4096
    {
        return null_mut::<Json>();
    }
    let mut o: *mut Json = null_mut::<Json>();
    if preview {
        o = node(OBJECT);
        setstr(o, c"catalogId".as_ptr().cast_mut(), id(it));
        setstr(o, c"levelId".as_ptr().cast_mut(), id((*ctx).level));
        setxy(o, q);
        setnum(o, c"rotation".as_ptr().cast_mut(), rotation);
        let mut fields: [*mut i8; 4] = [
            c"width".as_ptr().cast_mut(),
            c"depth".as_ptr().cast_mut(),
            c"height".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                setnum(
                    o,
                    *(&raw mut fields as *mut *mut i8).offset(i as isize),
                    num(it, *(&raw mut fields as *mut *mut i8).offset(i as isize)),
                );
                i += 1;
            }
        }
        if !get(it, c"defaultProps".as_ptr().cast_mut()).is_null() {
            put(
                o,
                c"props".as_ptr().cast_mut(),
                copy(get(it, c"defaultProps".as_ptr().cast_mut())),
            );
        }
    } else {
        o = new_item((*ctx).p, (*ctx).level, it, q, rotation);
    }
    if !slot.is_null() {
        device_defaults((*ctx).p, o, slot);
    }
    return o;
}

unsafe fn ceiling_height(ctx: *mut Context, q: V) -> f64 {
    let i: i32 = room_at((*ctx).faces, q);
    let h: f64 = num((*ctx).level, c"height".as_ptr().cast_mut());
    if i < 0 {
        return h;
    }
    let tag: *mut Json = (*(*(*ctx).faces).room.offset(i as isize)).tag;
    let c: *mut Json = get(tag, c"ceiling".as_ptr().cast_mut());
    if (is(
        c,
        c"type".as_ptr().cast_mut(),
        c"vaulted".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            c,
            c"type".as_ptr().cast_mut(),
            c"cathedral".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let mut floor_z: f64 = 0.0f64;
        let top: f64 = ceiling_at(
            app.lib,
            (*ctx).p,
            (*ctx).level,
            (*ctx).faces,
            q,
            &raw mut floor_z,
        );
        return top - floor_z;
    }
    return room_low_ceiling((*ctx).faces, i, h) - room_floor_offset(tag);
}

unsafe fn placed_free(
    ctx: *mut Context,
    it: *mut Json,
    slot: *mut i8,
    q: V,
    rotation: f64,
    preview: bool,
) -> *mut Json {
    let o: *mut Json = place(ctx, it, slot, q, rotation, preview);
    if !o.is_null()
        && (is(
            it,
            c"mount".as_ptr().cast_mut(),
            c"ceiling".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setnum(
            o,
            c"elevation".as_ptr().cast_mut(),
            fmax(
                0.0f64,
                ceiling_height(ctx, q) - num(o, c"height".as_ptr().cast_mut()),
            ),
        );
    }
    if !o.is_null()
        && (is(
            it,
            c"id".as_ptr().cast_mut(),
            c"el-added-light".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setnum(
            o,
            c"elevation".as_ptr().cast_mut(),
            fmax(
                0.0f64,
                fmax(12.0f64, ceiling_height(ctx, q) - 12.0f64)
                    - num(o, c"height".as_ptr().cast_mut()) * 0.5f64,
            ),
        );
    }
    return o;
}

unsafe fn placed_on(
    ctx: *mut Context,
    it: *mut Json,
    slot: *mut i8,
    m: Mount,
    center: f64,
    preview: bool,
) -> *mut Json {
    if it.is_null() || (!m.w.is_null() && (conflict(ctx, m, it, center) as i32) != 0) {
        return null_mut::<Json>();
    }
    let pos: V = add(
        m.point,
        mul(m.n, num(it, c"depth".as_ptr().cast_mut()) * 0.5f64),
    );
    let o: *mut Json = place(ctx, it, slot, pos, atan2(-m.n.x, m.n.y), preview);
    if o.is_null() {
        return null_mut::<Json>();
    }
    if !m.w.is_null() {
        attach_device(
            o,
            m.w,
            ((if cross(vec(m.w), m.n) < 0.0f64 {
                (-1i32)
            } else {
                1
            }) as f64),
            m.x,
        );
    }
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        fmax(
            0.0f64,
            center - num(o, c"height".as_ptr().cast_mut()) * 0.5f64,
        ),
    );
    return o;
}

unsafe fn place_device(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    q: V,
    cmd: i32,
    mut item: *mut Json,
    preview: bool,
    hit: *mut PaintHit,
) -> *mut Json {
    if faces.is_null() || level.is_null() {
        return null_mut::<Json>();
    }
    let cfg: *mut Json = get(settings(p), c"electrical".as_ptr().cast_mut());
    let mut ctx: Context = Context {
        p: p,
        level: level,
        cfg: cfg,
        faces: faces,
        before: 0,
        ..zeroed()
    };
    let use_: bool = option(cfg, c"useDefaultHeights".as_ptr().cast_mut(), true);
    let specific: bool = cmd < EL_OUTLET || cmd > EL_ADD_LIGHT;
    if cmd == EL_ADD_LIGHT
        || ((specific as i32) != 0
            && !is(
                item,
                c"mount".as_ptr().cast_mut(),
                c"wall".as_ptr().cast_mut(),
            ))
    {
        return placed_free(
            &raw mut ctx,
            item,
            null_mut::<i8>(),
            q,
            app.placement_angle,
            preview,
        );
    }
    let mut m: Mount = mount_near(
        &raw mut ctx,
        q,
        (if !hit.is_null() {
            6
        } else {
            (if cmd == EL_LIGHT { 8 } else { 14 })
        }) as f64,
    );
    let mut slot: *mut i8 = null_mut::<i8>();
    let light: bool = cmd == EL_LIGHT;
    let sw: bool = cmd == EL_SWITCH;
    if m.w.is_null() && !light && !specific {
        m = cabinet_side(&raw mut ctx, q);
    }
    if m.w.is_null() && m.cab.is_null() {
        if specific {
            return placed_free(
                &raw mut ctx,
                item,
                null_mut::<i8>(),
                q,
                app.placement_angle,
                preview,
            );
        }
        if (sw as i32) != 0 || !hit.is_null() {
            return null_mut::<Json>();
        }
        let room: i32 = room_at(faces, q);
        let u: i32 = (if room < 0 {
            SKIP_SPACE
        } else {
            usage(p, (*(*faces).room.offset(room as isize)).tag)
        });
        let outside_room: bool = (room < 0
            || strcmp(
                room_kind(app.lib, p, (*(*faces).room.offset(room as isize)).tag),
                c"exterior".as_ptr().cast_mut(),
            ) == 0);
        if light {
            slot = if (outside_room as i32) != 0 {
                c"lightPath".as_ptr().cast_mut()
            } else {
                c"lightCeiling".as_ptr().cast_mut()
            };
        } else if outside_room {
            return null_mut::<Json>();
        } else if u == GARAGE_SPACE && cmd == EL_OUTLET {
            return placed_free(
                &raw mut ctx,
                catalog(c"el-outlet-ceiling".as_ptr().cast_mut()),
                null_mut::<i8>(),
                q,
                app.placement_angle,
                preview,
            );
        } else {
            slot = c"outletFloor".as_ptr().cast_mut();
        }
        return placed_free(
            &raw mut ctx,
            electrical_slot(p, slot),
            slot,
            q,
            app.placement_angle,
            preview,
        );
    }
    let cab: *mut Json = if !m.w.is_null() {
        counter_at(&raw mut ctx, m)
    } else {
        null_mut::<Json>()
    };
    let u: i32 = if !m.w.is_null() && m.room >= 0 {
        usage(p, (*(*faces).room.offset(m.room as isize)).tag)
    } else {
        GENERAL_SPACE
    };
    let counter: bool = !cab.is_null() && fixture_kind(cab) != SINK_UNIT;
    if !specific {
        if sw {
            slot = if (m.exterior as i32) != 0 {
                c"switchExterior".as_ptr().cast_mut()
            } else {
                c"switch".as_ptr().cast_mut()
            };
        } else if light {
            slot = if (m.exterior as i32) != 0 {
                c"lightExterior".as_ptr().cast_mut()
            } else {
                c"lightWall".as_ptr().cast_mut()
            };
        } else if cmd == EL_220 {
            slot = c"outlet220".as_ptr().cast_mut();
        } else if m.exterior {
            slot = c"outletExterior".as_ptr().cast_mut();
        } else {
            slot = if (counter as i32) != 0 || cmd == EL_GFCI || (wet(u) as i32) != 0 {
                c"outletGfci".as_ptr().cast_mut()
            } else {
                c"outlet110".as_ptr().cast_mut()
            };
        }
        item = electrical_slot(p, slot);
    }
    if item.is_null() {
        return null_mut::<Json>();
    }
    let h: f64 = num(item, c"height".as_ptr().cast_mut()) * 0.5f64;
    let mut center: f64 = number(
        get(item, c"electrical".as_ptr().cast_mut()),
        c"center".as_ptr().cast_mut(),
        num(item, c"elevation".as_ptr().cast_mut()) + h,
    );
    let click: f64 = if !hit.is_null() {
        ((*hit).elevation
            - num(level, c"elevation".as_ptr().cast_mut())
            - room_offset(p, level, faces, q))
    } else {
        0.0f64
    };
    if !m.cab.is_null() {
        let z: f64 = num(m.cab, c"elevation".as_ptr().cast_mut());
        let lo: f64 = z + h + 0.5f64;
        let hi: f64 = (z + num(m.cab, c"height".as_ptr().cast_mut())) - h - 0.5f64;
        center = z
            + (if (use_ as i32) != 0 {
                number(cfg, c"cabinetSide".as_ptr().cast_mut(), 32.0f64)
            } else {
                center
            });
        if !hit.is_null() && fabs(click - center) > 8.0f64 {
            center = click;
        }
        center = if hi < lo {
            ((hi + lo) * 0.5f64)
        } else {
            clamp(center, lo, hi)
        };
    } else if !specific && !light && (use_ as i32) != 0 {
        if counter {
            let c: Cabinet = cabinet(p, cab);
            center =
                c.z + c.height + c.thick + number(cfg, c"aboveCabinet".as_ptr().cast_mut(), 6.0f64);
        } else if sw {
            center = number(cfg, c"switchHeight".as_ptr().cast_mut(), 48.0f64);
        } else if u == GARAGE_SPACE && cmd == EL_OUTLET {
            center = number(cfg, c"garageHeight".as_ptr().cast_mut(), 48.0f64);
        } else {
            center = number(cfg, c"outletHeight".as_ptr().cast_mut(), 14.0f64);
        }
    }
    if m.cab.is_null() && !hit.is_null() && fabs(click - center) > 8.0f64 {
        center = fmax(h + 0.5f64, click);
    }
    return placed_on(&raw mut ctx, item, slot, m, center, preview);
}

#[no_mangle]
pub unsafe extern "C" fn device_at(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    q: V,
    cmd: i32,
    item: *mut Json,
    preview: bool,
) -> *mut Json {
    return place_device(
        p,
        level,
        faces,
        q,
        cmd,
        item,
        preview,
        null_mut::<PaintHit>(),
    );
}

const GLAZING: i32 = -3;
const DOORWAY: i32 = -2;
const OBSTACLE: i32 = -1;
#[repr(C)]
#[derive(Copy, Clone)]
struct Mark {
    pub lo: f64,
    pub hi: f64,
    pub z: f64,
    pub kind: i32,
    pub source: *mut Json,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Edge {
    pub wall: *mut Json,
    pub a: V,
    pub u: V,
    pub n: V,
    pub len: f64,
    pub mark: *mut Mark,
    pub count: i32,
    pub cap: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Piece {
    pub edge: i32,
    pub lo: f64,
    pub hi: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Pieces {
    pub a: *mut Piece,
    pub n: i32,
    pub cap: i32,
}
unsafe fn mark(e: *mut Edge, lo: f64, hi: f64, z: f64, kind: i32, source: *mut Json) {
    if hi < 0.0f64 || lo > (*e).len || hi - lo < 0.01f64 || (*e).count >= 32768 {
        return;
    }
    if (*e).count == (*e).cap {
        (*e).cap = if (*e).cap != 0 { ((*e).cap * 2) } else { 8 };
        (*e).mark = (resize(
            (*e).mark as *mut c_void,
            (((*e).cap as usize) * size_of::<Mark>()),
        ) as *mut Mark);
    }
    (*(*e).mark.offset({
        let place = &raw mut (*e).count;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Mark {
        lo: lo,
        hi: hi,
        z: z,
        kind: kind,
        source: source,
    };
}

unsafe extern "C" fn by_start(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut Mark)).lo - (*(b as *mut Mark)).lo;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn usable(pieces: *mut Pieces, index: i32, a: f64, b: f64) {
    if b - a <= 0.5f64 || (*pieces).n >= 65536 {
        return;
    }
    if (*pieces).n == (*pieces).cap {
        (*pieces).cap = if (*pieces).cap != 0 {
            (2 * (*pieces).cap)
        } else {
            16
        };
        (*pieces).a = (resize(
            (*pieces).a as *mut c_void,
            (((*pieces).cap as usize) * size_of::<Piece>()),
        ) as *mut Piece);
    }
    (*(*pieces).a.offset({
        let place = &raw mut (*pieces).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Piece {
        edge: index,
        lo: a,
        hi: b,
    };
}

unsafe fn edges_of(ctx: *mut Context, r: Room, pieces: *mut Pieces) -> *mut Edge {
    if r.edges.is_null() || r.n < 3 {
        return null_mut::<Edge>();
    }
    let edges: *mut Edge = (calloc(r.n as usize, size_of::<Edge>()) as *mut Edge);
    if edges.is_null() {
        return null_mut::<Edge>();
    }
    let ops: *mut Json = get((*ctx).p, c"openings".as_ptr().cast_mut());
    let objects: *mut Json = get((*ctx).p, c"objects".as_ptr().cast_mut());
    let mut first: i32 = 0;
    {
        let mut i: i32 = 1;
        while i < r.n {
            {
                let x: f64 = round((*r.p.offset(i as isize)).x * 100.0f64);
                let y: f64 = round((*r.p.offset(first as isize)).x * 100.0f64);
                if (x < y
                    || (x == y && (*r.p.offset(i as isize)).y < (*r.p.offset(first as isize)).y))
                {
                    first = i;
                }
            }
            i += 1;
        }
    }
    {
        let mut k: i32 = 0;
        'cycle2: while k < r.n {
            {
                let i: i32 = (first + k) % r.n;
                let span: Stretch = *(*(*ctx).faces)
                    .edge
                    .offset(((*r.edges.offset(i as isize)) / 2) as isize);
                let e: *mut Edge = edges.offset(k as isize);
                let a: V = *r.p.offset(i as isize);
                let b: V = *r.p.offset(((i + 1) % r.n) as isize);
                let u: V = unit(sub(b, a));
                (*e).a = a;
                (*e).len = dist(a, b);
                (*e).u = u;
                (*e).n = perp(u);
                (*e).wall = span.wall;
                if !valid_host((*e).wall) || (*e).len < 0.01f64 {
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let lo: f64 = dist(pt((*e).wall, c"a".as_ptr().cast_mut()), span.a);
                let hi: f64 = dist(pt((*e).wall, c"a".as_ptr().cast_mut()), span.b);
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(ops) {
                        {
                            let o: *mut Json = at(ops, j);
                            let off: f64 = num(o, c"offset".as_ptr().cast_mut());
                            if !is(o, c"wallId".as_ptr().cast_mut(), id((*e).wall))
                                || off < lo - 0.5f64
                                || off > hi + 0.5f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let center: f64 = dot(sub(along((*e).wall, off), a), u);
                            let half: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                            let kind: i32 = if !is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"window".as_ptr().cast_mut(),
                            ) {
                                DOORWAY
                            } else {
                                (if num(o, c"sill".as_ptr().cast_mut()) < 18.0f64 {
                                    OBSTACLE
                                } else {
                                    GLAZING
                                })
                            };
                            mark(
                                e,
                                center - half,
                                center + half,
                                num(o, c"sill".as_ptr().cast_mut()),
                                kind,
                                o,
                            );
                        }
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < (*ctx).before {
                        {
                            let o: *mut Json = at(objects, j);
                            if !is(o, c"levelId".as_ptr().cast_mut(), id((*ctx).level)) {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let kind: i32 = fixture_kind(o);
                            if kind == 0 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let c: Cabinet = cabinet((*ctx).p, o);
                            let d: V = sub(c.center, a);
                            let offset: f64 = dot(d, (*e).n);
                            let mut s: f64 = dot(d, u);
                            let x: f64 = dot(c.u, (*e).n);
                            if fabs(x) >= 0.95f64 {
                                let side: V = sub(
                                    d,
                                    mul(
                                        c.u,
                                        ((if x > 0.0f64 { 1 } else { (-1i32) }) as f64)
                                            * c.width
                                            * 0.5f64,
                                    ),
                                );
                                let t: f64 = dot(side, (*e).n);
                                let mid: f64 = dot(side, u);
                                if (t >= (-1i32 as f64) && t <= 4.0f64) {
                                    mark(
                                        e,
                                        mid - c.depth * 0.5f64,
                                        mid + c.depth * 0.5f64,
                                        0.0f64,
                                        OBSTACLE,
                                        o,
                                    );
                                }
                            }
                            if fabs(dot(c.u, u)) < 0.95f64
                                || dot(c.d, (*e).n) < 0.9f64
                                || fabs(offset - dot(c.d, (*e).n) * c.depth * 0.5f64) > 4.0f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            s -= dot(c.d, u) * c.depth * 0.5f64;
                            let x0: f64 = fmax(0.0f64, s - c.width * 0.5f64);
                            let x1: f64 = fmin((*e).len, s + c.width * 0.5f64);
                            if x1 - x0 >= 1.0f64 {
                                mark(e, x0, x1, c.z + c.height + c.thick, kind, o);
                            }
                        }
                        j += 1;
                    }
                }
                if (*e).count > 1 {
                    qsort(
                        (*e).mark as *mut c_void,
                        (*e).count as usize,
                        size_of::<Mark>(),
                        by_start as *mut c_void,
                    );
                }
                let mut start: f64 = 0.0f64;
                {
                    let mut j: i32 = 0;
                    'cycle5: while j < (*e).count {
                        {
                            let m: Mark = *(*e).mark.offset(j as isize);
                            if m.kind == GLAZING {
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            usable(pieces, k, start, fmin(m.lo, (*e).len));
                            start = fmax(start, m.hi);
                        }
                        j += 1;
                    }
                }
                usable(pieces, k, start, (*e).len);
            }
            k += 1;
        }
    }
    return edges;
}

unsafe fn position(e: *mut Edge, s: f64) -> V {
    return add((*e).a, mul((*e).u, s));
}

unsafe fn clear_glass(e: *mut Edge, s: *mut f64, height: *mut f64, lo: f64, hi: f64) {
    {
        let mut j: i32 = 0;
        'cycle1: while j < (*e).count {
            {
                let m: Mark = *(*e).mark.offset(j as isize);
                if m.kind != GLAZING
                    || m.z >= (*height) + 3.5f64
                    || (*s) < m.lo - 3.5f64
                    || (*s) > m.hi + 3.5f64
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let a: f64 = m.lo - 4.5f64;
                let b: f64 = m.hi + 4.5f64;
                if a >= lo && a <= hi && (b > hi || fabs(a - (*s)) <= fabs(b - (*s))) {
                    (*s) = a;
                } else if b <= hi && b >= lo {
                    (*s) = b;
                } else {
                    (*height) = fmax(8.5f64, m.z - 4.5f64);
                }
            }
            j += 1;
        }
    }
}

unsafe fn existing(ctx: *mut Context, pos: V, n: V, light: bool) -> bool {
    let objs: *mut Json = get((*ctx).p, c"objects".as_ptr().cast_mut());
    let end: i32 = if (light as i32) != 0 {
        count(objs)
    } else {
        (*ctx).before
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < end {
            {
                let o: *mut Json = at(objs, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id((*ctx).level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if light {
                    if (dist(xy(o), pos) < 18.0f64
                        && (is(
                            definition(app.lib, o),
                            c"mount".as_ptr().cast_mut(),
                            c"ceiling".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        && (has_lights(o) as i32) != 0)
                    {
                        return true;
                    }
                } else if is(
                    device_meta(o),
                    c"kind".as_ptr().cast_mut(),
                    c"outlet".as_ptr().cast_mut(),
                ) {
                    let f: V = rotate(v(0.0f64, 1.0f64), num(o, c"rotation".as_ptr().cast_mut()));
                    if dot(n, f) > 0.5f64
                        && dist(
                            pos,
                            sub(xy(o), mul(f, num(o, c"depth".as_ptr().cast_mut()) * 0.5f64)),
                        ) < 24.0f64
                    {
                        return true;
                    }
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn station(
    ctx: *mut Context,
    e: *mut Edge,
    x: f64,
    height: f64,
    item: *mut i8,
) -> *mut Json {
    let point0: V = position(e, x);
    let slot: bool = strncmp(item, c"el-".as_ptr().cast_mut(), 3usize) != 0;
    let it: *mut Json = if (slot as i32) != 0 {
        electrical_slot((*ctx).p, item)
    } else {
        catalog(item)
    };
    if it.is_null()
        || ((is(
            get(it, c"electrical".as_ptr().cast_mut()),
            c"kind".as_ptr().cast_mut(),
            c"outlet".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && (existing(ctx, point0, (*e).n, false) as i32) != 0)
    {
        return null_mut::<Json>();
    }
    let m: Mount = Mount {
        w: (*e).wall,
        point: point0,
        n: (*e).n,
        x: dot(
            sub(point0, pt((*e).wall, c"a".as_ptr().cast_mut())),
            unit(vec((*e).wall)),
        ),
        ..zeroed()
    };
    return placed_on(
        ctx,
        it,
        (if (slot as i32) != 0 {
            item
        } else {
            null_mut::<i8>()
        }),
        m,
        height,
        false,
    );
}

unsafe fn connected(edges: *mut Edge, n: i32, p: Piece, q: Piece) -> bool {
    return (p.hi >= (*edges.offset(p.edge as isize)).len - 0.5f64
        && q.lo <= 0.5f64
        && q.edge == ((p.edge + 1) % n));
}

unsafe fn counter_spots(ctx: *mut Context, e: *mut Edge, run: Mark, use_: i32) {
    let length0: f64 = run.hi - run.lo;
    if length0 < 12.0f64 {
        return;
    }
    let n: i32 = clamp(ceil(length0 / 48.0f64 - 1e-09f64), 1.0f64, 1024.0f64) as i32;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut x: f64 = run.lo + (length0 * ((i as f64) + 0.5f64)) / (n as f64);
                let mut h: f64 =
                    run.z + number((*ctx).cfg, c"aboveCabinet".as_ptr().cast_mut(), 6.0f64);
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < (*e).count {
                        {
                            let m: Mark = *(*e).mark.offset(j as isize);
                            if m.kind != SINK_UNIT {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let sink: f64 = (m.lo + m.hi) * 0.5f64;
                            if fabs(x - sink) >= 12.0f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let a: bool = sink - 15.0f64 >= run.lo + 3.0f64;
                            let b: bool = sink + 15.0f64 <= run.hi - 3.0f64;
                            if (b as i32) != 0 && (x >= sink || !a) {
                                x = sink + 15.0f64;
                            } else if a {
                                x = sink - 15.0f64;
                            }
                        }
                        j += 1;
                    }
                }
                clear_glass(e, &raw mut x, &raw mut h, run.lo + 3.0f64, run.hi - 3.0f64);
                station(
                    ctx,
                    e,
                    x,
                    h,
                    if (wet(use_) as i32) != 0 || use_ == KITCHEN_SPACE {
                        c"outletGfci".as_ptr().cast_mut()
                    } else {
                        c"outlet110".as_ptr().cast_mut()
                    },
                );
            }
            i += 1;
        }
    }
}

unsafe fn service_counter(
    ctx: *mut Context,
    room: Room,
    e: *mut Edge,
    use_: i32,
    vanity: *mut *mut Json,
    nlights: *mut i32,
) -> bool {
    let mut any: bool = false;
    let mut run: Mark = zeroed::<Mark>();
    let mut active: bool = false;
    {
        let mut j: i32 = 0;
        'cycle1: while j <= (*e).count {
            {
                let end: bool = j == (*e).count;
                let m: Mark = (if (end as i32) != 0 {
                    zeroed::<Mark>()
                } else {
                    (*(*e).mark.offset(j as isize))
                });
                if !end && (m.kind == BASE_UNIT || m.kind == SINK_UNIT) {
                    if vanity.is_null() && m.kind == SINK_UNIT {
                        let pos: V = add(
                            position(e, (m.lo + m.hi) * 0.5f64),
                            mul((*e).n, num(m.source, c"depth".as_ptr().cast_mut()) * 0.5f64),
                        );
                        if (inside(pos, room.p, room.n) as i32) != 0
                            && !existing(ctx, pos, v(0.0f64, 0.0f64), true)
                        {
                            placed_free(
                                ctx,
                                electrical_slot((*ctx).p, c"lightSink".as_ptr().cast_mut()),
                                c"lightSink".as_ptr().cast_mut(),
                                pos,
                                0.0f64,
                                false,
                            );
                        }
                    }
                    if ((active as i32) != 0 && m.lo <= run.hi + 3.0f64) {
                        run.hi = fmax(m.hi, run.hi);
                        run.z = fmax(m.z, run.z);
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                    if !active {
                        active = true;
                        run = m;
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                } else if !end {
                    if vanity.is_null() && m.kind >= FRIDGE_UNIT && m.kind <= WASHER_UNIT {
                        let mut keys: [*mut i8; 4] = [
                            if use_ == LAUNDRY_SPACE {
                                c"outletGfci".as_ptr().cast_mut()
                            } else {
                                c"outlet110".as_ptr().cast_mut()
                            },
                            c"outlet220".as_ptr().cast_mut(),
                            c"el-outlet-dryer".as_ptr().cast_mut(),
                            c"outletGfci".as_ptr().cast_mut(),
                        ];
                        let mut h: [f64; 4] = [44.0f64, 6.0f64, 30.0f64, 42.0f64];
                        let idx: i32 = m.kind - FRIDGE_UNIT;
                        station(
                            ctx,
                            e,
                            (m.lo + m.hi) * 0.5f64,
                            *(&raw mut h as *mut f64).offset(idx as isize),
                            *(&raw mut keys as *mut *mut i8).offset(idx as isize),
                        );
                    }
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if active {
                    if vanity.is_null() {
                        counter_spots(ctx, e, run, use_);
                        {
                            let place = &raw mut any;
                            *place = ((*place as i32) | ((run.hi - run.lo >= 12.0f64) as i32)) != 0;
                            *place
                        };
                    } else if run.hi - run.lo >= 18.0f64 && (*nlights) < 32 {
                        let o: *mut Json = station(
                            ctx,
                            e,
                            (run.lo + run.hi) * 0.5f64,
                            80.0f64,
                            c"el-light-vanity".as_ptr().cast_mut(),
                        );
                        if !o.is_null() {
                            (*vanity.offset({
                                let place = nlights;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = o;
                        }
                    }
                }
                run = m;
            }
            j += 1;
        }
    }
    return any;
}

unsafe fn wall_outlets(
    ctx: *mut Context,
    mut room: Room,
    edges: *mut Edge,
    pieces: Pieces,
    use_: i32,
) {
    if use_ == PORCH_SPACE || use_ == CLOSET_SPACE || use_ == SKIP_SPACE {
        return;
    }
    let mut counter: bool = false;
    {
        let mut i: i32 = 0;
        while i < room.n {
            {
                let place = &raw mut counter;
                *place = (((*place as i32)
                    | (service_counter(
                        ctx,
                        room,
                        edges.offset(i as isize),
                        use_,
                        null_mut::<*mut Json>(),
                        null_mut::<i32>(),
                    ) as i32))
                    != 0);
                *place
            };
            i += 1;
        }
    }
    if pieces.n == 0 || (use_ == BATH_SPACE && (counter as i32) != 0) {
        return;
    }
    let bounds0: Bounds = room_bounds(&raw mut room);
    let size: V = sub(bounds0.hi, bounds0.lo);
    if use_ == HALL_SPACE && fmax(size.x, size.y) < 120.0f64 {
        return;
    }
    let list: *mut Piece = pieces.a;
    let n: i32 = pieces.n;
    let mut first: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            if !connected(
                edges,
                room.n,
                *list.offset(i as isize),
                *list.offset(((i + 1) % n) as isize),
            ) {
                first = (i + 1) % n;
                break 'cycle2;
            }
            i += 1;
        }
    }
    let one: bool = use_ == HALL_SPACE || use_ == BATH_SPACE;
    let mut best: i32 = 0;
    let mut longest: f64 = 0.0f64;
    {
        let mut pass: i32 = 0;
        while (pass < (if (one as i32) != 0 { 2 } else { 1 })) {
            {
                {
                    let mut i: i32 = 0;
                    'cycle4: while i < n {
                        let start: i32 = i;
                        let mut length0: f64 = 0.0f64;
                        'cycle5: loop {
                            {
                                let p: Piece = *list.offset(((first + i) % n) as isize);
                                length0 += p.hi - p.lo;
                                i += 1;
                                if i == n
                                    || !connected(
                                        edges,
                                        room.n,
                                        p,
                                        *list.offset(((first + i) % n) as isize),
                                    )
                                {
                                    break 'cycle5;
                                }
                            }
                            if !(i < n) {
                                break;
                            }
                        }
                        if (one as i32) != 0 && pass == 0 {
                            if length0 > longest {
                                longest = length0;
                                best = start;
                            }
                            {
                                continue 'cycle4;
                            }
                        }
                        if (((one as i32) != 0 && start != best)
                            || length0 < ((if use_ == BATH_SPACE { 12 } else { 24 }) as f64))
                        {
                            {
                                continue 'cycle4;
                            }
                        }
                        let count0: i32 = if (one as i32) != 0 {
                            1
                        } else {
                            (clamp(ceil(length0 / 144.0f64 - 1e-09f64), 1.0f64, 2048.0f64) as i32)
                        };
                        let mut at0: f64 = 0.0f64;
                        let mut j: i32 = start;
                        {
                            let mut k: i32 = 0;
                            while k < count0 {
                                {
                                    let d: f64 =
                                        (length0 * ((k as f64) + 0.5f64)) / (count0 as f64);
                                    let mut p: Piece = *list.offset(((first + j) % n) as isize);
                                    while j + 1 < i && d > ((at0 + p.hi) - p.lo) + 1e-09f64 {
                                        at0 += p.hi - p.lo;
                                        j += 1;
                                        p = *list.offset(((first + j) % n) as isize);
                                    }
                                    let e: *mut Edge = edges.offset(p.edge as isize);
                                    let lo: f64 = if p.lo < 0.5f64 { 6.0f64 } else { p.lo };
                                    let hi: f64 = if p.hi > (*e).len - 0.5f64 {
                                        ((*e).len - 6.0f64)
                                    } else {
                                        p.hi
                                    };
                                    let mut x: f64 = if hi < lo {
                                        ((p.lo + p.hi) * 0.5f64)
                                    } else {
                                        clamp((p.lo + d) - at0, lo, hi)
                                    };
                                    let mut h: f64 = if use_ == BATH_SPACE {
                                        (36.0f64
                                            + number(
                                                (*ctx).cfg,
                                                c"aboveCabinet".as_ptr().cast_mut(),
                                                6.0f64,
                                            ))
                                    } else {
                                        (if use_ == GARAGE_SPACE {
                                            number(
                                                (*ctx).cfg,
                                                c"garageHeight".as_ptr().cast_mut(),
                                                48.0f64,
                                            )
                                        } else {
                                            number(
                                                (*ctx).cfg,
                                                c"outletHeight".as_ptr().cast_mut(),
                                                14.0f64,
                                            )
                                        })
                                    };
                                    clear_glass(
                                        e,
                                        &raw mut x,
                                        &raw mut h,
                                        p.lo + 3.0f64,
                                        p.hi - 3.0f64,
                                    );
                                    station(
                                        ctx,
                                        e,
                                        x,
                                        h,
                                        if (wet(use_) as i32) != 0 {
                                            c"outletGfci".as_ptr().cast_mut()
                                        } else {
                                            c"outlet110".as_ptr().cast_mut()
                                        },
                                    );
                                }
                                k += 1;
                            }
                        }
                    }
                }
            }
            pass += 1;
        }
    }
}

unsafe fn edge_distance(room: Room, q: V) -> f64 {
    let mut result: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        while i < room.n {
            result = fmin(
                result,
                dist(
                    q,
                    closest(
                        q,
                        *room.p.offset(i as isize),
                        *room.p.offset(((i + 1) % room.n) as isize),
                    ),
                ),
            );
            i += 1;
        }
    }
    return result;
}

unsafe fn avoid_label(ctx: *mut Context, mut r: Room, point0: V, radius: f64) -> V {
    let spec: *mut Json = get(r.tag, c"labelSpec".as_ptr().cast_mut());
    let options: *mut Json = get(r.tag, c"labelOptions".as_ptr().cast_mut());
    if r.tag.is_null()
        || !visible((*ctx).p, c"room-labels".as_ptr().cast_mut(), false)
        || !option(options, c"show".as_ptr().cast_mut(), true)
    {
        return point0;
    }
    let label: V = if (flag(spec, c"absolute".as_ptr().cast_mut()) as i32) != 0 {
        xy(spec)
    } else {
        add(r.label, xy(spec))
    };
    let size: f64 = number(
        spec,
        c"size".as_ptr().cast_mut(),
        number(
            get(settings((*ctx).p), c"roomLabels".as_ptr().cast_mut()),
            c"size".as_ptr().cast_mut(),
            9.0f64,
        ),
    );
    let w: f64 = size
        * fmax(
            4.0f64,
            (strlen(room_name(app.lib, (*ctx).p, r.tag)) as f64) * 0.28f64,
        );
    let h: f64 = size * 1.4f64;
    if fabs(point0.x - label.x) > w + radius || fabs(point0.y - label.y) > h + radius {
        return point0;
    }
    let span: V = room_dimensions(&raw mut r);
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let mut q: V = point0;
                let sign: f64 = (if (i & 1) != 0 { (-1i32) } else { 1 }) as f64;
                if (((span.x > span.y) as i32) == ((i < 2) as i32)) {
                    q.x = round(label.x + sign * (w + radius + 3.0f64));
                } else {
                    q.y = round(label.y + sign * (h + radius + 3.0f64));
                }
                if (inside(q, r.p, r.n) as i32) != 0 && edge_distance(r, q) >= radius + 12.0f64 {
                    return q;
                }
            }
            i += 1;
        }
    }
    return point0;
}

unsafe fn ceiling_lights(ctx: *mut Context, mut r: Room, use_: i32, loads: *mut *mut Json) -> i32 {
    let mut spots: [V; 16] = [zeroed::<V>(); 16];
    let mut n: i32 = 0;
    let mut key: *mut i8 = c"el-light-flush".as_ptr().cast_mut();
    if use_ == KITCHEN_SPACE {
        key = c"el-light-recessed-6".as_ptr().cast_mut();
        let b: Bounds = room_bounds(&raw mut r);
        let size: V = sub(b.hi, b.lo);
        let mut spacing: f64 = clamp(ceiling_height(ctx, r.label) * 0.65f64, 48.0f64, 84.0f64);
        let mut nx: i32 = 1;
        let mut ny: i32 = 1;
        {
            let mut step: i32 = 0;
            'cycle1: while step < 200 {
                {
                    nx = clamp(round(size.x / spacing), 1.0f64, 1000.0f64) as i32;
                    ny = clamp(round(size.y / spacing), 1.0f64, 1000.0f64) as i32;
                    if nx * ny <= 16 {
                        break 'cycle1;
                    }
                    spacing *= 1.1f64;
                }
                step += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < nx && n < 16 {
                {
                    let mut j: i32 = 0;
                    while j < ny && n < 16 {
                        {
                            let q: V = v(
                                round(b.lo.x + (size.x * ((i as f64) + 0.5f64)) / (nx as f64)),
                                round(b.lo.y + (size.y * ((j as f64) + 0.5f64)) / (ny as f64)),
                            );
                            if (inside(q, r.p, r.n) as i32) != 0 && edge_distance(r, q) >= 16.0f64 {
                                (*(&raw mut spots as *mut V).offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = q;
                            }
                        }
                        j += 1;
                    }
                }
                i += 1;
            }
        }
    } else if use_ == DINING_SPACE {
        key = c"el-light-chandelier".as_ptr().cast_mut();
    } else if (use_ == BED_SPACE && r.area >= 14400.0f64)
        || (use_ == LIVING_SPACE && r.area >= 21600.0f64)
    {
        key = c"el-fan-light".as_ptr().cast_mut();
    } else if use_ == GARAGE_SPACE {
        key = c"el-light-panel".as_ptr().cast_mut();
    }
    let it: *mut Json = catalog(key);
    if n == 0 {
        (*(&raw mut spots as *mut V).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = v(round(r.label.x), round(r.label.y));
    }
    let size: f64 = fmax(
        num(it, c"width".as_ptr().cast_mut()),
        num(it, c"depth".as_ptr().cast_mut()),
    );
    if n == 1 && size < 24.0f64 {
        (*(&raw mut spots as *mut V).offset(0isize)) = avoid_label(
            ctx,
            r,
            *(&raw mut spots as *mut V).offset(0isize),
            size * 0.5f64 + 4.0f64,
        );
    }
    let mut placed: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let o: *mut Json = placed_free(
                    ctx,
                    it,
                    null_mut::<i8>(),
                    *(&raw mut spots as *mut V).offset(i as isize),
                    0.0f64,
                    false,
                );
                if !o.is_null() {
                    (*loads.offset({
                        let place = &raw mut placed;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = o;
                }
            }
            i += 1;
        }
    }
    return placed;
}

unsafe fn fits_switch(e: *mut Edge, x: f64) -> bool {
    if x < 4.0f64 || x > (*e).len - 4.0f64 {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < (*e).count {
            {
                let m: Mark = *(*e).mark.offset(i as isize);
                if m.kind != GLAZING && x > m.lo - 3.0f64 && x < m.hi + 3.0f64 {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn room_lights(ctx: *mut Context, r: Room, edges: *mut Edge, use_: i32) {
    let objects: *mut Json = get((*ctx).p, c"objects".as_ptr().cast_mut());
    let mut sw: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*ctx).before {
            {
                let o: *mut Json = at(objects, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id((*ctx).level))
                    || !inside(xy(o), r.p, r.n)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (has_lights(o) as i32) != 0
                    && (is(
                        definition(app.lib, o),
                        c"mount".as_ptr().cast_mut(),
                        c"ceiling".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    return;
                }
                if is(
                    device_meta(o),
                    c"kind".as_ptr().cast_mut(),
                    c"switch".as_ptr().cast_mut(),
                ) {
                    sw = true;
                }
            }
            i += 1;
        }
    }
    let mut loads: [*mut Json; 32] = [null_mut::<Json>(); 32];
    let mut switches: [*mut Json; 2] = [null_mut::<Json>(); 2];
    let mut n: i32 = ceiling_lights(ctx, r, use_, &raw mut loads as *mut *mut Json);
    let mut m: i32 = 0;
    if use_ == BATH_SPACE {
        {
            let mut i: i32 = 0;
            while i < r.n {
                service_counter(
                    ctx,
                    r,
                    edges.offset(i as isize),
                    use_,
                    &raw mut loads as *mut *mut Json,
                    &raw mut n,
                );
                i += 1;
            }
        }
    }
    if n == 0
        || (sw as i32) != 0
        || !option((*ctx).cfg, c"autoSwitches".as_ptr().cast_mut(), true)
        || (flag(
            get((*ctx).p, c"layerLocks".as_ptr().cast_mut()),
            c"electrical-wiring".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return;
    }
    let mut side: [*mut Edge; 2] = [null_mut::<Edge>(); 2];
    let mut door: [*mut Mark; 2] = [null_mut::<Mark>(); 2];
    let mut ranks: [f64; 2] = [-1i32 as f64, -1i32 as f64];
    {
        let mut i: i32 = 0;
        while i < r.n {
            {
                let e: *mut Edge = edges.offset(i as isize);
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < (*e).count {
                        {
                            let opening: *mut Mark = (*e).mark.offset(j as isize);
                            if (*opening).kind != DOORWAY {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let rank: f64 = ((*opening).hi - (*opening).lo)
                                + (if (is(
                                    (*opening).source,
                                    c"kind".as_ptr().cast_mut(),
                                    c"door".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                {
                                    1000000.0f64
                                } else {
                                    0.0f64
                                });
                            let k: i32 = if rank > (*(&raw mut ranks as *mut f64).offset(0isize)) {
                                0
                            } else {
                                (if rank > (*(&raw mut ranks as *mut f64).offset(1isize)) {
                                    1
                                } else {
                                    2
                                })
                            };
                            if k == 2 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            if k == 0 {
                                (*(&raw mut ranks as *mut f64).offset(1isize)) =
                                    *(&raw mut ranks as *mut f64).offset(0isize);
                                (*(&raw mut door as *mut *mut Mark).offset(1isize)) =
                                    *(&raw mut door as *mut *mut Mark).offset(0isize);
                                (*(&raw mut side as *mut *mut Edge).offset(1isize)) =
                                    *(&raw mut side as *mut *mut Edge).offset(0isize);
                            }
                            (*(&raw mut ranks as *mut f64).offset(k as isize)) = rank;
                            (*(&raw mut door as *mut *mut Mark).offset(k as isize)) = opening;
                            (*(&raw mut side as *mut *mut Edge).offset(k as isize)) = e;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        'cycle5: while j < 2 {
            {
                let e: *mut Edge = *(&raw mut side as *mut *mut Edge).offset(j as isize);
                let d: *mut Mark = *(&raw mut door as *mut *mut Mark).offset(j as isize);
                if d.is_null() {
                    {
                        j += 1;
                        continue 'cycle5;
                    }
                }
                let mut high: bool = ((dot(vec((*e).wall), (*e).u) > 0.0f64) as i32)
                    != (flag((*d).source, c"hingeAtB".as_ptr().cast_mut()) as i32);
                {
                    let mut k: i32 = 0;
                    'cycle6: while k < 2 {
                        {
                            let x: f64 = if (high as i32) != 0 {
                                ((*d).hi + 6.0f64)
                            } else {
                                ((*d).lo - 6.0f64)
                            };
                            high = !high;
                            if !fits_switch(e, x) {
                                {
                                    k += 1;
                                    continue 'cycle6;
                                }
                            }
                            let o: *mut Json = station(
                                ctx,
                                e,
                                x,
                                number((*ctx).cfg, c"switchHeight".as_ptr().cast_mut(), 48.0f64),
                                c"switch".as_ptr().cast_mut(),
                            );
                            if !o.is_null() {
                                (*(&raw mut switches as *mut *mut Json).offset({
                                    let place = &raw mut m;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = o;
                                break 'cycle6;
                            }
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    if m == 0 {
        return;
    }
    let mut last: *mut Json = *(&raw mut switches as *mut *mut Json).offset(0isize);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut best: i32 = i;
                let mut closest0: f64 = f64::INFINITY;
                {
                    let mut j: i32 = i;
                    while j < n {
                        {
                            let d: f64 = dist(
                                device_anchor(last),
                                device_anchor(
                                    *(&raw mut loads as *mut *mut Json).offset(j as isize),
                                ),
                            );
                            if d < closest0 {
                                best = j;
                                closest0 = d;
                            }
                        }
                        j += 1;
                    }
                }
                let next: *mut Json = *(&raw mut loads as *mut *mut Json).offset(best as isize);
                (*(&raw mut loads as *mut *mut Json).offset(best as isize)) =
                    *(&raw mut loads as *mut *mut Json).offset(i as isize);
                (*(&raw mut loads as *mut *mut Json).offset(i as isize)) = next;
                connect_wire((*ctx).p, last, next);
                last = next;
            }
            i += 1;
        }
    }
    if m == 2 {
        let mut best: i32 = 0;
        let pos: V = device_anchor(*(&raw mut switches as *mut *mut Json).offset(1isize));
        {
            let mut j: i32 = 1;
            while j < n {
                if (dist(
                    pos,
                    device_anchor(*(&raw mut loads as *mut *mut Json).offset(j as isize)),
                ) < dist(
                    pos,
                    device_anchor(*(&raw mut loads as *mut *mut Json).offset(best as isize)),
                )) {
                    best = j;
                }
                j += 1;
            }
        }
        connect_wire(
            (*ctx).p,
            *(&raw mut switches as *mut *mut Json).offset(1isize),
            *(&raw mut loads as *mut *mut Json).offset(best as isize),
        );
    }
}

unsafe fn outside(ctx: *mut Context, direction: i32) {
    let f: *mut Faces = (*ctx).faces;
    let ops: *mut Json = get((*ctx).p, c"openings".as_ptr().cast_mut());
    let mut wall: *mut Json = null_mut::<Json>();
    let mut score: f64 = -(1e+300f64 as f32) as f64;
    let mut lo: f64 = 0.0f64;
    let mut hi: f64 = 0.0f64;
    let mut normal: V = zeroed::<V>();
    let mut best: V = zeroed::<V>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).edges {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                let len: f64 = dist(e.a, e.b);
                if (((e.left < 0) as i32) == ((e.right < 0) as i32)
                    || !valid_host(e.wall)
                    || len < 36.0f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let n: V = mul(
                    perp(unit(sub(e.b, e.a))),
                    ((if e.left < 0 { 1 } else { (-1i32) }) as f64),
                );
                let facing: f64 = n.y * (direction as f64);
                if facing < 0.5f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let start: f64 = dist(pt(e.wall, c"a".as_ptr().cast_mut()), e.a);
                let mut rank: f64 = len + facing * 100.0f64;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(ops) {
                        {
                            let o: *mut Json = at(ops, j);
                            if ((is(o, c"wallId".as_ptr().cast_mut(), id(e.wall)) as i32) != 0
                                && (is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut())
                                    as i32)
                                    != 0
                                && num(o, c"offset".as_ptr().cast_mut()) >= start
                                && num(o, c"offset".as_ptr().cast_mut()) <= start + len)
                            {
                                rank += 2000.0f64;
                                break 'cycle2;
                            }
                        }
                        j += 1;
                    }
                }
                let mut mid: V = mul(add(e.a, e.b), 0.5f64);
                mid.x = floor(mid.x * 100.0f64 + 0.5f64);
                mid.y = floor(mid.y * 100.0f64 + 0.5f64);
                rank = -floor((-rank) * 100.0f64 + 0.5f64);
                if rank > score
                    || (rank == score && (mid.x < best.x || (mid.x == best.x && mid.y < best.y)))
                {
                    best = mid;
                    normal = n;
                    score = rank;
                    wall = e.wall;
                    lo = start;
                    hi = start + len;
                }
            }
            i += 1;
        }
    }
    if wall.is_null() {
        return;
    }
    let length0: f64 = hi - lo;
    let margin: f64 = fmin(
        num(wall, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 12.0f64,
        length0 * 0.5f64,
    );
    let mut candidates: [f64; 81] = [0.0; 81];
    let mut n: i32 = 0;
    let mut nd: i32 = 0;
    let mut doors: [*mut Json; 32] = [null_mut::<Json>(); 32];
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(wall))
                    || !is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut())
                    || num(o, c"offset".as_ptr().cast_mut()) < lo
                    || num(o, c"offset".as_ptr().cast_mut()) > hi
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut j: i32 = nd;
                while (j != 0
                    && num(
                        *(&raw mut doors as *mut *mut Json).offset((j - 1) as isize),
                        c"width".as_ptr().cast_mut(),
                    ) < num(o, c"width".as_ptr().cast_mut()))
                {
                    if (j < ((size_of::<[*mut Json; 32]>() / size_of::<*mut Json>()) as i32)) {
                        (*(&raw mut doors as *mut *mut Json).offset(j as isize)) =
                            *(&raw mut doors as *mut *mut Json).offset((j - 1) as isize);
                    }
                    j -= 1;
                }
                if (j < ((size_of::<[*mut Json; 32]>() / size_of::<*mut Json>()) as i32)) {
                    (*(&raw mut doors as *mut *mut Json).offset(j as isize)) = o;
                }
                if (nd < ((size_of::<[*mut Json; 32]>() / size_of::<*mut Json>()) as i32)) {
                    nd += 1;
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j < nd {
            {
                let o: *mut Json = *(&raw mut doors as *mut *mut Json).offset(j as isize);
                (*(&raw mut candidates as *mut f64).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = num(o, c"offset".as_ptr().cast_mut())
                    + num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                    + 18.0f64;
                (*(&raw mut candidates as *mut f64).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = num(o, c"offset".as_ptr().cast_mut())
                    - num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                    - 18.0f64;
            }
            j += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while k <= 16 {
            (*(&raw mut candidates as *mut f64).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = (lo + hi) * 0.5f64
                + ((((if (k % 2) != 0 { 1 } else { (-1i32) }) * ((k + 1) / 2)) as f64) * length0)
                    / 18.0f64;
            k += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle7: while i < n {
            {
                let x: f64 = *(&raw mut candidates as *mut f64).offset(i as isize);
                if x < lo + margin || x > hi - margin {
                    {
                        i += 1;
                        continue 'cycle7;
                    }
                }
                let mut blocked: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle8: while j < count(ops) {
                        {
                            let o: *mut Json = at(ops, j);
                            if ((is(o, c"wallId".as_ptr().cast_mut(), id(wall)) as i32) != 0
                                && (!is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"window".as_ptr().cast_mut(),
                                ) || num(o, c"sill".as_ptr().cast_mut()) < 20.0f64)
                                && fabs(x - num(o, c"offset".as_ptr().cast_mut()))
                                    < num(o, c"width".as_ptr().cast_mut()) * 0.5f64 + 12.0f64)
                            {
                                blocked = true;
                                break 'cycle8;
                            }
                        }
                        j += 1;
                    }
                }
                if blocked {
                    {
                        i += 1;
                        continue 'cycle7;
                    }
                }
                let mut e: Edge = Edge {
                    wall: wall,
                    a: add(
                        pt(wall, c"a".as_ptr().cast_mut()),
                        mul(normal, num(wall, c"thickness".as_ptr().cast_mut()) * 0.5f64),
                    ),
                    u: unit(vec(wall)),
                    n: normal,
                    ..zeroed()
                };
                station(
                    ctx,
                    &raw mut e,
                    x,
                    number((*ctx).cfg, c"outletHeight".as_ptr().cast_mut(), 14.0f64),
                    c"outletExterior".as_ptr().cast_mut(),
                );
                break 'cycle7;
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn auto_devices(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    room: i32,
    lights: bool,
    exterior: bool,
) -> i32 {
    if faces.is_null() || level.is_null() {
        return 0;
    }
    let mut ctx: Context = Context {
        p: p,
        level: level,
        cfg: get(settings(p), c"electrical".as_ptr().cast_mut()),
        faces: faces,
        before: count(get(p, c"objects".as_ptr().cast_mut())),
        automatic: true,
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*faces).n {
            {
                let r: Room = *(*faces).room.offset(i as isize);
                if (room >= 0 && i != room)
                    || (room == (-2i32)
                        && (if faces == (&raw mut app.faces) {
                            (room_selected(i) as i32)
                        } else {
                            (selected(r.tag) as i32)
                        }) == 0)
                    || room == (-3i32)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if count(get(p, c"objects".as_ptr().cast_mut())) - ctx.before >= 4096 {
                    break 'cycle1;
                }
                let use_: i32 = usage(p, r.tag);
                if use_ == SKIP_SPACE {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut list: Pieces = zeroed::<Pieces>();
                let e: *mut Edge = edges_of(&raw mut ctx, r, &raw mut list);
                if e.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if lights {
                    room_lights(&raw mut ctx, r, e, use_);
                } else {
                    wall_outlets(&raw mut ctx, r, e, list, use_);
                }
                {
                    let mut j: i32 = 0;
                    while j < r.n {
                        free((*e.offset(j as isize)).mark as *mut c_void);
                        j += 1;
                    }
                }
                free(e as *mut c_void);
                free(list.a as *mut c_void);
            }
            i += 1;
        }
    }
    if !lights && (exterior as i32) != 0 && level == site_floor(p) {
        outside(&raw mut ctx, 1);
        outside(&raw mut ctx, -1i32);
    }
    return count(get(p, c"objects".as_ptr().cast_mut())) - ctx.before;
}

#[no_mangle]
pub unsafe extern "C" fn electrical_surface(
    p: *mut Json,
    hit: *mut PaintHit,
    cmd: i32,
) -> *mut Json {
    if hit.is_null() || (*hit).level.is_null() || cmd < EL_OUTLET || cmd > EL_ADD_LIGHT {
        return null_mut::<Json>();
    }
    let mut level: *mut Json = (*hit).level;
    let ceiling: bool = (*hit).normal.y < (-0.6f64);
    let floor0: bool = (*hit).normal.y > 0.6f64;
    let mut q: V = (*hit).at;
    let n: V = unit(v((*hit).normal.x, (*hit).normal.z));
    if (ceiling as i32) != 0 || (floor0 as i32) != 0 {
        let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
        let mut best: f64 = -(1e+300f64 as f32) as f64;
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                {
                    let l: *mut Json = at(levels, i);
                    let z: f64 = num(l, c"elevation".as_ptr().cast_mut());
                    if (z > best
                        && z <= (*hit).elevation
                            + ((if (ceiling as i32) != 0 { (-1i32) } else { 1 }) as f64))
                    {
                        best = z;
                        level = l;
                    }
                }
                i += 1;
            }
        }
    }
    let mut f: Faces = detect(p, id(level));
    let mut ctx: Context = Context {
        p: p,
        level: level,
        cfg: get(settings(p), c"electrical".as_ptr().cast_mut()),
        faces: &raw mut f,
        before: 0,
        ..zeroed()
    };
    let mut o: *mut Json = null_mut::<Json>();
    if cmd == EL_ADD_LIGHT {
        q = add(q, mul(v((*hit).normal.x, (*hit).normal.z), 12.0f64));
        o = placed_free(
            &raw mut ctx,
            catalog(c"el-added-light".as_ptr().cast_mut()),
            null_mut::<i8>(),
            q,
            0.0f64,
            false,
        );
        if !o.is_null() {
            setnum(
                o,
                c"elevation".as_ptr().cast_mut(),
                fmax(
                    0.0f64,
                    ((*hit).elevation + (*hit).normal.y * 12.0f64)
                        - num(level, c"elevation".as_ptr().cast_mut())
                        - room_offset(p, level, &raw mut f, q)
                        - num(o, c"height".as_ptr().cast_mut()) * 0.5f64,
                ),
            );
        }
    } else if (ceiling as i32) != 0 || (floor0 as i32) != 0 {
        let mut slot: *mut i8 = null_mut::<i8>();
        let mut it: *mut Json = null_mut::<Json>();
        let ri: i32 = room_at(&raw mut f, q);
        let inside_room: bool = ri >= 0
            && !(strcmp(
                room_kind(app.lib, p, (*f.room.offset(ri as isize)).tag),
                c"exterior".as_ptr().cast_mut(),
            ) == 0);
        if cmd == EL_LIGHT {
            slot = if (inside_room as i32) != 0 {
                c"lightCeiling".as_ptr().cast_mut()
            } else {
                c"lightPath".as_ptr().cast_mut()
            };
        } else if cmd == EL_OUTLET && (ceiling as i32) != 0 {
            it = catalog(c"el-outlet-ceiling".as_ptr().cast_mut());
        } else if (floor0 as i32) != 0 && (inside_room as i32) != 0 && cmd != EL_SWITCH {
            slot = c"outletFloor".as_ptr().cast_mut();
        }
        if !slot.is_null() {
            it = electrical_slot(p, slot);
        }
        if !it.is_null() {
            o = placed_free(&raw mut ctx, it, slot, q, 0.0f64, false);
        }
    } else {
        q = add(q, mul(n, 2.0f64));
        o = place_device(p, level, &raw mut f, q, cmd, null_mut::<Json>(), false, hit);
    }
    free_faces(&raw mut f);
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn device_3d(x: i32, y: i32, walk_switch: bool) -> bool {
    let mut hit: PaintHit = zeroed::<PaintHit>();
    if !view_surface(x, y, &raw mut hit) {
        return false;
    }
    if walk_switch {
        if hit.distance > 150.0f64
            || !is(
                device_meta(hit.owner),
                c"kind".as_ptr().cast_mut(),
                c"switch".as_ptr().cast_mut(),
            )
        {
            return false;
        }
        if flip_switch(plan(), hit.owner) {
            changed(true);
        } else {
            notice(wide_ptr!("Connect a light to this switch first."));
        }
        return true;
    }
    let o: *mut Json = electrical_surface(plan(), &raw mut hit, app.variant);
    if !o.is_null() {
        select_one(o);
        changed(true);
    } else {
        notice(wide_ptr!("This device does not fit on that surface."));
    }
    return true;
}
