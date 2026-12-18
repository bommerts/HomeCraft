use crate::*;
// Signed spacing in inches gives hatch direction. Concrete and block use both directions.

#[no_mangle]
pub unsafe extern "C" fn wall_layer_hatch(material0: *mut i8) -> f64 {
    if strncmp(material0, c"block".as_ptr().cast_mut(), 5usize) == 0
        || strncmp(material0, c"concrete".as_ptr().cast_mut(), 8usize) == 0
    {
        return 3.0f64;
    }
    if strncmp(material0, c"brick".as_ptr().cast_mut(), 5usize) == 0 {
        return 1.5f64;
    }
    if strncmp(material0, c"stone".as_ptr().cast_mut(), 5usize) == 0
        || strcmp(material0, c"flagstone".as_ptr().cast_mut()) == 0
    {
        return -2.25f64;
    }
    return 0.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn type_width(type_: *mut Json) -> f64 {
    let mut width: f64 = 0.0f64;
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(layers) {
            width += num(at(layers, i), c"thickness".as_ptr().cast_mut());
            i += 1;
        }
    }
    return width;
}

#[no_mangle]
pub unsafe extern "C" fn wall_top(w: *mut Json, distance: f64) -> f64 {
    let start: f64 = num(w, c"height".as_ptr().cast_mut());
    let end: f64 = number(w, c"heightB".as_ptr().cast_mut(), start);
    return start
        + (end - start) * clamp(distance / fmax(0.001f64, length(vec(w))), 0.0f64, 1.0f64);
}

unsafe fn wall_default(p: *mut Json, interior: bool) -> *mut Json {
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let s: *mut Json = settings(p);
    let key: *mut i8 = if (interior as i32) != 0 {
        c"interiorWallType".as_ptr().cast_mut()
    } else {
        c"exteriorWallType".as_ptr().cast_mut()
    };
    let mut base: *mut Json = find_id(types, text(s, key));
    if base.is_null() {
        base = find_id(
            types,
            if (interior as i32) != 0 {
                c"interior-4".as_ptr().cast_mut()
            } else {
                c"siding-6".as_ptr().cast_mut()
            },
        );
    }
    if base.is_null() {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(types) {
                {
                    if (is(
                        at(types, i),
                        c"use".as_ptr().cast_mut(),
                        if (interior as i32) != 0 {
                            c"interior".as_ptr().cast_mut()
                        } else {
                            c"exterior".as_ptr().cast_mut()
                        },
                    ) as i32)
                        != 0
                        || (*text(at(types, i), c"use".as_ptr().cast_mut())) == 0
                        || (is(
                            at(types, i),
                            c"use".as_ptr().cast_mut(),
                            c"other".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        base = at(types, i);
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
    }
    if base.is_null() {
        base = at(types, 0);
    }
    if !base.is_null() && !is(s, key, id(base)) {
        setstr(s, key, id(base));
    }
    return base;
}

unsafe fn normalize_curve(w: *mut Json) {
    let c: *mut Json = get(w, c"curve".as_ptr().cast_mut());
    if c.is_null() {
        return;
    }
    let center: V = v(
        number(c, c"cx".as_ptr().cast_mut(), f32::NAN as f64),
        number(c, c"cy".as_ptr().cast_mut(), f32::NAN as f64),
    );
    let radius: f64 = num(c, c"r".as_ptr().cast_mut());
    if ((*id(c)) == 0
        || radius <= 0.0f64
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (center.x + center.y) as f64) <= 0)
        || fabs(dist(pt(w, c"a".as_ptr().cast_mut()), center) - radius) >= 0.75f64
        || fabs(dist(pt(w, c"b".as_ptr().cast_mut()), center) - radius) >= 0.75f64)
    {
        unset(w, c"curve".as_ptr().cast_mut());
    } else if !get(c, c"facet".as_ptr().cast_mut()).is_null()
        && num(c, c"facet".as_ptr().cast_mut()) <= 0.0f64
    {
        unset(c, c"facet".as_ptr().cast_mut());
    }
}

/* A saved plan may store facets in either direction and in any order. */

#[no_mangle]
pub unsafe extern "C" fn curve_chain(p: *mut Json, w: *mut Json, chain: *mut CurveChain) -> bool {
    (*chain) = zeroed::<CurveChain>();
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let curve: *mut Json = get(w, c"curve".as_ptr().cast_mut());
    if (*id(curve)) == 0 {
        return false;
    }
    let mut parts: [*mut Json; 360] = [null_mut::<Json>(); 360];
    let mut used: [bool; 360] = [false; 360];
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if (is(
                    o,
                    c"levelId".as_ptr().cast_mut(),
                    text(w, c"levelId".as_ptr().cast_mut()),
                ) as i32)
                    != 0
                    && (is(
                        get(o, c"curve".as_ptr().cast_mut()),
                        c"id".as_ptr().cast_mut(),
                        id(curve),
                    ) as i32)
                        != 0
                {
                    if (n >= ((size_of::<[*mut Json; 360]>() / size_of::<*mut Json>()) as i32)) {
                        return false;
                    }
                    (*(&raw mut parts as *mut *mut Json).offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = o;
                }
            }
            i += 1;
        }
    }
    if n == 0 {
        return false;
    }
    let mut start: V = pt(
        *(&raw mut parts as *mut *mut Json).offset(0isize),
        c"a".as_ptr().cast_mut(),
    );
    let mut found: bool = false;
    {
        let mut i: i32 = 0;
        while i < n && !found {
            {
                {
                    let mut k: i32 = 0;
                    'cycle3: while k < 2 {
                        {
                            let q: V = pt(
                                *(&raw mut parts as *mut *mut Json).offset(i as isize),
                                if k != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let mut joint: bool = false;
                            {
                                let mut j: i32 = 0;
                                while j < n && !joint {
                                    if (j != i
                                        && (dist(
                                            q,
                                            pt(
                                                *(&raw mut parts as *mut *mut Json)
                                                    .offset(j as isize),
                                                c"a".as_ptr().cast_mut(),
                                            ),
                                        ) < 0.01f64
                                            || dist(
                                                q,
                                                pt(
                                                    *(&raw mut parts as *mut *mut Json)
                                                        .offset(j as isize),
                                                    c"b".as_ptr().cast_mut(),
                                                ),
                                            ) < 0.01f64))
                                    {
                                        joint = true;
                                    }
                                    j += 1;
                                }
                            }
                            if !joint {
                                start = q;
                                found = true;
                                break 'cycle3;
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut cursor: V = start;
    (*chain).center = v(
        num(curve, c"cx".as_ptr().cast_mut()),
        num(curve, c"cy".as_ptr().cast_mut()),
    );
    (*chain).radius = num(curve, c"r".as_ptr().cast_mut());
    (*(&raw mut (*chain).points as *mut V).offset(0isize)) = start;
    {
        let mut k: i32 = 0;
        while k < n {
            {
                let mut index: i32 = -1i32;
                {
                    let mut i: i32 = 0;
                    'cycle6: while i < n {
                        if (!(*(&raw mut used as *mut bool).offset(i as isize))
                            && (dist(
                                cursor,
                                pt(
                                    *(&raw mut parts as *mut *mut Json).offset(i as isize),
                                    c"a".as_ptr().cast_mut(),
                                ),
                            ) < 0.01f64
                                || dist(
                                    cursor,
                                    pt(
                                        *(&raw mut parts as *mut *mut Json).offset(i as isize),
                                        c"b".as_ptr().cast_mut(),
                                    ),
                                ) < 0.01f64))
                        {
                            index = i;
                            break 'cycle6;
                        }
                        i += 1;
                    }
                }
                if index < 0 {
                    return false;
                }
                (*(&raw mut used as *mut bool).offset(index as isize)) = true;
                let part: *mut Json = *(&raw mut parts as *mut *mut Json).offset(index as isize);
                (*(&raw mut (*chain).parts as *mut *mut Json).offset(k as isize)) = part;
                (*(&raw mut (*chain).reverse as *mut bool).offset(k as isize)) =
                    dist(cursor, pt(part, c"b".as_ptr().cast_mut())) < 0.01f64;
                let next: V = pt(
                    part,
                    if (*(&raw mut (*chain).reverse as *mut bool).offset(k as isize) as i32) != 0 {
                        c"a".as_ptr().cast_mut()
                    } else {
                        c"b".as_ptr().cast_mut()
                    },
                );
                let x: V = sub(cursor, (*chain).center);
                let y: V = sub(next, (*chain).center);
                (*chain).sweep += atan2(cross(x, y), dot(x, y));
                (*(&raw mut (*chain).points as *mut V).offset((k + 1) as isize)) = {
                    let value = next;
                    cursor = value;
                    value
                };
            }
            k += 1;
        }
    }
    (*chain).count = n;
    return true;
}

unsafe fn layered_wall(w: *mut Json) -> bool {
    return (*text(w, c"kind".as_ptr().cast_mut())) == 0
        || (is(w, c"kind".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut()) as i32) != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"interior".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"exterior".as_ptr().cast_mut(),
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn has_wall_layers(p: *mut Json, wall: *mut Json) -> bool {
    if get(wall, c"a".as_ptr().cast_mut()).is_null()
        || get(wall, c"b".as_ptr().cast_mut()).is_null()
        || get(wall, c"thickness".as_ptr().cast_mut()).is_null()
        || !get(wall, c"n".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    return ((if (*text(wall, c"typeId".as_ptr().cast_mut()) as i32) != 0 {
        ((find_id(
            get(p, c"wallTypes".as_ptr().cast_mut()),
            text(wall, c"typeId".as_ptr().cast_mut()),
        ) != (null_mut::<c_void>() as *mut Json)) as i32)
    } else {
        (layered_wall(wall) as i32)
    }) != 0);
}

unsafe fn clean_types(types: *mut Json) {
    {
        let mut i: i32 = count(types) - 1;
        'cycle1: while i >= 0 {
            {
                let t: *mut Json = at(types, i);
                if (*t).kind != OBJECT {
                    remove_at(types, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if (*id(t)) == 0 || find_id(types, id(t)) != t {
                    let mut name: [i8; 64] = [0; 64];
                    let mut k: i32 = i;
                    loop {
                        snprintf(
                            &raw mut name as *mut i8,
                            size_of::<[i8; 64]>(),
                            c"wt-%d".as_ptr().cast_mut(),
                            {
                                let place = &raw mut k;
                                *place += 1;
                                *place
                            },
                        );
                        if find_id(types, &raw mut name as *mut i8).is_null() {
                            break;
                        }
                    }
                    setstr(t, c"id".as_ptr().cast_mut(), &raw mut name as *mut i8);
                }
                if !is(
                    t,
                    c"use".as_ptr().cast_mut(),
                    c"interior".as_ptr().cast_mut(),
                ) && !is(
                    t,
                    c"use".as_ptr().cast_mut(),
                    c"exterior".as_ptr().cast_mut(),
                ) && !is(
                    t,
                    c"use".as_ptr().cast_mut(),
                    c"foundation".as_ptr().cast_mut(),
                ) && !is(
                    t,
                    c"use".as_ptr().cast_mut(),
                    c"railing".as_ptr().cast_mut(),
                ) && !is(t, c"use".as_ptr().cast_mut(), c"other".as_ptr().cast_mut())
                {
                    unset(t, c"use".as_ptr().cast_mut());
                }
                if (*text(t, c"name".as_ptr().cast_mut())) == 0 {
                    setstr(
                        t,
                        c"name".as_ptr().cast_mut(),
                        c"Wall Type".as_ptr().cast_mut(),
                    );
                }
                let mut layers: *mut Json = get(t, c"layers".as_ptr().cast_mut());
                if layers.is_null() || (*layers).kind != ARRAY {
                    layers = put(t, c"layers".as_ptr().cast_mut(), node(ARRAY));
                }
                {
                    let mut j: i32 = count(layers) - 1;
                    while j >= 0 {
                        if (*at(layers, j)).kind != OBJECT {
                            remove_at(layers, j);
                        }
                        j -= 1;
                    }
                }
                if count(layers) == 0 {
                    let l: *mut Json = push(layers, node(OBJECT));
                    setnum(l, c"thickness".as_ptr().cast_mut(), 4.5f64);
                    setstr(l, c"name".as_ptr().cast_mut(), c"Wall".as_ptr().cast_mut());
                }
                {
                    let mut j: i32 = 0;
                    while j < count(layers) {
                        {
                            let l: *mut Json = at(layers, j);
                            if (*text(l, c"name".as_ptr().cast_mut())) == 0 {
                                setstr(
                                    l,
                                    c"name".as_ptr().cast_mut(),
                                    c"Layer".as_ptr().cast_mut(),
                                );
                            }
                            if (*text(l, c"material".as_ptr().cast_mut())) == 0 {
                                setstr(
                                    l,
                                    c"material".as_ptr().cast_mut(),
                                    c"default".as_ptr().cast_mut(),
                                );
                            }
                            if (number(l, c"thickness".as_ptr().cast_mut(), -1i32 as f64) < 0.0f64)
                            {
                                setnum(l, c"thickness".as_ptr().cast_mut(), 0.5f64);
                            }
                            if !is(
                                l,
                                c"role".as_ptr().cast_mut(),
                                c"cladding".as_ptr().cast_mut(),
                            ) && !is(
                                l,
                                c"role".as_ptr().cast_mut(),
                                c"framing".as_ptr().cast_mut(),
                            ) && !is(l, c"role".as_ptr().cast_mut(), c"air".as_ptr().cast_mut())
                            {
                                setstr(
                                    l,
                                    c"role".as_ptr().cast_mut(),
                                    c"standard".as_ptr().cast_mut(),
                                );
                            }
                            if !is(
                                l,
                                c"role".as_ptr().cast_mut(),
                                c"framing".as_ptr().cast_mut(),
                            ) {
                                unset(l, c"stud".as_ptr().cast_mut());
                                unset(l, c"spacing".as_ptr().cast_mut());
                            }
                        }
                        j += 1;
                    }
                }
                let index: f64 = num(t, c"main".as_ptr().cast_mut());
                if (get(t, c"main".as_ptr().cast_mut()).is_null()
                    || index < 0.0f64
                    || index >= (count(layers) as f64)
                    || floor(index) != index)
                {
                    setnum(t, c"main".as_ptr().cast_mut(), 0.0f64);
                }
            }
            i -= 1;
        }
    }
}

unsafe fn indoor(p: *mut Json, faces: *mut Faces, i: i32) -> bool {
    if i < 0 || i >= (*faces).n {
        return false;
    }
    let k: *mut i8 = room_kind(app.lib, p, (*(*faces).room.offset(i as isize)).tag);
    return !(strcmp(k, c"exterior".as_ptr().cast_mut()) == 0)
        && !(strcmp(k, c"porch".as_ptr().cast_mut()) == 0);
}

unsafe fn wall_position(p: *mut Json, w: *mut Json, faces: *mut Faces, interior: *mut bool) -> i32 {
    let mut longest: f64 = 0.0f64;
    let mut sign: i32 = 0;
    let mut found: bool = false;
    (*interior) = true;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*faces).edges {
            {
                let e: Stretch = *(*faces).edge.offset(i as isize);
                if e.wall != w {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                found = true;
                let left: bool = indoor(p, faces, e.left);
                let right: bool = indoor(p, faces, e.right);
                if (left as i32) != 0 && (right as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*interior) = false;
                let len: f64 = dist(e.a, e.b);
                if (left as i32) != (right as i32) && len > longest + 1e-09f64 {
                    longest = len;
                    sign = if (left as i32) != 0 { (-1i32) } else { 1 };
                }
            }
            i += 1;
        }
    }
    if !found {
        let middle: V = mul(
            add(
                pt(w, c"a".as_ptr().cast_mut()),
                pt(w, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        );
        let side: V = mul(
            perp(unit(vec(w))),
            num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 3.0f64,
        );
        let left: bool = indoor(p, faces, room_at(faces, add(middle, side)));
        let right: bool = indoor(p, faces, room_at(faces, sub(middle, side)));
        (*interior) = (left as i32) != 0 && (right as i32) != 0;
        if (left as i32) != (right as i32) {
            sign = if (left as i32) != 0 { (-1i32) } else { 1 };
        }
    }
    return sign;
}

unsafe fn orient_layers(w: *mut Json, side: i32, interior: bool, fresh: bool) {
    if side != 0 {
        let name: *mut i8 = if side > 0 {
            c"left".as_ptr().cast_mut()
        } else {
            c"right".as_ptr().cast_mut()
        };
        if (fresh as i32) != 0 || !is(w, c"extSide".as_ptr().cast_mut(), name) {
            if side < 0 {
                setbool(w, c"reverseLayers".as_ptr().cast_mut(), true);
            } else {
                unset(w, c"reverseLayers".as_ptr().cast_mut());
            }
            setstr(w, c"extSide".as_ptr().cast_mut(), name);
        }
    } else if interior {
        unset(w, c"extSide".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn orient_wall_layers(p: *mut Json, w: *mut Json, faces: *mut Faces) {
    let mut interior: bool = false;
    let side: i32 = wall_position(p, w, faces, &raw mut interior);
    orient_layers(w, side, interior, true);
}

unsafe fn valid_alignment(o: *mut Json) -> bool {
    return (is(
        o,
        c"align".as_ptr().cast_mut(),
        c"exterior".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"align".as_ptr().cast_mut(),
            c"interior".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"align".as_ptr().cast_mut(),
            c"center".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"align".as_ptr().cast_mut(),
            c"main-inside".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"align".as_ptr().cast_mut(),
            c"main-outside".as_ptr().cast_mut(),
        ) as i32)
            != 0;
}

unsafe fn normalize_wall(
    p: *mut Json,
    w: *mut Json,
    f: *mut Faces,
    outer: *mut Json,
    inner: *mut Json,
    by_location: bool,
) {
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let mut type_: *mut Json = find_id(types, text(w, c"typeId".as_ptr().cast_mut()));
    let layered: bool = layered_wall(w);
    if !layered {
        unset(w, c"pony".as_ptr().cast_mut());
        if !get(w, c"typeAuto".as_ptr().cast_mut()).is_null()
            || type_.is_null()
            || (is(
                w,
                c"kind".as_ptr().cast_mut(),
                c"divider".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                w,
                c"kind".as_ptr().cast_mut(),
                c"slab-footing".as_ptr().cast_mut(),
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
        {
            unset(w, c"typeId".as_ptr().cast_mut());
            unset(w, c"typeAuto".as_ptr().cast_mut());
            unset(w, c"extSide".as_ptr().cast_mut());
            return;
        }
    }
    let mut interior: bool = false;
    let side: i32 = wall_position(p, w, f, &raw mut interior);
    let preferred: *mut Json = if (interior as i32) != 0 { inner } else { outer };
    let width: f64 = num(w, c"thickness".as_ptr().cast_mut());
    if (layered as i32) != 0
        && ((type_.is_null() && !get(w, c"typeId".as_ptr().cast_mut()).is_null())
            || (by_location as i32) != 0)
    {
        setstr(
            w,
            c"typeAuto".as_ptr().cast_mut(),
            c"position".as_ptr().cast_mut(),
        );
    }
    if type_.is_null() && get(w, c"typeAuto".as_ptr().cast_mut()).is_null() {
        if fabs(width - type_width(inner)) <= 0.001f64
            && fabs(type_width(outer) - type_width(inner)) > 0.001f64
        {
            setstr(
                w,
                c"typeAuto".as_ptr().cast_mut(),
                c"interior".as_ptr().cast_mut(),
            );
        } else if fabs(width - type_width(outer)) <= 0.001f64
            || fabs(width - type_width(preferred)) <= 0.001f64
        {
            setstr(
                w,
                c"typeAuto".as_ptr().cast_mut(),
                c"position".as_ptr().cast_mut(),
            );
        }
    }
    let mut fresh: bool = type_.is_null();
    if !get(w, c"typeAuto".as_ptr().cast_mut()).is_null() {
        let want: *mut Json = if (is(
            w,
            c"typeAuto".as_ptr().cast_mut(),
            c"interior".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            inner
        } else {
            (if (is(
                w,
                c"typeAuto".as_ptr().cast_mut(),
                c"exterior".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                outer
            } else {
                preferred
            })
        };
        if want != type_ {
            type_ = want;
            fresh = true;
        }
    }
    if type_.is_null() {
        type_ = preferred;
    }
    if !type_.is_null()
        && (!fresh || get(w, c"typeAuto".as_ptr().cast_mut()).is_null())
        && fabs(width - type_width(type_)) > 0.001f64
    {
        let sized: *mut Json = sized_wall_type(p, type_, width);
        if sized.is_null() {
            return;
        }
        type_ = sized;
        unset(w, c"typeAuto".as_ptr().cast_mut());
    }
    if !type_.is_null() {
        if !is(w, c"typeId".as_ptr().cast_mut(), id(type_)) {
            setstr(w, c"typeId".as_ptr().cast_mut(), id(type_));
        }
        let target: f64 = type_width(type_);
        if target > 0.0f64 && fabs(target - width) > 0.001f64 {
            setnum(w, c"thickness".as_ptr().cast_mut(), target);
        }
    }
    orient_layers(w, side, interior, false);
    let pony: *mut Json = get(w, c"pony".as_ptr().cast_mut());
    if !pony.is_null() && (*pony).kind != OBJECT {
        unset(w, c"pony".as_ptr().cast_mut());
    } else if !pony.is_null() {
        if find_id(types, text(pony, c"lowerTypeId".as_ptr().cast_mut())).is_null() {
            setstr(pony, c"lowerTypeId".as_ptr().cast_mut(), id(type_));
        }
        setnum(
            pony,
            c"height".as_ptr().cast_mut(),
            clamp(
                number(pony, c"height".as_ptr().cast_mut(), 36.0f64),
                1.0f64,
                fmax(1.0f64, num(w, c"height".as_ptr().cast_mut()) - 1.0f64),
            ),
        );
        if is(
            pony,
            c"align".as_ptr().cast_mut(),
            c"main".as_ptr().cast_mut(),
        ) {
            setstr(
                pony,
                c"align".as_ptr().cast_mut(),
                c"main-inside".as_ptr().cast_mut(),
            );
        }
        if !flag(pony, c"cap".as_ptr().cast_mut()) {
            unset(pony, c"cap".as_ptr().cast_mut());
        }
        if !valid_alignment(pony) {
            unset(pony, c"align".as_ptr().cast_mut());
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_wall_types(p: *mut Json, loading: bool, legacy: bool) {
    let mut types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let s: *mut Json = settings(p);
    {
        let mut j: i32 = 0;
        while j < count(walls) {
            normalize_curve(at(walls, j));
            j += 1;
        }
    }
    let supplied: bool = !types.is_null() && (*types).kind == ARRAY;
    if (loading as i32) != 0 && !supplied {
        types = null_mut::<Json>();
        {
            let mut i: i32 = 0;
            while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if layered_wall(w) {
                        unset(w, c"typeId".as_ptr().cast_mut());
                        unset(w, c"typeAuto".as_ptr().cast_mut());
                    }
                }
                i += 1;
            }
        }
    }
    if loading {
        let builtin: *mut Json = get(
            get(
                find_id(
                    get(app.lib.data, c"templates".as_ptr().cast_mut()),
                    c"blank".as_ptr().cast_mut(),
                ),
                c"plan".as_ptr().cast_mut(),
            ),
            c"wallTypes".as_ptr().cast_mut(),
        );
        if supplied {
            clean_types(types);
        }
        if (!supplied || count(types) == 0) && count(builtin) != 0 {
            types = put(p, c"wallTypes".as_ptr().cast_mut(), copy(builtin));
        }
        let glass: *mut Json = find_id(builtin, c"glass-wall".as_ptr().cast_mut());
        if !glass.is_null()
            && count(types) != 0
            && find_id(types, c"glass-wall".as_ptr().cast_mut()).is_null()
        {
            push(types, copy(glass));
        }
    }
    if types.is_null() || (*types).kind != ARRAY || count(types) == 0 {
        return;
    }
    let outer: *mut Json = wall_default(p, false);
    let inner: *mut Json = wall_default(p, true);
    if outer.is_null() || inner.is_null() {
        return;
    }
    if type_width(outer) > 0.001f64 {
        setnum(
            s,
            c"exteriorWallThickness".as_ptr().cast_mut(),
            type_width(outer),
        );
    }
    if type_width(inner) > 0.001f64 {
        setnum(
            s,
            c"interiorWallThickness".as_ptr().cast_mut(),
            type_width(inner),
        );
    }
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < count(levels) {
            {
                let level: *mut i8 = id(at(levels, k));
                let mut f: Faces = detect(p, level);
                if !f.limited {
                    {
                        let mut i: i32 = 0;
                        while i < count(walls) {
                            {
                                let w: *mut Json = at(walls, i);
                                if is(w, c"levelId".as_ptr().cast_mut(), level) {
                                    normalize_wall(
                                        p,
                                        w,
                                        &raw mut f,
                                        outer,
                                        inner,
                                        (loading as i32) != 0 && !legacy && !supplied,
                                    );
                                }
                            }
                            i += 1;
                        }
                    }
                }
                free_faces(&raw mut f);
            }
            k += 1;
        }
    }
}

unsafe fn main_face(type_: *mut Json, inside_layer: bool) -> f64 {
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    let stop: i32 = (clamp(
        num(type_, c"main".as_ptr().cast_mut()),
        0.0f64,
        (count(layers) - 1) as f64,
    ) as i32)
        + (inside_layer as i32);
    let mut offset: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < stop {
            offset += fmax(0.0f64, num(at(layers, i), c"thickness".as_ptr().cast_mut()));
            i += 1;
        }
    }
    return offset;
}

#[no_mangle]
pub unsafe extern "C" fn pony_offset(p: *mut Json, w: *mut Json, lower: *mut Json) -> f64 {
    let pony: *mut Json = get(w, c"pony".as_ptr().cast_mut());
    let upper: *mut Json = find_id(
        get(p, c"wallTypes".as_ptr().cast_mut()),
        text(w, c"typeId".as_ptr().cast_mut()),
    );
    let width: f64 = num(w, c"thickness".as_ptr().cast_mut());
    let size: f64 = type_width(lower);
    if size <= 0.0f64 {
        return 0.0f64;
    }
    let main_in: bool = (is(
        pony,
        c"align".as_ptr().cast_mut(),
        c"main-inside".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            pony,
            c"align".as_ptr().cast_mut(),
            c"main".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let main_out: bool = is(
        pony,
        c"align".as_ptr().cast_mut(),
        c"main-outside".as_ptr().cast_mut(),
    );
    let mut setback: f64 = width - size;
    if ((main_in as i32) != 0 || (main_out as i32) != 0) && !upper.is_null() {
        let full: f64 = type_width(upper);
        setback = main_face(upper, main_in)
            * (if full > 0.0f64 {
                (width / full)
            } else {
                1.0f64
            })
            - main_face(lower, main_in);
    } else if (main_out as i32) != 0
        || (is(
            pony,
            c"align".as_ptr().cast_mut(),
            c"exterior".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setback = 0.0f64;
    } else if is(
        pony,
        c"align".as_ptr().cast_mut(),
        c"center".as_ptr().cast_mut(),
    ) {
        setback = (width - size) * 0.5f64;
    }
    let offset: f64 = (width - size) * 0.5f64 - setback;
    return if (flag(w, c"reverseLayers".as_ptr().cast_mut()) as i32) != 0 {
        (-offset)
    } else {
        offset
    };
}

unsafe fn rounded(q: V) -> V {
    return v(
        round(q.x * 1000.0f64) / 1000.0f64,
        round(q.y * 1000.0f64) / 1000.0f64,
    );
}

unsafe fn pony_defaults(p: *mut Json, wall: *mut Json, height: f64, glass: bool) -> *mut Json {
    let s: *mut Json = settings(p);
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let mut def: *mut Json = get(s, c"ponyDefaults".as_ptr().cast_mut());
    if def.is_null() {
        def = get(s, c"pony".as_ptr().cast_mut());
    }
    let exterior: bool =
        wall.is_null() || (*text(wall, c"extSide".as_ptr().cast_mut()) as i32) != 0;
    let mut lower: *mut Json = find_id(types, text(def, c"lowerTypeId".as_ptr().cast_mut()));
    if lower.is_null() {
        lower = find_id(types, c"stone-8".as_ptr().cast_mut());
    }
    if lower.is_null() {
        lower = wall_default(p, false);
    }
    if !exterior && !find_id(types, text(wall, c"typeId".as_ptr().cast_mut())).is_null() {
        lower = find_id(types, text(wall, c"typeId".as_ptr().cast_mut()));
    }
    if glass {
        lower = wall_default(p, true);
    }
    let out: *mut Json = node(OBJECT);
    let split: f64 = number(def, c"height".as_ptr().cast_mut(), 36.0f64);
    setnum(
        out,
        c"height".as_ptr().cast_mut(),
        fmin(
            fmax(1.0f64, height - 12.0f64),
            (if ((glass as i32) != 0 || split < 1.0f64) {
                36.0f64
            } else {
                split
            }),
        ),
    );
    setstr(
        out,
        c"lowerTypeId".as_ptr().cast_mut(),
        if !lower.is_null() {
            id(lower)
        } else {
            (if (glass as i32) != 0 {
                c"glass-wall".as_ptr().cast_mut()
            } else {
                c"stone-8".as_ptr().cast_mut()
            })
        },
    );
    let align: *mut i8 = if (glass as i32) != 0 {
        c"center".as_ptr().cast_mut()
    } else {
        (if (valid_alignment(def) as i32) != 0 {
            text(def, c"align".as_ptr().cast_mut())
        } else {
            c"main-inside".as_ptr().cast_mut()
        })
    };
    if !(strcmp(align, c"interior".as_ptr().cast_mut()) == 0) {
        setstr(out, c"align".as_ptr().cast_mut(), align);
    }
    if (glass as i32) != 0
        || ((exterior as i32) != 0 && (option(def, c"cap".as_ptr().cast_mut(), true) as i32) != 0)
    {
        setbool(out, c"cap".as_ptr().cast_mut(), true);
    }
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn wall_preset(mut tool: i32, variant: i32) -> *mut WallPreset {
    if variant == PONY_WALL || variant == CURVE_PONY {
        return (&raw mut app.wall_preset as *mut WallPreset).offset(5isize);
    }
    if variant == GLASS_WALL {
        return (&raw mut app.wall_preset as *mut WallPreset).offset(6isize);
    }
    if variant == GLASS_PONY {
        return (&raw mut app.wall_preset as *mut WallPreset).offset(7isize);
    }
    if variant == SLAB_FOOTING {
        return (&raw mut app.wall_preset as *mut WallPreset).offset(8isize);
    }
    if variant == DECK_RAIL {
        return (&raw mut app.wall_preset as *mut WallPreset).offset(9isize);
    }
    if variant == DRAW_RAILING {
        return (&raw mut app.wall_preset as *mut WallPreset).offset(10isize);
    }
    if variant != 0 && (variant < CURVE_EXT || variant > CURVE_HALF) {
        return null_mut::<WallPreset>();
    }
    if tool == ROOM {
        tool = EXTERIOR;
    }
    return (if tool >= EXTERIOR && tool <= FOUNDATION {
        (&raw mut app.wall_preset as *mut WallPreset).offset((tool - EXTERIOR) as isize)
    } else {
        null_mut::<WallPreset>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn drawing_kind(tool: i32, variant: i32) -> i32 {
    let preset: *mut WallPreset = wall_preset(tool, variant);
    return if !preset.is_null() && (*preset).kind != 0 {
        (*preset).kind
    } else {
        (if tool == ROOM { EXTERIOR } else { tool })
    };
}

#[no_mangle]
pub unsafe extern "C" fn drawing_height(tool: i32, variant: i32) -> f64 {
    let preset: *mut WallPreset = wall_preset(tool, variant);
    if !preset.is_null() && (*preset).height > 0.0f64 {
        return (*preset).height;
    }
    if variant == SLAB_FOOTING {
        return number(
            get(plan(), c"foundation".as_ptr().cast_mut()),
            c"slabEdgeDepth".as_ptr().cast_mut(),
            20.0f64,
        );
    }
    if variant == DECK_RAIL {
        return 36.0f64;
    }
    if variant == DRAW_RAILING {
        return number(
            get(settings(plan()), c"stairs".as_ptr().cast_mut()),
            c"railHeight".as_ptr().cast_mut(),
            36.0f64,
        );
    }
    if drawing_kind(tool, variant) == HALF_WALL {
        return 36.0f64;
    }
    return number(floor_data(), c"height".as_ptr().cast_mut(), 96.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn drawing_width(mut tool: i32, variant: i32) -> f64 {
    let preset: *mut WallPreset = wall_preset(tool, variant);
    if !preset.is_null() && (*preset).width > 0.0f64 {
        return (*preset).width;
    }
    tool = drawing_kind(tool, variant);
    if variant == DECK_RAIL || variant == DRAW_RAILING {
        return 3.5f64;
    }
    if variant == SLAB_FOOTING {
        return number(
            get(plan(), c"foundation".as_ptr().cast_mut()),
            c"footingWidth".as_ptr().cast_mut(),
            16.0f64,
        );
    }
    if tool == DIVIDER {
        return 0.1f64;
    }
    if tool == HALF_WALL {
        return 4.5f64;
    }
    if tool == FOUNDATION {
        return number(
            get(plan(), c"foundation".as_ptr().cast_mut()),
            c"wallThickness".as_ptr().cast_mut(),
            8.0f64,
        );
    }
    if variant == GLASS_WALL || variant == GLASS_PONY {
        let glass: f64 = type_width(find_id(
            get(plan(), c"wallTypes".as_ptr().cast_mut()),
            c"glass-wall".as_ptr().cast_mut(),
        ));
        return if glass > 0.0f64 { glass } else { 0.5f64 };
    }
    return if tool == INTERIOR {
        number(
            settings(plan()),
            c"interiorWallThickness".as_ptr().cast_mut(),
            4.5f64,
        )
    } else {
        number(
            settings(plan()),
            c"exteriorWallThickness".as_ptr().cast_mut(),
            6.0f64,
        )
    };
}

unsafe fn wall_attributes(
    mut tool: i32,
    variant: i32,
    width: *mut f64,
    kind: *mut *mut i8,
) -> *mut Json {
    let p: *mut Json = plan();
    let s: *mut Json = settings(p);
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let glass: bool = variant == GLASS_WALL || variant == GLASS_PONY;
    (*width) = drawing_width(tool, variant);
    let height: f64 = drawing_height(tool, variant);
    let preset: *mut WallPreset = wall_preset(tool, variant);
    tool = drawing_kind(tool, variant);
    let interior: bool = tool == INTERIOR;
    (*kind) = c"wall".as_ptr().cast_mut();
    let attrs: *mut Json = node(OBJECT);
    if !preset.is_null() && (*preset).height > 0.0f64 {
        setnum(attrs, c"height".as_ptr().cast_mut(), height);
    }
    if variant == SLAB_FOOTING {
        (*kind) = c"slab-footing".as_ptr().cast_mut();
        setnum(attrs, c"height".as_ptr().cast_mut(), height);
        setbool(attrs, c"noRoomDef".as_ptr().cast_mut(), true);
    } else if tool == DIVIDER {
        (*kind) = c"divider".as_ptr().cast_mut();
    } else if tool == HALF_WALL {
        (*kind) = c"railing".as_ptr().cast_mut();
        setnum(attrs, c"height".as_ptr().cast_mut(), height);
        setstr(
            ensure(attrs, c"railing".as_ptr().cast_mut(), OBJECT),
            c"style".as_ptr().cast_mut(),
            c"solid".as_ptr().cast_mut(),
        );
    } else if tool == FOUNDATION {
        (*kind) = c"foundation".as_ptr().cast_mut();
        if !find_id(types, c"foundation-8".as_ptr().cast_mut()).is_null() {
            setstr(
                attrs,
                c"typeId".as_ptr().cast_mut(),
                c"foundation-8".as_ptr().cast_mut(),
            );
        }
    } else {
        let type_id: *mut i8 = if (glass as i32) != 0 {
            c"glass-wall".as_ptr().cast_mut()
        } else {
            text(
                s,
                if (interior as i32) != 0 {
                    c"interiorWallType".as_ptr().cast_mut()
                } else {
                    c"exteriorWallType".as_ptr().cast_mut()
                },
            )
        };
        let mut type_: *mut Json = find_id(types, type_id);
        if !type_.is_null() {
            if !preset.is_null() && (*preset).width > 0.0f64 {
                let fit: *mut Json = sized_wall_type(p, type_, *width);
                if !fit.is_null() {
                    type_ = fit;
                    (*width) = type_width(type_);
                }
            }
            setstr(attrs, c"typeId".as_ptr().cast_mut(), id(type_));
            if !glass && (preset.is_null() || (*preset).width == 0.0) {
                setstr(
                    attrs,
                    c"typeAuto".as_ptr().cast_mut(),
                    if (interior as i32) != 0 {
                        c"interior".as_ptr().cast_mut()
                    } else {
                        c"exterior".as_ptr().cast_mut()
                    },
                );
            }
        }
        if variant == PONY_WALL || variant == CURVE_PONY || variant == GLASS_PONY {
            put(
                attrs,
                c"pony".as_ptr().cast_mut(),
                pony_defaults(p, null_mut::<Json>(), height, glass),
            );
        }
    }
    return attrs;
}

/* A point already on a junction stays there. Trim only a short extension
past the inside of a wall, never a free end reached from outside. */

#[no_mangle]
pub unsafe extern "C" fn trim_wall_end(start: V, end: V, width: f64) -> V {
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let dir: V = sub(end, start);
    let mut best: V = end;
    let mut nearest: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !here(w) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let b: V = pt(w, c"b".as_ptr().cast_mut());
                let edge: V = sub(b, a);
                if dist(closest(end, a, b), end) < 0.5f64 {
                    return end;
                }
                let den: f64 = cross(dir, edge);
                if fabs(den) < 1e-09f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = cross(sub(a, start), edge) / den;
                let s: f64 = cross(sub(a, start), dir) / den;
                if t <= 0.0f64 || t >= 1.0f64 || s <= 0.0f64 || s >= 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let q: V = add(start, mul(dir, t));
                let d: f64 = dist(q, end);
                if d < nearest
                    && d < fmax(
                        1.0f64,
                        fmax(width, num(w, c"thickness".as_ptr().cast_mut())),
                    )
                {
                    best = rounded(q);
                    nearest = d;
                }
            }
            i += 1;
        }
    }
    return best;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WallSpan {
    pub lo: f64,
    pub hi: f64,
}
unsafe extern "C" fn by_start(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut WallSpan)).lo - (*(b as *mut WallSpan)).lo;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

#[no_mangle]
pub unsafe extern "C" fn wall_covered(a: V, b: V, divider: bool) -> bool {
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let len: f64 = dist(a, b);
    if len < 1.0f64 || count(walls) == 0 {
        return false;
    }
    let dir: V = unit(sub(b, a));
    let list: *mut WallSpan = (resize(
        null_mut::<c_void>(),
        ((count(walls) as usize) * size_of::<WallSpan>()),
    ) as *mut WallSpan);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !here(w)
                    || (!divider
                        && (is(
                            w,
                            c"kind".as_ptr().cast_mut(),
                            c"divider".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = sub(pt(w, c"a".as_ptr().cast_mut()), a);
                let y: V = sub(pt(w, c"b".as_ptr().cast_mut()), a);
                if fabs(cross(x, dir)) >= 0.5f64 || fabs(cross(y, dir)) >= 0.5f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let u: f64 = dot(x, dir);
                let v0: f64 = dot(y, dir);
                let lo: f64 = fmax(0.0f64, fmin(u, v0));
                let hi: f64 = fmin(len, fmax(u, v0));
                if hi - lo >= 1.0f64 {
                    (*list.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = WallSpan { lo: lo, hi: hi };
                }
            }
            i += 1;
        }
    }
    qsort(
        list as *mut c_void,
        n as usize,
        size_of::<WallSpan>(),
        by_start as *mut c_void,
    );
    let mut reach: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while (i < n && (*list.offset(i as isize)).lo <= reach + 0.5f64) {
            reach = fmax(reach, (*list.offset(i as isize)).hi);
            i += 1;
        }
    }
    free(list as *mut c_void);
    return reach >= len - 0.5f64;
}

#[no_mangle]
pub unsafe extern "C" fn draw_wall(a: V, b: V, tool: i32, variant: i32) -> *mut Json {
    let mut width: f64 = 0.0;
    let mut kind: *mut i8 = null_mut::<i8>();
    let attrs: *mut Json = wall_attributes(tool, variant, &raw mut width, &raw mut kind);
    let w: *mut Json = wall_with(plan(), level_id(), a, b, width, kind, attrs);
    drop(attrs);
    return w;
}

#[no_mangle]
pub unsafe extern "C" fn arc_points(
    a: V,
    b: V,
    through: V,
    facet: f64,
    points: *mut V,
    center: *mut V,
) -> i32 {
    let mut sweep: f64 = 0.0;
    if dist(a, b) < 1.0f64
        || fabs(cross(unit(sub(b, a)), sub(through, a))) < 0.5f64
        || !arc_geometry(a, through, b, center, &raw mut sweep)
    {
        return 0;
    }
    let u: V = sub(a, *center);
    if length(u) > 10000000.0f64 {
        return 0;
    }
    let mut n: i32 = clamp(
        ceil(
            (fabs(sweep) * 180.0f64) / 3.141592653589793f64 / clamp(facet, 0.5f64, 180.0f64)
                - 1e-09f64,
        ),
        1.0f64,
        360.0f64,
    ) as i32;
    while (n > 1 && 2.0f64 * length(u) * sin((fabs(sweep) * 0.5f64) / (n as f64)) < 1.002f64) {
        n -= 1;
    }
    (*points.offset(0isize)) = a;
    (*points.offset(n as isize)) = b;
    {
        let mut i: i32 = 1;
        while i < n {
            (*points.offset(i as isize)) =
                rounded(add(*center, rotate(u, (sweep * (i as f64)) / (n as f64))));
            i += 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn select_curve(w: *mut Json) {
    let curve: *mut Json = get(w, c"curve".as_ptr().cast_mut());
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    if (*id(curve)) == 0 {
        return;
    }
    select_one(w);
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let other: *mut Json = at(walls, i);
                if w != other
                    && (here(other) as i32) != 0
                    && (is(
                        get(other, c"curve".as_ptr().cast_mut()),
                        c"id".as_ptr().cast_mut(),
                        id(curve),
                    ) as i32)
                        != 0
                {
                    toggle_selection(other);
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn build_curve(a: V, b: V, through: V, facet: f64, variant: i32) -> bool {
    let mut q: [V; 361] = [zeroed::<V>(); 361];
    let mut center: V = zeroed::<V>();
    let n: i32 = arc_points(a, b, through, facet, &raw mut q as *mut V, &raw mut center);
    let tool: i32 = if variant == CURVE_INT {
        INTERIOR
    } else {
        (if variant == CURVE_FOUND {
            FOUNDATION
        } else {
            (if variant == CURVE_HALF {
                HALF_WALL
            } else {
                EXTERIOR
            })
        })
    };
    if n == 0 || dist(a, center) > 100000.0f64 {
        let straight: *mut Json = draw_wall(a, b, tool, variant);
        if !straight.is_null() {
            select_one(straight);
        }
        return (straight != (null_mut::<c_void>() as *mut Json));
    }
    let mut width: f64 = 0.0;
    let mut kind: *mut i8 = null_mut::<i8>();
    let attrs: *mut Json = wall_attributes(tool, variant, &raw mut width, &raw mut kind);
    let curve: *mut Json = put(attrs, c"curve".as_ptr().cast_mut(), node(OBJECT));
    static mut serial: u32 = unsafe { 0 };
    let mut key: [i8; 80] = [0; 80];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 80]>(),
        c"curve-%llu-%u".as_ptr().cast_mut(),
        GetTickCount64(),
        {
            let place = &raw mut serial;
            *place += 1;
            *place
        },
    );
    setstr(curve, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
    setnum(curve, c"cx".as_ptr().cast_mut(), center.x);
    setnum(curve, c"cy".as_ptr().cast_mut(), center.y);
    setnum(curve, c"r".as_ptr().cast_mut(), dist(a, center));
    setnum(curve, c"facet".as_ptr().cast_mut(), facet);
    let mut ok: bool = true;
    let mut first: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let w: *mut Json = wall_with(
                    plan(),
                    level_id(),
                    *(&raw mut q as *mut V).offset(i as isize),
                    *(&raw mut q as *mut V).offset((i + 1) as isize),
                    width,
                    kind,
                    attrs,
                );
                if w.is_null() {
                    ok = false;
                    break 'cycle1;
                }
                if first.is_null()
                    && (is(
                        get(w, c"curve".as_ptr().cast_mut()),
                        c"id".as_ptr().cast_mut(),
                        &raw mut key as *mut i8,
                    ) as i32)
                        != 0
                {
                    first = w;
                }
            }
            i += 1;
        }
    }
    drop(attrs);
    if (ok as i32) != 0 && !first.is_null() {
        select_curve(first);
    }
    return (ok as i32) != 0 && !first.is_null();
}

#[no_mangle]
pub unsafe extern "C" fn build_polygon(center: V, sides: i32, by: *mut i8, size: f64) -> bool {
    if sides < 3 || sides > 64 || size < 1.0f64 || size > 100000.0f64 {
        return false;
    }
    let radius: f64 = if strcmp(by, c"side".as_ptr().cast_mut()) == 0 {
        (size / (2.0f64 * sin(3.141592653589793f64 / (sides as f64))))
    } else {
        (if strcmp(by, c"flat".as_ptr().cast_mut()) == 0 {
            (size / cos(3.141592653589793f64 / (sides as f64)))
        } else {
            size
        })
    };
    let mut q: [V; 64] = [zeroed::<V>(); 64];
    {
        let mut i: i32 = 0;
        while i < sides {
            (*(&raw mut q as *mut V).offset(i as isize)) = rounded(add(
                center,
                rotate(
                    v(radius, 0.0f64),
                    3.141592653589793f64 / 2.0f64
                        + 3.141592653589793f64 / (sides as f64)
                        + (2.0f64 * 3.141592653589793f64 * (i as f64)) / (sides as f64),
                ),
            ));
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < sides {
            if draw_wall(
                *(&raw mut q as *mut V).offset(i as isize),
                *(&raw mut q as *mut V).offset(((i + 1) % sides) as isize),
                EXTERIOR,
                0,
            )
            .is_null()
            {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

/* A loose end can meet another loose end, or meet a wall at a T.
Leave already joined endpoints and the centers of openings in place. */

unsafe fn connected(walls: *mut Json, w: *mut Json, p: V) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if (w != o
                    && (is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    && dist(
                        p,
                        closest(
                            p,
                            pt(o, c"a".as_ptr().cast_mut()),
                            pt(o, c"b".as_ptr().cast_mut()),
                        ),
                    ) < 0.5f64)
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn carried_on(walls: *mut Json, w: *mut Json, q: V) -> bool {
    let u: V = unit(sub(
        q,
        pt(
            w,
            if dist(q, pt(w, c"a".as_ptr().cast_mut())) < 0.01f64 {
                c"b".as_ptr().cast_mut()
            } else {
                c"a".as_ptr().cast_mut()
            },
        ),
    ));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if o == w
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < 2 {
                        {
                            if dist(
                                q,
                                pt(
                                    o,
                                    if k != 0 {
                                        c"b".as_ptr().cast_mut()
                                    } else {
                                        c"a".as_ptr().cast_mut()
                                    },
                                ),
                            ) >= 0.01f64
                            {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let d: V = unit(sub(
                                pt(
                                    o,
                                    if k != 0 {
                                        c"a".as_ptr().cast_mut()
                                    } else {
                                        c"b".as_ptr().cast_mut()
                                    },
                                ),
                                q,
                            ));
                            if dot(u, d) > 0.0f64 && fabs(cross(u, d)) < 0.0001f64 {
                                return true;
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn along_wall(walls: *mut Json, wall: *mut Json, q: V) -> bool {
    let a: V = pt(wall, c"a".as_ptr().cast_mut());
    let b: V = pt(wall, c"b".as_ptr().cast_mut());
    if dist(q, a) < 1e-08f64 {
        return carried_on(walls, wall, a);
    }
    if dist(q, b) < 1e-08f64 {
        return carried_on(walls, wall, b);
    }
    return true;
}

unsafe fn end_fits(p: *mut Json, w: *mut Json, end: i32, point0: V, apply: bool) -> bool {
    let a: V = if end != 0 {
        pt(w, c"a".as_ptr().cast_mut())
    } else {
        point0
    };
    let b: V = if end != 0 {
        point0
    } else {
        pt(w, c"b".as_ptr().cast_mut())
    };
    let len: f64 = dist(a, b);
    if len < 1.0f64 {
        return false;
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let offset: f64 = dot(
                    sub(along(w, num(o, c"offset".as_ptr().cast_mut())), a),
                    unit(sub(b, a)),
                );
                let r: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                if offset < r - 0.001f64 || offset + r > len + 0.001f64 {
                    return false;
                }
                if apply {
                    setnum(o, c"offset".as_ptr().cast_mut(), offset);
                }
            }
            i += 1;
        }
    }
    if apply {
        let u: V = unit(sub(b, a));
        let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(regions) {
                {
                    let r: *mut Json = at(regions, i);
                    if !is(r, c"wallId".as_ptr().cast_mut(), id(w)) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    if !flag(r, c"full".as_ptr().cast_mut())
                        || !get(r, c"from".as_ptr().cast_mut()).is_null()
                    {
                        setnum(
                            r,
                            c"s0".as_ptr().cast_mut(),
                            dot(sub(along(w, num(r, c"s0".as_ptr().cast_mut())), a), u),
                        );
                    }
                    if !flag(r, c"full".as_ptr().cast_mut())
                        || !get(r, c"to".as_ptr().cast_mut()).is_null()
                    {
                        setnum(
                            r,
                            c"s1".as_ptr().cast_mut(),
                            dot(sub(along(w, num(r, c"s1".as_ptr().cast_mut())), a), u),
                        );
                    }
                }
                i += 1;
            }
        }
        dim_transfer(p, w, w, a, u);
        setpt(
            w,
            if end != 0 {
                c"b".as_ptr().cast_mut()
            } else {
                c"a".as_ptr().cast_mut()
            },
            point0,
        );
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn repair_connections(p: *mut Json, level: *mut i8, tolerance: f64) -> i32 {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let joins: *mut Json = node(ARRAY);
    let mut fixed: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level)
                    || !get(w, c"curve".as_ptr().cast_mut()).is_null()
                    || (item_locked(w) as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut end: i32 = 0;
                    'cycle2: while end < 2 {
                        {
                            let pt0: V = pt(
                                w,
                                if end != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let opposite: V = pt(
                                w,
                                if end != 0 {
                                    c"a".as_ptr().cast_mut()
                                } else {
                                    c"b".as_ptr().cast_mut()
                                },
                            );
                            if connected(walls, w, pt0) {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            let reach: f64 =
                                fmax(tolerance, num(w, c"thickness".as_ptr().cast_mut()));
                            let mut best: f64 = reach + 0.0001f64;
                            let mut corner: *mut Json = null_mut::<Json>();
                            let mut other_end: i32 = 0;
                            let mut target: V = pt0;
                            {
                                let mut j: i32 = 0;
                                'cycle3: while j < count(walls) {
                                    {
                                        let o: *mut Json = at(walls, j);
                                        if o == w || !is(o, c"levelId".as_ptr().cast_mut(), level) {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let a: V = pt(o, c"a".as_ptr().cast_mut());
                                        let b: V = pt(o, c"b".as_ptr().cast_mut());
                                        let mut c: V = closest(pt0, a, b);
                                        if dist(pt0, c) > reach {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let u: V = vec(w);
                                        let v0: V = vec(o);
                                        let det: f64 = cross(u, v0);
                                        let crosses: bool =
                                            fabs(det) > 0.05f64 * length(u) * length(v0);
                                        let x: V = if (crosses as i32) != 0 {
                                            add(pt0, mul(u, cross(sub(a, pt0), v0) / det))
                                        } else {
                                            c
                                        };
                                        {
                                            let mut k: i32 = 0;
                                            'cycle4: while k < 2 {
                                                {
                                                    let q: V = if k != 0 { b } else { a };
                                                    let d: f64 = dist(pt0, q);
                                                    if d >= best
                                                        || (connected(walls, o, q) as i32) != 0
                                                    {
                                                        {
                                                            k += 1;
                                                            continue 'cycle4;
                                                        }
                                                    }
                                                    let meet: bool =
                                                        (get(o, c"curve".as_ptr().cast_mut())
                                                            .is_null()
                                                            && (crosses as i32) != 0
                                                            && dist(pt0, x) <= reach
                                                            && dist(q, x) <= reach
                                                            && !item_locked(o));
                                                    let pos: V = if (meet as i32) != 0 {
                                                        rounded(x)
                                                    } else {
                                                        q
                                                    };
                                                    if dist(pos, opposite) < 1.0f64 {
                                                        {
                                                            k += 1;
                                                            continue 'cycle4;
                                                        }
                                                    }
                                                    target = pos;
                                                    corner = (if (meet as i32) != 0 {
                                                        o
                                                    } else {
                                                        null_mut::<Json>()
                                                    });
                                                    other_end = k;
                                                    best = d;
                                                }
                                                k += 1;
                                            }
                                        }
                                        let projected: V = closest(x, a, b);
                                        if ((crosses as i32) != 0
                                            && dist(x, projected) < 0.01f64
                                            && (along_wall(walls, o, projected) as i32) != 0)
                                        {
                                            c = x;
                                        } else if !along_wall(walls, o, c) {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let d: f64 = dist(pt0, c);
                                        if d < best && dist(c, opposite) >= 1.0f64 {
                                            target = rounded(c);
                                            corner = null_mut::<Json>();
                                            best = d;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                            if dist(target, pt0) < 0.001f64 && corner.is_null() {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !end_fits(p, w, end, target, false)
                                || (!corner.is_null()
                                    && !end_fits(p, corner, other_end, target, false))
                            {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            end_fits(p, w, end, target, true);
                            if !corner.is_null() {
                                end_fits(p, corner, other_end, target, true);
                            }
                            let mark: *mut Json = push(joins, point(target));
                            setstr(mark, c"id".as_ptr().cast_mut(), id(w));
                            fixed += 1;
                        }
                        end += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if option(
        settings(p),
        c"autoMergeCollinearWalls".as_ptr().cast_mut(),
        true,
    ) {
        {
            let mut k: i32 = 0;
            'cycle5: while k < count(joins) {
                {
                    let mark: *mut Json = at(joins, k);
                    let w: *mut Json = find_id(walls, id(mark));
                    if w.is_null() {
                        {
                            k += 1;
                            continue 'cycle5;
                        }
                    }
                    let q: V = xy(mark);
                    {
                        let mut j: i32 = 0;
                        'cycle6: while j < count(walls) {
                            {
                                let other: *mut Json = at(walls, j);
                                if (other != w
                                    && (dist(pt(other, c"a".as_ptr().cast_mut()), q) < 0.01f64
                                        || dist(pt(other, c"b".as_ptr().cast_mut()), q) < 0.01f64)
                                    && !item_locked(other)
                                    && (join_wall(p, w, other) as i32) != 0)
                                {
                                    break 'cycle6;
                                }
                            }
                            j += 1;
                        }
                    }
                }
                k += 1;
            }
        }
    }
    drop(joins);
    return fixed;
}

#[no_mangle]
pub unsafe extern "C" fn region_wall_at(p: V) -> *mut Json {
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let mut best: *mut Json = null_mut::<Json>();
    let mut distance: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !here(w)
                    || !carries_region(w)
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"slab-footing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"invisible".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || !object_visible(plan(), w, c"walls".as_ptr().cast_mut(), false)
                    || (item_locked(w) as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let gap: f64 = dist(
                    p,
                    closest(
                        p,
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                    ),
                );
                if gap < distance
                    && gap
                        <= num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64
                            + 4.0f64 / fmax(0.01f64, tool_zoom())
                {
                    best = w;
                    distance = gap;
                }
            }
            i += 1;
        }
    }
    return best;
}

#[no_mangle]
pub unsafe extern "C" fn region_draft(w: *mut Json, a: V, b: V, full: bool) -> *mut Json {
    if !carries_region(w)
        || (item_locked(w) as i32) != 0
        || (layer_locked(c"wall-regions".as_ptr().cast_mut()) as i32) != 0
    {
        return null_mut::<Json>();
    }
    let axis: V = unit(vec(w));
    let len: f64 = length(vec(w));
    let x: f64 = dot(sub(a, pt(w, c"a".as_ptr().cast_mut())), axis);
    let y: f64 = dot(sub(b, pt(w, c"a".as_ptr().cast_mut())), axis);
    let start: f64 = if (full as i32) != 0 {
        0.0f64
    } else {
        clamp(fmin(x, y), 0.0f64, len)
    };
    let end: f64 = if (full as i32) != 0 {
        len
    } else {
        clamp(fmax(x, y), 0.0f64, len)
    };
    if end - start < 0.1f64 {
        return null_mut::<Json>();
    }
    let side: *mut i8 = if cross(axis, sub(a, pt(w, c"a".as_ptr().cast_mut()))) >= 0.0f64 {
        c"left".as_ptr().cast_mut()
    } else {
        c"right".as_ptr().cast_mut()
    };
    let r: *mut Json = node(OBJECT);
    setstr(r, c"wallId".as_ptr().cast_mut(), id(w));
    setstr(r, c"side".as_ptr().cast_mut(), side);
    setnum(r, c"s0".as_ptr().cast_mut(), start);
    setnum(r, c"s1".as_ptr().cast_mut(), end);
    setbool(r, c"full".as_ptr().cast_mut(), full);
    if full {
        full_region(plan(), w, r, x);
    }
    setnum(r, c"y0".as_ptr().cast_mut(), 0.0f64);
    setnum(
        r,
        c"y1".as_ptr().cast_mut(),
        if (full as i32) != 0 {
            num(w, c"height".as_ptr().cast_mut())
        } else {
            fmin(num(w, c"height".as_ptr().cast_mut()), 36.0f64)
        },
    );
    return r;
}

#[no_mangle]
pub unsafe extern "C" fn wall_region(
    w: *mut Json,
    a: V,
    b: V,
    full: bool,
    material_id: *mut i8,
) -> *mut Json {
    let r: *mut Json = region_draft(w, a, b, full);
    if r.is_null() {
        return null_mut::<Json>();
    }
    if full {
        let x: f64 = dot(sub(a, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w)));
        let regions: *mut Json = get(plan(), c"wallRegions".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(regions) {
                {
                    let o: *mut Json = at(regions, i);
                    if ((is(o, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                        && (flag(o, c"full".as_ptr().cast_mut()) as i32) != 0
                        && (is(
                            o,
                            c"side".as_ptr().cast_mut(),
                            text(r, c"side".as_ptr().cast_mut()),
                        ) as i32)
                            != 0
                        && (get(o, c"from".as_ptr().cast_mut()).is_null()
                            || x >= num(o, c"s0".as_ptr().cast_mut()))
                        && (get(o, c"to".as_ptr().cast_mut()).is_null()
                            || x <= num(o, c"s1".as_ptr().cast_mut())))
                    {
                        drop(r);
                        return (if (item_locked(o) as i32) != 0 {
                            null_mut::<Json>()
                        } else {
                            o
                        });
                    }
                }
                i += 1;
            }
        }
    }
    assign_entity_id(r, c"wallRegions".as_ptr().cast_mut());
    if push(ensure(plan(), c"wallRegions".as_ptr().cast_mut(), ARRAY), r).is_null() {
        return null_mut::<Json>();
    }
    if !material_id.is_null()
        && (*material_id as i32) != 0
        && !(strcmp(material_id, c"stone-ledgestone".as_ptr().cast_mut()) == 0)
    {
        let mut key: [i8; 128] = [0; 128];
        snprintf(
            &raw mut key as *mut i8,
            size_of::<[i8; 128]>(),
            c"%s:face".as_ptr().cast_mut(),
            id(r),
        );
        setstr(
            ensure(plan(), c"materials".as_ptr().cast_mut(), OBJECT),
            &raw mut key as *mut i8,
            material_id,
        );
    }
    return r;
}

unsafe fn region_line(o: *mut Json, w: *mut Json, axis: V) -> bool {
    return ((carries_region(o) as i32) != 0
        && (is(
            o,
            c"levelId".as_ptr().cast_mut(),
            text(w, c"levelId".as_ptr().cast_mut()),
        ) as i32)
            != 0
        && fabs(
            num(o, c"thickness".as_ptr().cast_mut()) - num(w, c"thickness".as_ptr().cast_mut()),
        ) < 0.01f64
        && fabs(dot(unit(vec(o)), axis)) > 0.9999f64
        && fabs(cross(
            axis,
            sub(
                pt(o, c"a".as_ptr().cast_mut()),
                pt(w, c"a".as_ptr().cast_mut()),
            ),
        )) < 0.5f64);
}

unsafe fn continues_line(walls: *mut Json, w: *mut Json, p: V, axis: V) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if (o != w
                    && (dist(pt(o, c"a".as_ptr().cast_mut()), p) < 0.01f64
                        || dist(pt(o, c"b".as_ptr().cast_mut()), p) < 0.01f64)
                    && (region_line(o, w, axis) as i32) != 0)
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn eighth(x: f64) -> f64 {
    return floor(x * 8.0f64 + 0.5f64) / 8.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn region_rectangle(
    w: *mut Json,
    normal: V,
    start: V,
    end: V,
    material_id: *mut i8,
) -> i32 {
    if !carries_region(w)
        || (item_locked(w) as i32) != 0
        || (layer_locked(c"wall-regions".as_ptr().cast_mut()) as i32) != 0
    {
        return 0;
    }
    let bottom: f64 = fmax(0.0f64, fmin(start.y, end.y));
    let top: f64 = fmax(start.y, end.y);
    if fabs(end.x - start.x) < 1.0f64 || top - bottom < 1.0f64 {
        return 0;
    }
    let u: V = unit(vec(w));
    let p0: V = along(w, start.x);
    let p1: V = along(w, end.x);
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if !region_line(o, w, u)
                    || (item_locked(o) as i32) != 0
                    || !object_visible(plan(), o, c"walls".as_ptr().cast_mut(), true)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(o, c"a".as_ptr().cast_mut());
                let b: V = pt(o, c"b".as_ptr().cast_mut());
                let dir: V = unit(vec(o));
                let x: f64 = dot(sub(p0, a), dir);
                let y: f64 = dot(sub(p1, a), dir);
                let len: f64 = dist(a, b);
                let width: f64 = num(o, c"thickness".as_ptr().cast_mut());
                let mut lo: f64 = fmin(x, y);
                let mut hi: f64 = fmax(x, y);
                if hi < 0.0f64 || lo > len {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                lo = fmax(
                    lo,
                    if (continues_line(walls, o, a, u) as i32) != 0 {
                        0.0f64
                    } else {
                        (-width)
                    },
                );
                hi = fmin(
                    hi,
                    len + (if (continues_line(walls, o, b, u) as i32) != 0 {
                        0.0f64
                    } else {
                        width
                    }),
                );
                if hi - lo < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let r: *mut Json = wall_region(
                    o,
                    add(along(o, lo), normal),
                    add(along(o, hi), normal),
                    false,
                    material_id,
                );
                if r.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                setnum(r, c"s0".as_ptr().cast_mut(), eighth(lo));
                setnum(r, c"s1".as_ptr().cast_mut(), eighth(hi));
                setnum(r, c"y0".as_ptr().cast_mut(), eighth(bottom));
                setnum(r, c"y1".as_ptr().cast_mut(), eighth(top));
                if n == 0 {
                    select_one(r);
                } else {
                    toggle_selection(r);
                }
                n += 1;
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn region_position(pixel: V, pos: *mut V) -> bool {
    let mut eye: V3 = zeroed::<V3>();
    let mut dir: V3 = zeroed::<V3>();
    let w: *mut Json = app.region_drag.wall;
    if w.is_null()
        || !(strcmp(entity_group(plan(), w), c"walls".as_ptr().cast_mut()) == 0)
        || !view_ray(pixel, &raw mut eye, &raw mut dir)
    {
        return false;
    }
    let n: V = app.region_drag.normal;
    let origin: V = pt(w, c"a".as_ptr().cast_mut());
    let d: V = v(dir.x, dir.z);
    let e: V = v(eye.x, eye.z);
    let den: f64 = dot(n, d);
    if fabs(den) < 1e-08f64 {
        return false;
    }
    let travel0: f64 =
        (num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + dot(sub(origin, e), n)) / den;
    if (travel0 < 0.0f64 && !orthographic_view()) || fabs(travel0) > 10000000.0f64 {
        return false;
    }
    let s: f64 = dot(sub(add(e, mul(d, travel0)), origin), unit(vec(w)));
    (*pos) = v(s, (eye.y + dir.y * travel0) - app.region_drag.base);
    return true;
}

unsafe fn region_start(pixel: V) -> bool {
    let mut hit: PaintHit = zeroed::<PaintHit>();
    if !view_surface(pixel.x as i32, pixel.y as i32, &raw mut hit)
        || hit.owner.is_null()
        || (layer_locked(c"wall-regions".as_ptr().cast_mut()) as i32) != 0
    {
        return false;
    }
    let group: *mut i8 = entity_group(plan(), hit.owner);
    let mut w: *mut Json = null_mut::<Json>();
    let mut side: i32 = 0;
    if strcmp(group, c"wallRegions".as_ptr().cast_mut()) == 0 {
        w = host(plan(), hit.owner);
        side = if (is(
            hit.owner,
            c"side".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            (-1i32)
        } else {
            1
        };
    } else if strcmp(group, c"openings".as_ptr().cast_mut()) == 0 {
        let mut eye: V3 = zeroed::<V3>();
        let mut dir: V3 = zeroed::<V3>();
        w = host(plan(), hit.owner);
        if !w.is_null() && (view_ray(pixel, &raw mut eye, &raw mut dir) as i32) != 0 {
            side = if cross(vec(w), v(dir.x, dir.z)) < 0.0f64 {
                1
            } else {
                (-1i32)
            };
        }
    } else if strcmp(group, c"walls".as_ptr().cast_mut()) == 0 {
        w = hit.owner;
        if strncmp(
            &raw mut hit.slot as *mut i8,
            c"left".as_ptr().cast_mut(),
            4usize,
        ) == 0
            || strcmp(
                &raw mut hit.slot as *mut i8,
                c"lower-left".as_ptr().cast_mut(),
            ) == 0
        {
            side = 1;
        }
        if strncmp(
            &raw mut hit.slot as *mut i8,
            c"right".as_ptr().cast_mut(),
            5usize,
        ) == 0
            || strcmp(
                &raw mut hit.slot as *mut i8,
                c"lower-right".as_ptr().cast_mut(),
            ) == 0
        {
            side = -1i32;
        }
        if side != 0 && fabs(dot(perp(unit(vec(w))), v(hit.normal.x, hit.normal.z))) < 0.5f64 {
            return false;
        }
    }
    if side == 0 || !carries_region(w) || (item_locked(w) as i32) != 0 {
        return false;
    }
    app.region_drag.wall = w;
    app.region_drag.normal = mul(perp(unit(vec(w))), side as f64);
    app.region_drag.base = num(hit.level, c"elevation".as_ptr().cast_mut());
    if !region_position(pixel, &raw mut app.region_drag.a) {
        app.region_drag.wall = null_mut::<Json>();
        return false;
    }
    app.region_drag.b = app.region_drag.a;
    app.start = {
        let value = pixel;
        app.end = value;
        value
    };
    app.drag = 5;
    if !app.gl.is_null() {
        SetCapture(app.gl);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn region_pointer(msg: u32, pixel: V) -> bool {
    if msg == 513u32
        && app.drag == 0
        && app.click_nav == 0
        && !walker_view()
        && app.view != FRAME_VIEW
    {
        return region_start(pixel);
    }
    if app.drag != 5 {
        return false;
    }
    if msg == 516u32 || msg == 31u32 {
        cancel_drag();
        return true;
    }
    if msg != 512u32 && msg != 514u32 {
        return true;
    }
    app.end = pixel;
    let valid: bool = region_position(pixel, &raw mut app.region_drag.b);
    if msg == 514u32 {
        let w: *mut Json = app.region_drag.wall;
        let a: V = app.region_drag.a;
        let b: V = app.region_drag.b;
        let n: V = app.region_drag.normal;
        app.drag = 0;
        app.region_drag.wall = null_mut::<Json>();
        if !app.gl.is_null() && GetCapture() == app.gl {
            ReleaseCapture();
        }
        if !valid {
            redraw();
            return true;
        }
        let mat: *mut i8 = c"stone-ledgestone".as_ptr().cast_mut();
        if dist(app.start, pixel) <= 4.0f64 {
            let q: V = add(along(w, a.x), n);
            let before: i32 = count(get(plan(), c"wallRegions".as_ptr().cast_mut()));
            let r: *mut Json = wall_region(w, q, q, true, mat);
            if !r.is_null() {
                select_one(r);
                if before != count(get(plan(), c"wallRegions".as_ptr().cast_mut())) {
                    changed(true);
                } else {
                    update_ui();
                }
            }
        } else if region_rectangle(w, n, a, b, mat) != 0 {
            changed(true);
        }
    }
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn region_preview() {
    let w: *mut Json = app.region_drag.wall;
    if w.is_null()
        || !(strcmp(entity_group(plan(), w), c"walls".as_ptr().cast_mut()) == 0)
        || dist(app.start, app.end) <= 4.0f64
    {
        return;
    }
    let a: V = app.region_drag.a;
    let b: V = app.region_drag.b;
    let n: V = app.region_drag.normal;
    let y0: f64 = app.region_drag.base + fmax(0.0f64, fmin(a.y, b.y));
    let y1: f64 = app.region_drag.base + fmax(a.y, b.y);
    if y1 <= y0 {
        return;
    }
    let offset: V = mul(
        n,
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 0.3f64,
    );
    let p: V = add(along(w, a.x), offset);
    let q: V = add(along(w, b.x), offset);
    glPushAttrib(1048575u32);
    glDisable(2929u32);
    glDisable(2896u32);
    glDisable(3553u32);
    glDisable(2884u32);
    glEnable(3042u32);
    glBlendFunc(770u32, 771u32);
    let ink: u32 = drawing_colors(app.prefs).line;
    glColor4ub(
        ((ink as u64) & 255u64) as u8,
        (((((ink as u16) as i32) >> 8) as u64) & 255u64) as u8,
        (((ink >> 16) as u64) & 255u64) as u8,
        90u8,
    );
    glBegin(7u32);
    glVertex3d(p.x, y0, p.y);
    glVertex3d(q.x, y0, q.y);
    glVertex3d(q.x, y1, q.y);
    glVertex3d(p.x, y1, p.y);
    glEnd();
    glPopAttrib();
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RegionEdit {
    pub ui: Inspector,
    pub wall: *mut Json,
    pub previous: *mut Json,
    pub faces: Faces,
    pub profiles: Profiles,
    pub anchor: f64,
    pub area: [i8; 80],
    pub length: [i8; 64],
    pub facing: [i8; 384],
}
unsafe fn region_value_changed(v0: *mut Json, prior: *mut Json, field: *mut i8) -> bool {
    return fabs(num(v0, field) - num(prior, field)) > 1e-07f64;
}

/* A whole face is attached to its bounding T-junctions, while a
rectangle is measured from the start of its host wall. */

unsafe fn resolve_region(edit: *mut RegionEdit, r: *mut Json) -> bool {
    let prior: *mut Json = (*edit).previous;
    let w: *mut Json = (*edit).wall;
    let was: bool = flag(prior, c"full".as_ptr().cast_mut());
    let full: bool = flag(r, c"full".as_ptr().cast_mut());
    let other: bool = !is(
        r,
        c"side".as_ptr().cast_mut(),
        text(prior, c"side".as_ptr().cast_mut()),
    );
    let len: f64 = length(vec(w));
    if !was {
        (*edit).anchor = clamp(
            (num(prior, c"s0".as_ptr().cast_mut()) + num(prior, c"s1".as_ptr().cast_mut()))
                * 0.5f64,
            0.0f64,
            len,
        );
    }
    if full {
        if !was || (other as i32) != 0 {
            full_region(plan(), w, r, (*edit).anchor);
            setnum(r, c"y0".as_ptr().cast_mut(), 0.0f64);
            setnum(
                r,
                c"y1".as_ptr().cast_mut(),
                num(w, c"height".as_ptr().cast_mut()),
            );
        } else {
            let mut bounds: [*mut i8; 4] = [
                c"s0".as_ptr().cast_mut(),
                c"s1".as_ptr().cast_mut(),
                c"from".as_ptr().cast_mut(),
                c"to".as_ptr().cast_mut(),
            ];
            {
                let mut i: i32 = 0;
                while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                    {
                        let key: *mut i8 = *(&raw mut bounds as *mut *mut i8).offset(i as isize);
                        if !get(prior, key).is_null() {
                            put(r, key, copy(get(prior, key)));
                        } else {
                            unset(r, key);
                        }
                    }
                    i += 1;
                }
            }
        }
    } else {
        if was {
            let mut corners: [V; 4] = [zeroed::<V>(); 4];
            outline(
                get(plan(), c"walls".as_ptr().cast_mut()),
                w,
                &raw mut corners as *mut V,
            );
            let mut spans: *mut Range1 = null_mut::<Range1>();
            let n: i32 = region_spans(plan(), w, prior, &raw mut corners as *mut V, &raw mut spans);
            setnum(
                r,
                c"s0".as_ptr().cast_mut(),
                if n != 0 {
                    (*spans.offset(0isize)).lo
                } else {
                    0.0f64
                },
            );
            setnum(
                r,
                c"s1".as_ptr().cast_mut(),
                if n != 0 {
                    (*spans.offset((n - 1) as isize)).hi
                } else {
                    len
                },
            );
            setnum(r, c"y0".as_ptr().cast_mut(), 0.0f64);
            setnum(
                r,
                c"y1".as_ptr().cast_mut(),
                num(w, c"height".as_ptr().cast_mut()),
            );
            free(spans as *mut c_void);
        } else {
            let end: bool = region_value_changed(r, prior, c"s1".as_ptr().cast_mut());
            if !end
                && ((region_value_changed(r, prior, c"s0".as_ptr().cast_mut()) as i32) != 0
                    || (region_value_changed(r, prior, c"_width".as_ptr().cast_mut()) as i32) != 0)
            {
                setnum(
                    r,
                    c"s1".as_ptr().cast_mut(),
                    num(r, c"s0".as_ptr().cast_mut()) + num(r, c"_width".as_ptr().cast_mut()),
                );
            }
            if ((region_value_changed(r, prior, c"y1".as_ptr().cast_mut()) as i32) != 0
                && num(r, c"y1".as_ptr().cast_mut()) < num(r, c"y0".as_ptr().cast_mut()) + 1.0f64)
            {
                setnum(
                    r,
                    c"y0".as_ptr().cast_mut(),
                    num(r, c"y1".as_ptr().cast_mut()) - 1.0f64,
                );
            } else if (region_value_changed(r, prior, c"y0".as_ptr().cast_mut()) as i32) != 0
                && num(r, c"y0".as_ptr().cast_mut()) > num(r, c"y1".as_ptr().cast_mut()) - 1.0f64
            {
                setnum(
                    r,
                    c"y1".as_ptr().cast_mut(),
                    num(r, c"y0".as_ptr().cast_mut()) + 1.0f64,
                );
            }
        }
        unset(r, c"from".as_ptr().cast_mut());
        unset(r, c"to".as_ptr().cast_mut());
        let th: f64 = num(w, c"thickness".as_ptr().cast_mut());
        if num(r, c"s0".as_ptr().cast_mut()) < (-th) - 0.001f64
            || num(r, c"s1".as_ptr().cast_mut()) > len + th + 0.001f64
            || num(r, c"s1".as_ptr().cast_mut()) - num(r, c"s0".as_ptr().cast_mut()) < 0.5f64
            || num(r, c"y0".as_ptr().cast_mut()) < 0.0f64
            || num(r, c"y1".as_ptr().cast_mut()) > 10000.0f64
            || num(r, c"y1".as_ptr().cast_mut()) - num(r, c"y0".as_ptr().cast_mut()) < 0.5f64
        {
            return false;
        }
    }
    setnum(
        r,
        c"_width".as_ptr().cast_mut(),
        num(r, c"s1".as_ptr().cast_mut()) - num(r, c"s0".as_ptr().cast_mut()),
    );
    return true;
}

unsafe extern "C" fn region_changes(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut RegionEdit = context as *mut RegionEdit;
    let w: *mut Json = (*e).wall;
    let r: *mut Json = inspector_draft((*e).ui.target, changes);
    let mut keys: [*mut i8; 5] = [
        c"s0".as_ptr().cast_mut(),
        c"s1".as_ptr().cast_mut(),
        c"y0".as_ptr().cast_mut(),
        c"y1".as_ptr().cast_mut(),
        c"_width".as_ptr().cast_mut(),
    ];
    let ok: bool = resolve_region(e, r);
    (*e).ui.validation_error = (if (ok as i32) != 0 {
        null_mut::<u16>()
    } else {
        wide_ptr!("Keep the rectangle on the wall with end after start and top above bottom.")
    });
    if ok {
        drop((*e).previous);
        (*e).previous = r;
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                sync_inspector_field(
                    h,
                    (*e).ui.target,
                    changes,
                    r,
                    *(&raw mut keys as *mut *mut i8).offset(k as isize),
                );
                k += 1;
            }
        }
        let area: f64 = wall_region_area(
            app.lib,
            plan(),
            r,
            &raw mut (*e).faces,
            wall_profile((*e).profiles, w),
        );
        if units(plan()) >= MM {
            snprintf(
                &raw mut (*e).area as *mut i8,
                size_of::<[i8; 80]>(),
                c"%.2f m\xc2\xb2".as_ptr().cast_mut(),
                area * 0.0254f64 * 0.0254f64,
            );
        } else {
            snprintf(
                &raw mut (*e).area as *mut i8,
                size_of::<[i8; 80]>(),
                c"%.1f sq ft".as_ptr().cast_mut(),
                area / 144.0f64,
            );
        }
        let mid: f64 =
            (num(r, c"s0".as_ptr().cast_mut()) + num(r, c"s1".as_ptr().cast_mut())) * 0.5f64;
        let side: i32 = side_room(
            &raw mut (*e).faces,
            w,
            is(r, c"side".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()),
            along(w, mid),
        );
        let name: *mut i8 = if side >= 0 {
            text(
                (*(*e).faces.room.offset(side as isize)).tag,
                c"name".as_ptr().cast_mut(),
            )
        } else {
            c"".as_ptr().cast_mut()
        };
        snprintf(
            &raw mut (*e).facing as *mut i8,
            size_of::<[i8; 384]>(),
            c"Facing %s".as_ptr().cast_mut(),
            (if side < 0 {
                c"outside".as_ptr().cast_mut()
            } else {
                (if (*name as i32) != 0 {
                    name
                } else {
                    c"the room".as_ptr().cast_mut()
                })
            }),
        );
    } else {
        (*(&raw mut (*e).area as *mut i8).offset(0isize)) = 0 as i8;
        drop(r);
    }
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            enable_inspector_field(
                h,
                *(&raw mut keys as *mut *mut i8).offset(k as isize),
                !flag((*e).previous, c"full".as_ptr().cast_mut()),
            );
            k += 1;
        }
    }
    refresh_inspector_field(h, c"_area".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_facing".as_ptr().cast_mut());
}

unsafe fn edit_region(o: *mut Json) {
    let p: *mut Json = plan();
    let w: *mut Json = host(p, o);
    if !carries_region(w) {
        return;
    }
    let mats: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let values: *mut Json = copy(o);
    let mut key: [i8; 768] = [0; 768];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s:face".as_ptr().cast_mut(),
        id(o),
    );
    let material: *mut i8 = text(
        get(p, c"materials".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    );
    setstr(
        values,
        c"material".as_ptr().cast_mut(),
        if (*material as i32) != 0 {
            material
        } else {
            c"stone-ledgestone".as_ptr().cast_mut()
        },
    );
    let len: f64 = length(vec(w));
    let th: f64 = num(w, c"thickness".as_ptr().cast_mut());
    setnum(
        values,
        c"_width".as_ptr().cast_mut(),
        fabs(num(o, c"s1".as_ptr().cast_mut()) - num(o, c"s0".as_ptr().cast_mut())),
    );
    let mut edit: RegionEdit = RegionEdit {
        wall: w,
        previous: copy(values),
        anchor: (num(o, c"s0".as_ptr().cast_mut()) + num(o, c"s1".as_ptr().cast_mut())) * 0.5f64,
        ..zeroed()
    };
    plan_length(&raw mut edit.length as *mut i8, len, p);
    if !visiting_specs() {
        edit.faces = detect(p, text(w, c"levelId".as_ptr().cast_mut()));
        let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(levels) {
                if is(w, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                    edit.profiles = build_wall_profiles(app.lib, p, i, &raw mut edit.faces);
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    let mut f: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Region"),
            path: c"full".as_ptr().cast_mut(),
            label: wide_ptr!("Whole face"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"side".as_ptr().cast_mut(),
            label: wide_ptr!("Wall side"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"left=Left|right=Right".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"s0".as_ptr().cast_mut(),
            label: wide_ptr!("Start"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -th,
            max: len + th,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"s1".as_ptr().cast_mut(),
            label: wide_ptr!("End"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -th,
            max: len + th,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"y0".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 9999.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"y1".as_ptr().cast_mut(),
            label: wide_ptr!("Top"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 1.0f64,
            max: 10000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: mats,
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"_width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 1.0f64,
            max: len + 2.0f64 * th,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"_area".as_ptr().cast_mut(),
            label: wide_ptr!("Area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.area as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Wall"),
            path: c"_wall".as_ptr().cast_mut(),
            label: wide_ptr!("Wall length"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.length as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Wall"),
            path: c"_facing".as_ptr().cast_mut(),
            label: wide_ptr!("Selected side"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.facing as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Wall"),
            path: c"_openings".as_ptr().cast_mut(),
            label: wide_ptr!("Area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Excludes doors, windows and intersecting walls."
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
    ];
    edit.ui = Inspector {
        title: wide_ptr!("Wall Material Region"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        ..zeroed()
    };
    edit.ui.context = &raw mut edit as *mut c_void;
    edit.ui.on_edit = region_changes as *mut c_void;
    if inspect_settings(&raw mut edit.ui) {
        let next: *mut Json = if (visiting_specs() as i32) != 0 {
            values
        } else {
            edit.previous
        };
        let ok: bool = !visiting_specs() || (resolve_region(&raw mut edit, values) as i32) != 0;
        if ok {
            if is(
                next,
                c"material".as_ptr().cast_mut(),
                c"stone-ledgestone".as_ptr().cast_mut(),
            ) {
                unset(
                    get(p, c"materials".as_ptr().cast_mut()),
                    &raw mut key as *mut i8,
                );
            } else {
                setstr(
                    ensure(p, c"materials".as_ptr().cast_mut(), OBJECT),
                    &raw mut key as *mut i8,
                    text(next, c"material".as_ptr().cast_mut()),
                );
            }
            unset(next, c"material".as_ptr().cast_mut());
            unset(next, c"_width".as_ptr().cast_mut());
            unset(o, c"from".as_ptr().cast_mut());
            unset(o, c"to".as_ptr().cast_mut());
            merge_fields(o, next);
        }
        changed(ok);
    }
    free(edit.profiles.items as *mut c_void);
    free_faces(&raw mut edit.faces);
    drop(edit.previous);
    drop(values);
    release_finish_choices(mats);
}

unsafe fn curve_required(p: *mut Json, w: *mut Json) -> bool {
    if (flag(w, c"retainFraming".as_ptr().cast_mut()) as i32) != 0 || (has_paint(p, w) as i32) != 0
    {
        return true;
    }
    let mut sets: [*mut i8; 5] = [
        c"openings".as_ptr().cast_mut(),
        c"wallRegions".as_ptr().cast_mut(),
        c"cornerTrims".as_ptr().cast_mut(),
        c"objects".as_ptr().cast_mut(),
        c"framingMembers".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(p, *(&raw mut sets as *mut *mut i8).offset(j as isize));
                {
                    let mut k: i32 = 0;
                    while k < count(a) {
                        if is(at(a, k), c"wallId".as_ptr().cast_mut(), id(w)) {
                            return true;
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    let dims: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(dims) {
            {
                let anchors: *mut Json = get(at(dims, i), c"anchors".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    while k < count(anchors) {
                        if is(at(anchors, k), c"w".as_ptr().cast_mut(), id(w)) {
                            return true;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn resize_facet(p: *mut Json, w: *mut Json, len: f64, apply: bool) -> bool {
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let scale: f64 = len / fmax(0.001f64, length(vec(w)));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let offset: f64 = num(o, c"offset".as_ptr().cast_mut()) * scale;
                let r: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                if offset < r || offset + r > len {
                    return false;
                }
                if scale < 1.0f64 && !apply {
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < i {
                            {
                                let prior: *mut Json = at(ops, j);
                                if !is(prior, c"wallId".as_ptr().cast_mut(), id(w))
                                    || num(o, c"sill".as_ptr().cast_mut())
                                        >= num(prior, c"sill".as_ptr().cast_mut())
                                            + num(prior, c"height".as_ptr().cast_mut())
                                    || num(prior, c"sill".as_ptr().cast_mut())
                                        >= num(o, c"sill".as_ptr().cast_mut())
                                            + num(o, c"height".as_ptr().cast_mut())
                                {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                if fabs(num(prior, c"offset".as_ptr().cast_mut()) * scale - offset)
                                    < r + num(prior, c"width".as_ptr().cast_mut()) * 0.5f64
                                {
                                    return false;
                                }
                            }
                            j += 1;
                        }
                    }
                }
                if apply {
                    setnum(o, c"offset".as_ptr().cast_mut(), offset);
                }
            }
            i += 1;
        }
    }
    if apply {
        let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
        let dims: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle3: while i < count(regions) {
                {
                    let r: *mut Json = at(regions, i);
                    if !is(r, c"wallId".as_ptr().cast_mut(), id(w)) {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    if !get(r, c"s0".as_ptr().cast_mut()).is_null() {
                        setnum(
                            r,
                            c"s0".as_ptr().cast_mut(),
                            num(r, c"s0".as_ptr().cast_mut()) * scale,
                        );
                    }
                    if !get(r, c"s1".as_ptr().cast_mut()).is_null() {
                        setnum(
                            r,
                            c"s1".as_ptr().cast_mut(),
                            num(r, c"s1".as_ptr().cast_mut()) * scale,
                        );
                    }
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(dims) {
                {
                    let anchors: *mut Json = get(at(dims, i), c"anchors".as_ptr().cast_mut());
                    {
                        let mut k: i32 = 0;
                        while k < count(anchors) {
                            {
                                let a: *mut Json = at(anchors, k);
                                if (is(a, c"w".as_ptr().cast_mut(), id(w)) as i32) != 0
                                    && (is(a, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut())
                                        as i32)
                                        != 0
                                {
                                    setnum(
                                        a,
                                        c"s".as_ptr().cast_mut(),
                                        num(a, c"s".as_ptr().cast_mut()) * scale,
                                    );
                                }
                            }
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn revise_curve(w: *mut Json, mut radius: f64, mut facet: f64) -> bool {
    let mut chain: CurveChain = zeroed::<CurveChain>();
    let p: *mut Json = plan();
    if (!curve_chain(p, w, &raw mut chain)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (radius + facet) as f64) <= 0)
        || radius <= 0.0f64
        || radius > 1000000.0f64
        || fabs(chain.sweep) < 1e-07f64)
    {
        return false;
    }
    let n: i32 = chain.count;
    if (n < 1 || n > ((size_of::<[*mut Json; 360]>() / size_of::<*mut Json>()) as i32)) {
        return false;
    }
    let a: V = *(&raw mut chain.points as *mut V).offset(0isize);
    let b: V = *(&raw mut chain.points as *mut V).offset(n as isize);
    let mid: V = mul(add(a, b), 0.5f64);
    let axis: V = unit(sub(b, a));
    let half: f64 = dist(a, b) * 0.5f64;
    if half > radius + 0.001f64 || half < 0.5f64 {
        return false;
    }
    radius = fmax(half, radius);
    let h: f64 = sqrt(fmax(0.0f64, radius * radius - half * half));
    let sag: f64 = if fabs(chain.sweep) > 3.141592653589793f64 + 1e-06f64 {
        (radius + h)
    } else {
        ((half * half) / (radius + h))
    };
    let bend: V = add(mid, mul(perp(axis), copysign(sag, -chain.sweep)));
    let mut pts: [V; 361] = [zeroed::<V>(); 361];
    let mut center: V = zeroed::<V>();
    facet = clamp(facet, 0.5f64, 180.0f64);
    let m: i32 = arc_points(a, b, bend, facet, &raw mut pts as *mut V, &raw mut center);
    if (m < 1 || m >= ((size_of::<[V; 361]>() / size_of::<V>()) as i32)) {
        return false;
    }
    let mut keep: [bool; 360] = [false; 360];
    let mut required: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*(&raw mut keep as *mut bool).offset(i as isize)) = m >= n
                    || (curve_required(
                        p,
                        *(&raw mut chain.parts as *mut *mut Json).offset(i as isize),
                    ) as i32)
                        != 0;
                if *(&raw mut keep as *mut bool).offset(i as isize) {
                    required += 1;
                }
            }
            i += 1;
        }
    }
    if required > m {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < n && required < m {
            if !(*(&raw mut keep as *mut bool).offset(i as isize)) {
                (*(&raw mut keep as *mut bool).offset(i as isize)) = true;
                required += 1;
            }
            i += 1;
        }
    }
    let mut source: [i32; 360] = [0; 360];
    let mut k: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            if *(&raw mut keep as *mut bool).offset(i as isize) {
                (*(&raw mut source as *mut i32).offset(k as isize)) = i;
                if !resize_facet(
                    p,
                    *(&raw mut chain.parts as *mut *mut Json).offset(i as isize),
                    dist(
                        *(&raw mut pts as *mut V).offset(k as isize),
                        *(&raw mut pts as *mut V).offset((k + 1) as isize),
                    ),
                    false,
                ) {
                    return false;
                }
                k += 1;
            }
            i += 1;
        }
    }
    if k < 1 {
        return false;
    }
    select_one(null_mut::<Json>());
    {
        let mut i: i32 = 0;
        while i < m {
            {
                let extra: bool = i >= k;
                let old: i32 = if (extra as i32) != 0 {
                    (n - 1)
                } else {
                    (*(&raw mut source as *mut i32).offset(i as isize))
                };
                let prototype: *mut Json =
                    *(&raw mut chain.parts as *mut *mut Json).offset(old as isize);
                let part: *mut Json = if (extra as i32) != 0 {
                    create(
                        p,
                        c"walls".as_ptr().cast_mut(),
                        text(prototype, c"levelId".as_ptr().cast_mut()),
                    )
                } else {
                    prototype
                };
                if extra {
                    {
                        let mut j: i32 = 0;
                        while j < count(prototype) {
                            {
                                let field: *mut Json = at(prototype, j);
                                if !(strcmp((*field).key, c"id".as_ptr().cast_mut()) == 0)
                                    && !(strcmp((*field).key, c"ifcGuid".as_ptr().cast_mut()) == 0)
                                    && !(strcmp((*field).key, c"retainFraming".as_ptr().cast_mut())
                                        == 0)
                                {
                                    put(part, (*field).key, copy(field));
                                }
                            }
                            j += 1;
                        }
                    }
                    copy_finishes(p, prototype, part);
                    let layer: *mut i8 = object_layer(p, prototype, null_mut::<i8>());
                    if !layer.is_null() && (*layer as i32) != 0 {
                        set_object_layer(p, part, layer);
                    }
                } else {
                    resize_facet(
                        p,
                        part,
                        dist(
                            *(&raw mut pts as *mut V).offset(i as isize),
                            *(&raw mut pts as *mut V).offset((i + 1) as isize),
                        ),
                        true,
                    );
                }
                let def: *mut Json = get(part, c"curve".as_ptr().cast_mut());
                setnum(def, c"cx".as_ptr().cast_mut(), center.x);
                setnum(def, c"cy".as_ptr().cast_mut(), center.y);
                setnum(def, c"r".as_ptr().cast_mut(), radius);
                setnum(def, c"facet".as_ptr().cast_mut(), facet);
                setpt(
                    part,
                    if (*(&raw mut chain.reverse as *mut bool).offset(old as isize) as i32) != 0 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                    *(&raw mut pts as *mut V).offset(i as isize),
                );
                setpt(
                    part,
                    if (*(&raw mut chain.reverse as *mut bool).offset(old as isize) as i32) != 0 {
                        c"a".as_ptr().cast_mut()
                    } else {
                        c"b".as_ptr().cast_mut()
                    },
                    *(&raw mut pts as *mut V).offset((i + 1) as isize),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = n - 1;
        while i >= 0 {
            if !(*(&raw mut keep as *mut bool).offset(i as isize)) {
                erase(
                    p,
                    *(&raw mut chain.parts as *mut *mut Json).offset(i as isize),
                );
            }
            i -= 1;
        }
    }
    select_curve(
        *(&raw mut chain.parts as *mut *mut Json)
            .offset(*(&raw mut source as *mut i32).offset(0isize) as isize),
    );
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn wall_specification(w: *mut Json) -> bool {
    if w.is_null() {
        return false;
    }
    if !get(w, c"wallId".as_ptr().cast_mut()).is_null()
        && !get(w, c"s0".as_ptr().cast_mut()).is_null()
    {
        edit_region(w);
        return true;
    }
    if get(w, c"a".as_ptr().cast_mut()).is_null()
        || get(w, c"thickness".as_ptr().cast_mut()).is_null()
        || find_id(get(plan(), c"walls".as_ptr().cast_mut()), id(w)) != w
    {
        return false;
    }
    let types: *mut Json = get(plan(), c"wallTypes".as_ptr().cast_mut());
    let data: *mut Json = copy(w);
    let curve: *mut Json = get(w, c"curve".as_ptr().cast_mut());
    setnum(data, c"length".as_ptr().cast_mut(), length(vec(w)));
    setnum(
        data,
        c"angle".as_ptr().cast_mut(),
        fmod(
            2.0f64 * 3.141592653589793f64 - atan2(vec(w).y, vec(w).x),
            2.0f64 * 3.141592653589793f64,
        ),
    );
    setbool(
        data,
        c"split".as_ptr().cast_mut(),
        (get(w, c"pony".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
    );
    setbool(
        data,
        c"sloped".as_ptr().cast_mut(),
        (get(w, c"heightB".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
    );
    let height: f64 = num(w, c"height".as_ptr().cast_mut());
    if get(data, c"pony".as_ptr().cast_mut()).is_null() {
        put(
            data,
            c"pony".as_ptr().cast_mut(),
            pony_defaults(plan(), w, height, false),
        );
    }
    if get(data, c"heightB".as_ptr().cast_mut()).is_null() {
        setnum(data, c"heightB".as_ptr().cast_mut(), height);
    }
    if get(data, c"typeId".as_ptr().cast_mut()).is_null() {
        setstr(data, c"typeId".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
    }
    let mut f: [Setting; 46] = [Setting { page: wide_ptr!("General"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height at start"), type_: POSITIVE, initial: 96.0f64, min: 0.1f64, max: 10000.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"sloped".as_ptr().cast_mut(), label: wide_ptr!("Sloping top"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"heightB".as_ptr().cast_mut(), label: wide_ptr!("Height at end"), type_: DISTANCE, initial: 96.0f64, min: 0.0f64, max: 10000.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"thickness".as_ptr().cast_mut(), label: wide_ptr!("Thickness"), type_: POSITIVE, initial: 6.0f64, min: 0.01f64, max: 1000.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"noRoomDef".as_ptr().cast_mut(), label: wide_ptr!("No room definition"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"hatch".as_ptr().cast_mut(), label: wide_ptr!("Hatching"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"=None|diagonal=Diagonal|cross=Crosshatch|dense=Dense diagonal".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Wall type"), path: c"typeId".as_ptr().cast_mut(), label: wide_ptr!("Wall type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: types }, Setting { page: wide_ptr!("Wall type"), path: c"reverseLayers".as_ptr().cast_mut(), label: wide_ptr!("Reverse layers"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Wall type"), path: c"split".as_ptr().cast_mut(), label: wide_ptr!("Pony wall"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Wall type"), path: c"pony.lowerTypeId".as_ptr().cast_mut(), label: wide_ptr!("Lower wall type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: types }, Setting { page: wide_ptr!("Wall type"), path: c"pony.height".as_ptr().cast_mut(), label: wide_ptr!("Split above floor"), type_: POSITIVE, initial: 36.0f64, min: 1.0f64, max: 10000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Wall type"), path: c"pony.align".as_ptr().cast_mut(), label: wide_ptr!("Align faces"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"interior=Interior|exterior=Exterior|center=Center|main-inside=Main layer inside|main-outside=Main layer outside".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Wall type"), path: c"pony.cap".as_ptr().cast_mut(), label: wide_ptr!("Cap"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"bearing".as_ptr().cast_mut(), label: wide_ptr!("Bearing wall"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"retainFraming".as_ptr().cast_mut(), label: wide_ptr!("Retain wall framing"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"bearingFooting".as_ptr().cast_mut(), label: wide_ptr!("Bearing wall with footing"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"footing".as_ptr().cast_mut(), label: wide_ptr!("Footing below foundation wall"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"footingWidth".as_ptr().cast_mut(), label: wide_ptr!("Footing width"), type_: POSITIVE, initial: number(get(plan(), c"foundation".as_ptr().cast_mut()), c"footingWidth".as_ptr().cast_mut(), 16.0f64), min: 0.1f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"footingDepth".as_ptr().cast_mut(), label: wide_ptr!("Footing depth"), type_: POSITIVE, initial: number(get(plan(), c"foundation".as_ptr().cast_mut()), c"footingDepth".as_ptr().cast_mut(), 8.0f64), min: 0.1f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"footingAlign".as_ptr().cast_mut(), label: wide_ptr!("Footing alignment"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"=Offset|main=Main layer|outside=Outside face".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"footingOffset".as_ptr().cast_mut(), label: wide_ptr!("Offset toward interior"), type_: DISTANCE, initial: 0.0f64, min:   -1200i32  as f64 , max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"sillPlate".as_ptr().cast_mut(), label: wide_ptr!("Treated sill plate"), type_: CHECK_BOX, initial:  option(get(plan(), c"foundation".as_ptr().cast_mut()), c"sillPlate".as_ptr().cast_mut(), true) as i32 as f64 , ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"sillWidth".as_ptr().cast_mut(), label: wide_ptr!("Plate width"), type_: POSITIVE, initial: 5.5f64, min: 0.5f64, max: 48.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"sillHeight".as_ptr().cast_mut(), label: wide_ptr!("Plate thickness"), type_: DISTANCE, initial: 1.5f64, min: 0.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"sillCount".as_ptr().cast_mut(), label: wide_ptr!("Number of plates"), type_: REAL_VALUE, initial: 1.0f64, min: 1.0f64, max: 4.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.gable".as_ptr().cast_mut(), label: wide_ptr!("Full gable wall"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.dutch".as_ptr().cast_mut(), label: wide_ptr!("Dutch gable"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.shedHigh".as_ptr().cast_mut(), label: wide_ptr!("High shed wall"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.pitch".as_ptr().cast_mut(), label: wide_ptr!("Pitch"), type_: ROOF_PITCH, initial: number(settings(plan()), c"roofPitch".as_ptr().cast_mut(), 6.0f64), min: 0.0f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.overhang".as_ptr().cast_mut(), label: wide_ptr!("Overhang"), type_: DISTANCE, initial: number(settings(plan()), c"eaveOverhang".as_ptr().cast_mut(), 18.0f64), min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.upperPitch".as_ptr().cast_mut(), label: wide_ptr!("Upper pitch"), type_: ROOF_PITCH, initial: 0.0f64, min: 0.0f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.upperStart".as_ptr().cast_mut(), label: wide_ptr!("Upper pitch starts at"), type_: DISTANCE, initial: 120.0f64, min: 0.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.knee".as_ptr().cast_mut(), label: wide_ptr!("Knee wall"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.extendDown".as_ptr().cast_mut(), label: wide_ptr!("Extend slope downward"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.noFrieze".as_ptr().cast_mut(), label: wide_ptr!("Hide frieze board"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roof.bayRoof".as_ptr().cast_mut(), label: wide_ptr!("Bay window roof"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"=Follow bay walls|existing=Use existing roof|extend=Extend over bay|rect=Rectangular roof".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.style".as_ptr().cast_mut(), label: wide_ptr!("Return on gable wall"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|hip=Hip|gable=Gable|full=Full".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.length".as_ptr().cast_mut(), label: wide_ptr!("Length"), type_: POSITIVE, initial: 24.0f64, min: 6.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.extend".as_ptr().cast_mut(), label: wide_ptr!("Extra projection"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.sloping".as_ptr().cast_mut(), label: wide_ptr!("Sloping"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.gutters".as_ptr().cast_mut(), label: wide_ptr!("Include gutters"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.shadowBoards".as_ptr().cast_mut(), label: wide_ptr!("Shadow boards"), type_: CHECK_BOX, initial:  flag(settings(plan()), c"roofShadowBoards".as_ptr().cast_mut()) as i32 as f64 , ..zeroed() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.ridgeCaps".as_ptr().cast_mut(), label: wide_ptr!("Ridge caps"), type_: CHECK_BOX, initial:  option(settings(plan()), c"roofRidgeCaps".as_ptr().cast_mut(), true) as i32 as f64 , ..zeroed() }, Setting { page: wide_ptr!("Geometry"), path:  if ! curve .is_null() { c"curve.r".as_ptr().cast_mut() } else { c"length".as_ptr().cast_mut() } , label:  if ! curve .is_null() { wide_ptr!("Radius") } else { wide_ptr!("Length") } , type_: POSITIVE, initial: 0.0f64, min: 1.0f64, max: 1000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Geometry"), path:  if ! curve .is_null() { c"curve.facet".as_ptr().cast_mut() } else { c"angle".as_ptr().cast_mut() } , label:  if ! curve .is_null() { wide_ptr!("Facet angle (degrees)") } else { wide_ptr!("Angle (degrees)") } , type_:  if ! curve .is_null() { REAL_VALUE } else { DEGREES } , initial: 7.5f64, min:  if ! curve .is_null() { 0.5f64 } else { ( -360i32  as f64) } , max:  (if ! curve .is_null() { 180 } else { 360 }) as f64 , ..zeroed() }, Setting { page: wide_ptr!("Geometry"), path: c"lock".as_ptr().cast_mut(), label: wide_ptr!("Keep fixed"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"start=Start|center=Center|end=End".as_ptr().cast_mut(), ..zeroed() }];
    let mut ui: Inspector = Inspector {
        title: if !curve.is_null() {
            wide_ptr!("Curved Wall Specification")
        } else {
            wide_ptr!("Wall Specification")
        },
        target: data,
        fields: &raw mut f as *mut Setting,
        count: (((size_of::<[Setting; 46]>() / size_of::<Setting>()) as i32)
            - (if !curve.is_null() { 1 } else { 0 })),
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        let mut ok: bool = true;
        let roof: *mut Json = get(data, c"roof".as_ptr().cast_mut());
        if is(
            get(roof, c"roofReturn".as_ptr().cast_mut()),
            c"style".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) {
            unset(roof, c"roofReturn".as_ptr().cast_mut());
        }
        if (*text(roof, c"bayRoof".as_ptr().cast_mut())) == 0 {
            unset(roof, c"bayRoof".as_ptr().cast_mut());
        }
        if !curve.is_null() {
            select_curve(w);
        }
        let n: i32 = if !curve.is_null() {
            selection_count()
        } else {
            1
        };
        let new_type: bool = !is(
            data,
            c"typeId".as_ptr().cast_mut(),
            text(w, c"typeId".as_ptr().cast_mut()),
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < n {
                {
                    let part: *mut Json = if !curve.is_null() { selected_at(i) } else { w };
                    if new_type {
                        let type_: *mut Json =
                            find_id(types, text(data, c"typeId".as_ptr().cast_mut()));
                        if type_.is_null() || type_width(type_) <= 0.0f64 {
                            ok = false;
                            break 'cycle1;
                        }
                        setstr(part, c"typeId".as_ptr().cast_mut(), id(type_));
                        setnum(part, c"thickness".as_ptr().cast_mut(), type_width(type_));
                        unset(part, c"typeAuto".as_ptr().cast_mut());
                    } else if fabs(
                        num(data, c"thickness".as_ptr().cast_mut())
                            - num(part, c"thickness".as_ptr().cast_mut()),
                    ) > 1e-06f64
                    {
                        setnum(
                            part,
                            c"thickness".as_ptr().cast_mut(),
                            num(data, c"thickness".as_ptr().cast_mut()),
                        );
                        unset(part, c"typeAuto".as_ptr().cast_mut());
                    }
                    setnum(
                        part,
                        c"height".as_ptr().cast_mut(),
                        num(data, c"height".as_ptr().cast_mut()),
                    );
                    if flag(data, c"sloped".as_ptr().cast_mut()) {
                        setnum(
                            part,
                            c"heightB".as_ptr().cast_mut(),
                            num(data, c"heightB".as_ptr().cast_mut()),
                        );
                    } else {
                        unset(part, c"heightB".as_ptr().cast_mut());
                    }
                    if (flag(data, c"retainFraming".as_ptr().cast_mut()) as i32)
                        != (flag(part, c"retainFraming".as_ptr().cast_mut()) as i32)
                        && !retain_frame(
                            plan(),
                            FRAME_WALL,
                            part,
                            flag(data, c"retainFraming".as_ptr().cast_mut()),
                        )
                    {
                        ok = false;
                        break 'cycle1;
                    }
                    let mut keys: [*mut i8; 16] = [
                        c"bearing".as_ptr().cast_mut(),
                        c"hatch".as_ptr().cast_mut(),
                        c"noRoomDef".as_ptr().cast_mut(),
                        c"reverseLayers".as_ptr().cast_mut(),
                        c"roof".as_ptr().cast_mut(),
                        c"lock".as_ptr().cast_mut(),
                        c"bearingFooting".as_ptr().cast_mut(),
                        c"footing".as_ptr().cast_mut(),
                        c"footingWidth".as_ptr().cast_mut(),
                        c"footingDepth".as_ptr().cast_mut(),
                        c"footingAlign".as_ptr().cast_mut(),
                        c"footingOffset".as_ptr().cast_mut(),
                        c"sillPlate".as_ptr().cast_mut(),
                        c"sillWidth".as_ptr().cast_mut(),
                        c"sillHeight".as_ptr().cast_mut(),
                        c"sillCount".as_ptr().cast_mut(),
                    ];
                    {
                        let mut k: i32 = 0;
                        while (k < ((size_of::<[*mut i8; 16]>() / size_of::<*mut i8>()) as i32)) {
                            if !get(data, *(&raw mut keys as *mut *mut i8).offset(k as isize))
                                .is_null()
                            {
                                put(
                                    part,
                                    *(&raw mut keys as *mut *mut i8).offset(k as isize),
                                    copy(get(
                                        data,
                                        *(&raw mut keys as *mut *mut i8).offset(k as isize),
                                    )),
                                );
                            }
                            k += 1;
                        }
                    }
                    if (*text(part, c"hatch".as_ptr().cast_mut())) == 0 {
                        unset(part, c"hatch".as_ptr().cast_mut());
                    }
                    if flag(data, c"split".as_ptr().cast_mut()) {
                        let pony: *mut Json = copy(get(data, c"pony".as_ptr().cast_mut()));
                        if num(pony, c"height".as_ptr().cast_mut())
                            >= num(part, c"height".as_ptr().cast_mut())
                        {
                            ok = false;
                        }
                        put(part, c"pony".as_ptr().cast_mut(), pony);
                    } else {
                        unset(part, c"pony".as_ptr().cast_mut());
                    }
                }
                i += 1;
            }
        }
        if (ok as i32) != 0 && !curve.is_null() {
            let c: *mut Json = get(data, c"curve".as_ptr().cast_mut());
            let r: f64 = num(c, c"r".as_ptr().cast_mut());
            let facet: f64 = number(c, c"facet".as_ptr().cast_mut(), 7.5f64);
            if fabs(r - num(curve, c"r".as_ptr().cast_mut())) > 0.0001f64
                || fabs(facet - number(curve, c"facet".as_ptr().cast_mut(), 7.5f64)) > 0.0001f64
            {
                ok = revise_curve(w, r, facet);
            }
        } else if ok {
            let mut a: V = pt(w, c"a".as_ptr().cast_mut());
            let d: V = vec(w);
            let delta: V = rotate(
                v(num(data, c"length".as_ptr().cast_mut()), 0.0f64),
                -num(data, c"angle".as_ptr().cast_mut()),
            );
            let anchor: f64 = if (is(
                data,
                c"lock".as_ptr().cast_mut(),
                c"end".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1.0f64
            } else {
                (if (is(
                    data,
                    c"lock".as_ptr().cast_mut(),
                    c"center".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    0.5f64
                } else {
                    0.0f64
                })
            };
            a = add(a, mul(sub(d, delta), anchor));
            if dist(d, delta) > 1e-06f64 {
                ok = stretch_wall(
                    plan(),
                    w,
                    a,
                    add(a, delta),
                    true,
                    null_mut::<c_void>(),
                    null_mut::<c_void>(),
                );
            }
        }
        changed(ok);
    }
    drop(data);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TypeEditor {
    pub layout: DialogLayout,
    pub host: *mut c_void,
    pub list: *mut c_void,
    pub grid: *mut c_void,
    pub types: *mut Json,
    pub exterior: *mut Json,
    pub interior: *mut Json,
    pub usage: *mut Json,
    pub index: i32,
    pub layer: i32,
    pub filling: bool,
    pub headline_dirty: bool,
    pub original_width: [u16; 80],
}
static mut type_uses: [*mut i8; 5] = unsafe {
    [
        c"exterior".as_ptr().cast_mut(),
        c"interior".as_ptr().cast_mut(),
        c"foundation".as_ptr().cast_mut(),
        c"railing".as_ptr().cast_mut(),
        c"other".as_ptr().cast_mut(),
    ]
};
static mut use_labels: [*mut u16; 5] = unsafe {
    [
        wide_ptr!("Exterior wall"),
        wide_ptr!("Interior wall"),
        wide_ptr!("Foundation wall"),
        wide_ptr!("Railing"),
        wide_ptr!("Other"),
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct WallsRecord1521 {
    pub name: *mut i8,
    pub depth: f64,
}
static mut stud_sizes: [WallsRecord1521; 6] = unsafe {
    [
        WallsRecord1521 {
            name: c"2x3".as_ptr().cast_mut(),
            depth: 2.5f64,
        },
        WallsRecord1521 {
            name: c"2x4".as_ptr().cast_mut(),
            depth: 3.5f64,
        },
        WallsRecord1521 {
            name: c"2x6".as_ptr().cast_mut(),
            depth: 5.5f64,
        },
        WallsRecord1521 {
            name: c"2x8".as_ptr().cast_mut(),
            depth: 7.25f64,
        },
        WallsRecord1521 {
            name: c"2x10".as_ptr().cast_mut(),
            depth: 9.25f64,
        },
        WallsRecord1521 {
            name: c"2x12".as_ptr().cast_mut(),
            depth: 11.25f64,
        },
    ]
};
unsafe fn edited_type(d: *mut TypeEditor) -> *mut Json {
    return at((*d).types, (*d).index);
}

unsafe fn used_type(d: *mut TypeEditor, t: *mut Json) -> bool {
    let pony: *mut Json = get(settings(plan()), c"ponyDefaults".as_ptr().cast_mut());
    return t.is_null()
        || t == (*d).exterior
        || t == (*d).interior
        || num((*d).usage, id(t)) > 0.0f64
        || (is(pony, c"lowerTypeId".as_ptr().cast_mut(), id(t)) as i32) != 0
        || (is(pony, c"upperTypeId".as_ptr().cast_mut(), id(t)) as i32) != 0;
}

unsafe fn unused_count(d: *mut TypeEditor) -> i32 {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count((*d).types) {
            if !used_type(d, at((*d).types, i)) {
                n += 1;
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn type_text(h: *mut c_void, child: i32, value: *mut i8, capacity: i32) -> bool {
    let mut buf: [u16; 512] = [0; 512];
    let mut len: i32 = (GetDlgItemTextW(
        h,
        child,
        &raw mut buf as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
    ) as i32);
    while len != 0 && iswctype(*(&raw mut buf as *mut u16).offset((len - 1) as isize), 8u16) != 0 {
        (*(&raw mut buf as *mut u16).offset({
            let place = &raw mut len;
            *place -= 1;
            *place
        } as isize)) = 0u16;
    }
    let mut p: *mut u16 = &raw mut buf as *mut u16;
    while iswctype(*p, 8u16) != 0 {
        p = p.add(1);
    }
    return ((*p as i32) != 0
        && WideCharToMultiByte(
            65001u32,
            128u32,
            p,
            -1i32,
            value,
            capacity,
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) > 0);
}

unsafe fn type_title(types: *mut Json, t: *mut Json, name: *mut i8, duplicate: bool) {
    let mut root: [u16; 400] = [0; 400];
    let mut candidate: [u16; 430] = [0; 430];
    let mut test: [u16; 512] = [0; 512];
    wide(
        &raw mut root as *mut u16,
        (((size_of::<[u16; 400]>() / size_of::<u16>()) as i32) - 8),
        name,
    );
    if (*(&raw mut root as *mut u16)) == 0 {
        wcscpy(&raw mut root as *mut u16, wide_ptr!("New Wall Type"));
    }
    if duplicate {
        let mut suffix: *mut u16 = wcsrchr(&raw mut root as *mut u16, 40u16);
        if !suffix.is_null()
            && suffix > (&raw mut root as *mut u16)
            && (*(&raw mut root as *mut u16)
                .offset((wcslen(&raw mut root as *mut u16) - 1usize) as isize)
                as i32)
                == (41u16 as i32)
        {
            while suffix > (&raw mut root as *mut u16)
                && iswctype(*suffix.offset(-1i32 as isize), 8u16) != 0
            {
                suffix = suffix.sub(1);
            }
            if suffix > (&raw mut root as *mut u16) {
                (*suffix) = 0u16;
            }
        }
        wcscat(&raw mut root as *mut u16, wide_ptr!(" Copy"));
    }
    {
        let mut n: i32 = 1;
        'cycle2: loop {
            {
                if n == 1 {
                    wcscpy(&raw mut candidate as *mut u16, &raw mut root as *mut u16);
                } else {
                    swprintf(
                        &raw mut candidate as *mut u16,
                        (((size_of::<[u16; 430]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%ls %d"),
                        &raw mut root as *mut u16,
                        n,
                    );
                }
                let mut used: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(types) {
                        {
                            let other: *mut Json = at(types, i);
                            if other == t {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            wide(
                                &raw mut test as *mut u16,
                                ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                                text(other, c"name".as_ptr().cast_mut()),
                            );
                            if CompareStringOrdinal(
                                &raw mut candidate as *mut u16,
                                -1i32,
                                &raw mut test as *mut u16,
                                -1i32,
                                1,
                            ) == 2
                            {
                                used = true;
                                break 'cycle3;
                            }
                        }
                        i += 1;
                    }
                }
                if !used {
                    break 'cycle2;
                }
            }
            n += 1;
        }
    }
    let mut result: [i8; 1800] = [0; 1800];
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        &raw mut candidate as *mut u16,
        -1i32,
        &raw mut result as *mut i8,
        (size_of::<[i8; 1800]>() as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) != 0)
    {
        setstr(t, c"name".as_ptr().cast_mut(), &raw mut result as *mut i8);
    }
}

unsafe fn new_wall_definition(d: *mut TypeEditor, src: *mut Json) -> *mut Json {
    if count((*d).types) >= MAX_WALL_TYPES {
        return null_mut::<Json>();
    }
    let t: *mut Json = push(
        (*d).types,
        if !src.is_null() {
            copy(src)
        } else {
            node(OBJECT)
        },
    );
    assign_entity_id(t, c"wallTypes".as_ptr().cast_mut());
    type_title(
        (*d).types,
        t,
        if !src.is_null() {
            text(src, c"name".as_ptr().cast_mut())
        } else {
            c"New Wall Type".as_ptr().cast_mut()
        },
        (src != (null_mut::<c_void>() as *mut Json)),
    );
    if src.is_null() {
        setstr(
            t,
            c"use".as_ptr().cast_mut(),
            c"interior".as_ptr().cast_mut(),
        );
        setnum(t, c"main".as_ptr().cast_mut(), 1.0f64);
        let layers: *mut Json = put(t, c"layers".as_ptr().cast_mut(), node(ARRAY));
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    let l: *mut Json = push(layers, node(OBJECT));
                    let stud: bool = i == 1;
                    setstr(
                        l,
                        c"name".as_ptr().cast_mut(),
                        if (stud as i32) != 0 {
                            c"2x4 Studs".as_ptr().cast_mut()
                        } else {
                            c"Drywall".as_ptr().cast_mut()
                        },
                    );
                    setstr(
                        l,
                        c"role".as_ptr().cast_mut(),
                        if (stud as i32) != 0 {
                            c"framing".as_ptr().cast_mut()
                        } else {
                            c"standard".as_ptr().cast_mut()
                        },
                    );
                    setstr(
                        l,
                        c"material".as_ptr().cast_mut(),
                        if (stud as i32) != 0 {
                            c"lumber-spf".as_ptr().cast_mut()
                        } else {
                            c"drywall".as_ptr().cast_mut()
                        },
                    );
                    setnum(
                        l,
                        c"thickness".as_ptr().cast_mut(),
                        if (stud as i32) != 0 { 3.5f64 } else { 0.5f64 },
                    );
                    if stud {
                        setstr(l, c"stud".as_ptr().cast_mut(), c"2x4".as_ptr().cast_mut());
                        setnum(l, c"spacing".as_ptr().cast_mut(), 16.0f64);
                    }
                }
                i += 1;
            }
        }
    }
    return t;
}

unsafe fn invalid_type(d: *mut TypeEditor, child: i32, reason: *mut u16) -> bool {
    SetDlgItemTextW((*d).host, 31, reason);
    let control: *mut c_void = GetDlgItem((*d).host, child);
    SetFocus(control);
    SendMessageW(control, 177u32, 0u64, -1i32 as i64);
    return false;
}

unsafe fn read_type(d: *mut TypeEditor) -> bool {
    if !(*d).headline_dirty {
        return true;
    }
    let t: *mut Json = edited_type(d);
    let main0: *mut Json = at(
        get(t, c"layers".as_ptr().cast_mut()),
        num(t, c"main".as_ptr().cast_mut()) as i32,
    );
    if t.is_null() || main0.is_null() {
        return false;
    }
    let mut name: [i8; 1600] = [0; 1600];
    let mut measure: [i8; 512] = [0; 512];
    if !type_text(
        (*d).host,
        16,
        &raw mut name as *mut i8,
        (size_of::<[i8; 1600]>() as i32),
    ) {
        return invalid_type(d, 16, wide_ptr!("Enter a name for this wall type."));
    }
    let mut display: [u16; 256] = [0; 256];
    GetDlgItemTextW(
        (*d).host,
        18,
        &raw mut display as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    if wcscmp(
        &raw mut display as *mut u16,
        &raw mut (*d).original_width as *mut u16,
    ) != 0
    {
        let mut width: f64 = 0.0f64;
        if (!type_text(
            (*d).host,
            18,
            &raw mut measure as *mut i8,
            (size_of::<[i8; 512]>() as i32),
        ) || !read_field_number(
            &raw mut measure as *mut i8,
            POSITIVE,
            units(plan()),
            &raw mut width,
        ) || !(fpclassify(2, 1, -1i32, -2i32, 0, width as f64) <= 0)
            || width <= 0.0f64
            || width > 1200.0f64)
        {
            return invalid_type(
                d,
                18,
                wide_ptr!("Enter a total thickness between 1/16 inch and 100 feet."),
            );
        }
        let main_width: f64 =
            (num(main0, c"thickness".as_ptr().cast_mut()) + width) - type_width(t);
        if main_width < 0.0625f64 - 1e-07f64 {
            return invalid_type(
                d,
                18,
                wide_ptr!("This thickness leaves less than 1/16 inch for the main layer."),
            );
        }
        setnum(
            main0,
            c"thickness".as_ptr().cast_mut(),
            round(main_width * 10000.0f64) * 0.0001f64,
        );
    }
    if !is(t, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8) {
        type_title((*d).types, t, &raw mut name as *mut i8, false);
    }
    let use_: i32 = (SendMessageW(GetDlgItem((*d).host, 17), 327u32, 0u64, 0i64) as u32) as i32;
    if (use_ >= 0
        && use_ < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)
        && (!(strcmp(
            *(&raw mut type_uses as *mut *mut i8).offset(use_ as isize),
            c"other".as_ptr().cast_mut(),
        ) == 0)
            || !get(t, c"use".as_ptr().cast_mut()).is_null()))
    {
        setstr(
            t,
            c"use".as_ptr().cast_mut(),
            *(&raw mut type_uses as *mut *mut i8).offset(use_ as isize),
        );
    }
    (*d).headline_dirty = false;
    return true;
}

unsafe fn layer_buttons(d: *mut TypeEditor) {
    let t: *mut Json = edited_type(d);
    let layers: *mut Json = get(t, c"layers".as_ptr().cast_mut());
    let l: *mut Json = at(layers, (*d).layer);
    let k: i32 = (*d).layer;
    let n: i32 = count(layers);
    let h: *mut c_void = (*d).host;
    EnableWindow(
        GetDlgItem(h, 23),
        ((l != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(
        GetDlgItem(h, 24),
        (!l.is_null()
            && num(t, c"main".as_ptr().cast_mut()) != (k as f64)
            && num(l, c"thickness".as_ptr().cast_mut()) >= 0.0625f64) as i32,
    );
    EnableWindow(GetDlgItem(h, 25), (!l.is_null() && k > 0) as i32);
    EnableWindow(GetDlgItem(h, 26), ((!l.is_null() && k + 1 < n) as i32));
    EnableWindow(GetDlgItem(h, 27), ((!l.is_null() && n < 64) as i32));
    EnableWindow(GetDlgItem(h, 28), (!l.is_null() && n > 1) as i32);
    EnableWindow(GetDlgItem(h, 29), ((n < 64) as i32));
    InvalidateRect(GetDlgItem(h, 30), null_mut::<tagRECT>(), 0);
}

unsafe fn layer_role(l: *mut Json) -> *mut u16 {
    return if (is(l, c"role".as_ptr().cast_mut(), c"air".as_ptr().cast_mut()) as i32) != 0 {
        wide_ptr!("Air gap")
    } else {
        (if (is(
            l,
            c"role".as_ptr().cast_mut(),
            c"framing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            wide_ptr!("Framing")
        } else {
            (if (is(
                l,
                c"role".as_ptr().cast_mut(),
                c"cladding".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                wide_ptr!("Cladding")
            } else {
                wide_ptr!("Standard")
            })
        })
    };
}

unsafe fn fill_layers(d: *mut TypeEditor) {
    let t: *mut Json = edited_type(d);
    let layers: *mut Json = get(t, c"layers".as_ptr().cast_mut());
    let grid: *mut c_void = (*d).grid;
    SendMessageW(grid, 11u32, 0u64, 0i64);
    (SendMessageW(grid, (4096 + 9) as u32, 0u64, 0i64) as i32);
    {
        let mut i: i32 = 0;
        while i < count(layers) {
            {
                let l: *mut Json = at(layers, i);
                let main0: bool = num(t, c"main".as_ptr().cast_mut()) == (i as f64);
                let mut buf: [u16; 1024] = [0; 1024];
                let mut r: tagLVITEMW = tagLVITEMW {
                    mask: 1u32,
                    iItem: i,
                    pszText: if (main0 as i32) != 0 {
                        wide_ptr!("Yes")
                    } else {
                        wide_ptr!("")
                    },
                    ..zeroed()
                };
                (SendMessageW(grid, (4096 + 77) as u32, 0u64, &raw mut r as i64) as i32);
                wide(
                    &raw mut buf as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    text(l, c"name".as_ptr().cast_mut()),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut buf as *mut u16;
                    SendMessageW(
                        grid,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                let mut length0: [i8; 64] = [0; 64];
                plan_length(
                    &raw mut length0 as *mut i8,
                    num(l, c"thickness".as_ptr().cast_mut()),
                    plan(),
                );
                wide(
                    &raw mut buf as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    &raw mut length0 as *mut i8,
                );
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 2;
                    _macro_lvi.pszText = &raw mut buf as *mut u16;
                    SendMessageW(
                        grid,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                if !is(l, c"role".as_ptr().cast_mut(), c"air".as_ptr().cast_mut()) {
                    let material0: *mut Json =
                        material_def(app.lib, plan(), text(l, c"material".as_ptr().cast_mut()));
                    wide(
                        &raw mut buf as *mut u16,
                        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                        if !material0.is_null() {
                            text(material0, c"name".as_ptr().cast_mut())
                        } else {
                            text(l, c"material".as_ptr().cast_mut())
                        },
                    );
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.iSubItem = 3;
                        _macro_lvi.pszText = &raw mut buf as *mut u16;
                        SendMessageW(
                            grid,
                            (4096 + 116) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.iSubItem = 6;
                        _macro_lvi.pszText =
                            if (flag(l, c"insulation".as_ptr().cast_mut()) as i32) != 0 {
                                wide_ptr!("Yes")
                            } else {
                                wide_ptr!("No")
                            };
                        SendMessageW(
                            grid,
                            (4096 + 116) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                }
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 4;
                    _macro_lvi.pszText = layer_role(l);
                    SendMessageW(
                        grid,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                if is(
                    l,
                    c"role".as_ptr().cast_mut(),
                    c"framing".as_ptr().cast_mut(),
                ) {
                    let mut stud: [u16; 64] = [0; 64];
                    let mut space: [u16; 80] = [0; 80];
                    wide(
                        &raw mut stud as *mut u16,
                        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
                        text(l, c"stud".as_ptr().cast_mut()),
                    );
                    plan_length(
                        &raw mut length0 as *mut i8,
                        number(l, c"spacing".as_ptr().cast_mut(), 16.0f64),
                        plan(),
                    );
                    wide(
                        &raw mut space as *mut u16,
                        ((size_of::<[u16; 80]>() / size_of::<u16>()) as i32),
                        &raw mut length0 as *mut i8,
                    );
                    swprintf(
                        &raw mut buf as *mut u16,
                        (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%ls @ %ls"),
                        &raw mut stud as *mut u16,
                        &raw mut space as *mut u16,
                    );
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.iSubItem = 5;
                        _macro_lvi.pszText = &raw mut buf as *mut u16;
                        SendMessageW(
                            grid,
                            (4096 + 116) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                }
            }
            i += 1;
        }
    }
    (*d).layer = clamp((*d).layer as f64, 0.0f64, (count(layers) - 1) as f64) as i32;
    {
        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
        _macro_lvi.stateMask = (2 | 1) as u32;
        _macro_lvi.state = (2 | 1) as u32;
        SendMessageW(
            grid,
            (4096 + 43) as u32,
            (*d).layer as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    (SendMessageW(
        grid,
        (4096 + 19) as u32,
        (*d).layer as u64,
        (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    SendMessageW(grid, 11u32, 1u64, 0i64);
    InvalidateRect(grid, null_mut::<tagRECT>(), 1);
    layer_buttons(d);
}

unsafe fn show_type(d: *mut TypeEditor, reset_layer: bool) {
    (*d).filling = true;
    let h: *mut c_void = (*d).host;
    let top: i32 = (SendMessageW((*d).list, 398u32, 0u64, 0i64) as u32) as i32;
    let mut extent: i32 = 0;
    SendMessageW((*d).list, 11u32, 0u64, 0i64);
    ((SendMessageW((*d).list, 388u32, 0u64, 0i64) as u32) as i32);
    let dc: *mut c_void = GetDC((*d).list);
    let old: *mut c_void = SelectObject(
        dc,
        SendMessageW((*d).list, 49u32, 0u64, 0i64) as *mut c_void,
    );
    let mut name: [u16; 512] = [0; 512];
    let mut width: [u16; 80] = [0; 80];
    let mut buf: [u16; 768] = [0; 768];
    let mut length0: [i8; 64] = [0; 64];
    {
        let mut i: i32 = 0;
        while i < count((*d).types) {
            {
                let t: *mut Json = at((*d).types, i);
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    text(t, c"name".as_ptr().cast_mut()),
                );
                plan_length(&raw mut length0 as *mut i8, type_width(t), plan());
                wide(
                    &raw mut width as *mut u16,
                    ((size_of::<[u16; 80]>() / size_of::<u16>()) as i32),
                    &raw mut length0 as *mut i8,
                );
                swprintf(
                    &raw mut buf as *mut u16,
                    (((size_of::<[u16; 768]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%ls  %ls%ls%ls"),
                    &raw mut name as *mut u16,
                    &raw mut width as *mut u16,
                    if (*d).exterior == t {
                        wide_ptr!("  (ext.)")
                    } else {
                        wide_ptr!("")
                    },
                    if (*d).interior == t {
                        wide_ptr!("  (int.)")
                    } else {
                        wide_ptr!("")
                    },
                );
                let mut measure: tagSIZE = zeroed::<tagSIZE>();
                if GetTextExtentPoint32W(
                    dc,
                    &raw mut buf as *mut u16,
                    lstrlenW(&raw mut buf as *mut u16),
                    &raw mut measure,
                ) != 0
                    && measure.cx > extent
                {
                    extent = measure.cx;
                }
                ((SendMessageW((*d).list, 384u32, 0u64, (&raw mut buf as *mut u16) as i64) as u32)
                    as i32);
            }
            i += 1;
        }
    }
    SelectObject(dc, old);
    ReleaseDC((*d).list, dc);
    SendMessageW((*d).list, 404u32, (extent + 12) as u64, 0i64);
    ((SendMessageW(
        (*d).list,
        407u32,
        (clamp(top as f64, 0.0f64, (count((*d).types) - 1) as f64) as i32) as u64,
        0i64,
    ) as u32) as i32);
    ((SendMessageW((*d).list, 390u32, (*d).index as u64, 0i64) as u32) as i32);
    SendMessageW((*d).list, 11u32, 1u64, 0i64);
    InvalidateRect((*d).list, null_mut::<tagRECT>(), 1);
    let t: *mut Json = edited_type(d);
    wide(
        &raw mut name as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
        text(t, c"name".as_ptr().cast_mut()),
    );
    SetDlgItemTextW(h, 16, &raw mut name as *mut u16);
    let mut use_: i32 = 0;
    while (use_ < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32) - 1
        && !is(
            t,
            c"use".as_ptr().cast_mut(),
            *(&raw mut type_uses as *mut *mut i8).offset(use_ as isize),
        ))
    {
        use_ += 1;
    }
    ((SendMessageW(GetDlgItem(h, 17), 334u32, use_ as u64, 0i64) as u32) as i32);
    plan_length(&raw mut length0 as *mut i8, type_width(t), plan());
    wide(
        &raw mut (*d).original_width as *mut u16,
        ((size_of::<[u16; 80]>() / size_of::<u16>()) as i32),
        &raw mut length0 as *mut i8,
    );
    SetDlgItemTextW(h, 18, &raw mut (*d).original_width as *mut u16);
    let n: i32 = num((*d).usage, id(t)) as i32;
    swprintf(
        &raw mut buf as *mut u16,
        (((size_of::<[u16; 768]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Used by %d wall%ls in this plan."),
        n,
        if n == 1 {
            wide_ptr!("")
        } else {
            wide_ptr!("s")
        },
    );
    SetDlgItemTextW(h, 20, &raw mut buf as *mut u16);
    SetDlgItemTextW(
        h,
        21,
        if t == (*d).exterior {
            wide_ptr!("Exterior default")
        } else {
            wide_ptr!("Set as exterior default")
        },
    );
    SetDlgItemTextW(
        h,
        22,
        if t == (*d).interior {
            wide_ptr!("Interior default")
        } else {
            wide_ptr!("Set as interior default")
        },
    );
    EnableWindow(GetDlgItem(h, 21), (t != (*d).exterior) as i32);
    EnableWindow(GetDlgItem(h, 22), (t != (*d).interior) as i32);
    EnableWindow(
        GetDlgItem(h, 12),
        ((count((*d).types) < MAX_WALL_TYPES) as i32),
    );
    EnableWindow(
        GetDlgItem(h, 13),
        ((count((*d).types) < MAX_WALL_TYPES) as i32),
    );
    EnableWindow(
        GetDlgItem(h, 14),
        (count((*d).types) > 1 && !used_type(d, t)) as i32,
    );
    EnableWindow(GetDlgItem(h, 15), (unused_count(d) > 0) as i32);
    SetDlgItemTextW(
        h,
        31,
        wide_ptr!(
            "Changing the total thickness adjusts the main layer. Double-click a layer to edit it."
        ),
    );
    if reset_layer {
        (*d).layer = num(t, c"main".as_ptr().cast_mut()) as i32;
    }
    fill_layers(d);
    (*d).headline_dirty = false;
    (*d).filling = false;
}

unsafe fn nearest_stud(depth: f64) -> i32 {
    let mut near0: i32 = 0;
    {
        let mut i: i32 = 1;
        while (i < ((size_of::<[WallsRecord1521; 6]>() / size_of::<WallsRecord1521>()) as i32)) {
            if (fabs(
                (*(&raw mut stud_sizes as *mut WallsRecord1521).offset(i as isize)).depth - depth,
            ) < fabs(
                (*(&raw mut stud_sizes as *mut WallsRecord1521).offset(near0 as isize)).depth
                    - depth,
            )) {
                near0 = i;
            }
            i += 1;
        }
    }
    return near0;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct LayerEdit {
    pub initial: *mut Json,
    pub previous: [i8; 128],
}
unsafe extern "C" fn layer_controls(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let edit: *mut LayerEdit = context as *mut LayerEdit;
    let base: *mut Json = (*edit).initial;
    let role: *mut i8 = text(
        if !get(changes, c"role".as_ptr().cast_mut()).is_null() {
            changes
        } else {
            base
        },
        c"role".as_ptr().cast_mut(),
    );
    let framed: bool = strcmp(role, c"framing".as_ptr().cast_mut()) == 0;
    let air: bool = strcmp(role, c"air".as_ptr().cast_mut()) == 0;
    enable_inspector_field(h, c"material".as_ptr().cast_mut(), !air);
    enable_inspector_field(h, c"insulation".as_ptr().cast_mut(), !air);
    enable_inspector_field(h, c"stud".as_ptr().cast_mut(), framed);
    enable_inspector_field(h, c"spacing".as_ptr().cast_mut(), framed);
    if !framed {
        return;
    }
    let next: *mut i8 = text(changes, c"stud".as_ptr().cast_mut());
    if (*next) == 0 || strcmp(next, &raw mut (*edit).previous as *mut i8) == 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while (i
            < ((size_of::<[WallsRecord1521; 6]>() / size_of::<WallsRecord1521>()) as i32))
        {
            if strcmp(
                next,
                (*(&raw mut stud_sizes as *mut WallsRecord1521).offset(i as isize)).name,
            ) == 0
            {
                setnum(
                    changes,
                    c"thickness".as_ptr().cast_mut(),
                    (*(&raw mut stud_sizes as *mut WallsRecord1521).offset(i as isize)).depth,
                );
                refresh_inspector_field(h, c"thickness".as_ptr().cast_mut());
                let name: *mut i8 = text(
                    if !get(changes, c"name".as_ptr().cast_mut()).is_null() {
                        changes
                    } else {
                        base
                    },
                    c"name".as_ptr().cast_mut(),
                );
                let n: usize = strlen(&raw mut (*edit).previous as *mut i8);
                if n != 0 && strncmp(name, &raw mut (*edit).previous as *mut i8, n) == 0 {
                    let mut buf: [i8; 4096] = [0; 4096];
                    snprintf(
                        &raw mut buf as *mut i8,
                        size_of::<[i8; 4096]>(),
                        c"%s%s".as_ptr().cast_mut(),
                        next,
                        name.offset(n as isize),
                    );
                    setstr(
                        changes,
                        c"name".as_ptr().cast_mut(),
                        &raw mut buf as *mut i8,
                    );
                    refresh_inspector_field(h, c"name".as_ptr().cast_mut());
                }
                snprintf(
                    &raw mut (*edit).previous as *mut i8,
                    size_of::<[i8; 128]>(),
                    c"%s".as_ptr().cast_mut(),
                    next,
                );
                break 'cycle1;
            }
            i += 1;
        }
    }
}

unsafe fn edit_type_layer(d: *mut TypeEditor, add_layer: bool) {
    let t: *mut Json = edited_type(d);
    let layers: *mut Json = get(t, c"layers".as_ptr().cast_mut());
    let old: *mut Json = (if (add_layer as i32) != 0 {
        null_mut::<Json>()
    } else {
        at(layers, (*d).layer)
    });
    if (if (add_layer as i32) != 0 {
        ((count(layers) >= 64) as i32)
    } else {
        (old.is_null() as i32)
    }) != 0
    {
        return;
    }
    let mut l: *mut Json = if !old.is_null() {
        copy(old)
    } else {
        node(OBJECT)
    };
    if old.is_null() {
        setstr(
            l,
            c"name".as_ptr().cast_mut(),
            c"New Layer".as_ptr().cast_mut(),
        );
        setstr(
            l,
            c"role".as_ptr().cast_mut(),
            c"standard".as_ptr().cast_mut(),
        );
        setnum(l, c"thickness".as_ptr().cast_mut(), 0.5f64);
        setstr(
            l,
            c"material".as_ptr().cast_mut(),
            c"drywall".as_ptr().cast_mut(),
        );
    }
    let mats: *mut Json = material_list();
    if find_id(mats, c"default".as_ptr().cast_mut()).is_null() {
        setstr(
            list_row(
                mats,
                c"Default".as_ptr().cast_mut(),
                c"".as_ptr().cast_mut(),
            ),
            c"id".as_ptr().cast_mut(),
            c"default".as_ptr().cast_mut(),
        );
    }
    let main_layer: bool =
        !old.is_null() && num(t, c"main".as_ptr().cast_mut()) == ((*d).layer as f64);
    let mut edit: LayerEdit = LayerEdit {
        initial: l,
        ..zeroed()
    };
    snprintf(
        &raw mut edit.previous as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s".as_ptr().cast_mut(),
        text(l, c"stud".as_ptr().cast_mut()),
    );
    let mut fields: [Setting; 7] = [
        Setting {
            page: wide_ptr!("Layer"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: if (main_layer as i32) != 0 {
                POSITIVE
            } else {
                DISTANCE
            },
            initial: 0.5f64,
            min: if (main_layer as i32) != 0 {
                0.0625f64
            } else {
                0.0f64
            },
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"role".as_ptr().cast_mut(),
            label: wide_ptr!("Role"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"standard=Standard|framing=Framing|cladding=Cladding|air=Air gap"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: mats,
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"stud".as_ptr().cast_mut(),
            label: wide_ptr!("Stud size"),
            type_: CHOICE,
            initial: nearest_stud(num(l, c"thickness".as_ptr().cast_mut())) as f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"spacing".as_ptr().cast_mut(),
            label: wide_ptr!("Stud spacing"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 1.0f64,
            max: 240.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"insulation".as_ptr().cast_mut(),
            label: wide_ptr!("Insulated"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Wall Layer"),
        target: l,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32),
        owner: (*d).host,
        context: &raw mut edit as *mut c_void,
        on_edit: layer_controls as *mut c_void,
        ..zeroed()
    };
    'cycle1: while inspect_settings(&raw mut ui) {
        let name: *mut i8 = text(l, c"name".as_ptr().cast_mut());
        let total: f64 = (type_width(t) - num(old, c"thickness".as_ptr().cast_mut()))
            + num(l, c"thickness".as_ptr().cast_mut());
        if ((*name.offset(strspn(name, c" \t\r\n".as_ptr().cast_mut()) as isize)) == 0
            || total < 0.0625f64
            || total > 1200.0f64)
        {
            native_prompt((*d).host, wide_ptr!("Enter a layer name and keep the total thickness between 1/16 inch and 100 feet."), wide_ptr!("Wall Layer"),  (0 | 48) as u32 );
            {
                continue 'cycle1;
            }
        }
        if is(
            l,
            c"role".as_ptr().cast_mut(),
            c"framing".as_ptr().cast_mut(),
        ) {
            if (*text(l, c"stud".as_ptr().cast_mut())) == 0 {
                setstr(
                    l,
                    c"stud".as_ptr().cast_mut(),
                    (*(&raw mut stud_sizes as *mut WallsRecord1521).offset(nearest_stud(num(
                        l,
                        c"thickness".as_ptr().cast_mut(),
                    ))
                        as isize))
                    .name,
                );
            }
            if num(l, c"spacing".as_ptr().cast_mut()) <= 0.0f64 {
                setnum(l, c"spacing".as_ptr().cast_mut(), 16.0f64);
            }
        } else {
            unset(l, c"stud".as_ptr().cast_mut());
            unset(l, c"spacing".as_ptr().cast_mut());
        }
        if !flag(l, c"insulation".as_ptr().cast_mut())
            || (is(l, c"role".as_ptr().cast_mut(), c"air".as_ptr().cast_mut()) as i32) != 0
        {
            unset(l, c"insulation".as_ptr().cast_mut());
        }
        if !old.is_null() {
            (*(*layers).child.offset((*d).layer as isize)) = l;
            drop(old);
        } else {
            (*d).layer = count(layers);
            push(layers, l);
        }
        l = null_mut::<Json>();
        break 'cycle1;
    }
    drop(mats);
    drop(l);
}

unsafe fn layer_action(d: *mut TypeEditor, cmd: i32) {
    let t: *mut Json = edited_type(d);
    let layers: *mut Json = get(t, c"layers".as_ptr().cast_mut());
    let k: i32 = (*d).layer;
    let mut main0: i32 = num(t, c"main".as_ptr().cast_mut()) as i32;
    let n: i32 = count(layers);
    let l: *mut Json = at(layers, k);
    if cmd == 23 || cmd == 29 {
        edit_type_layer(d, cmd == 29);
        return;
    }
    if l.is_null() {
        return;
    }
    if cmd == 24 && num(l, c"thickness".as_ptr().cast_mut()) >= 0.0625f64 {
        main0 = k;
    } else if cmd == 25 || cmd == 26 {
        let to: i32 = k + (if cmd == 25 { (-1i32) } else { 1 });
        if to < 0 || to >= n {
            return;
        }
        (*(*layers).child.offset(k as isize)) = at(layers, to);
        (*(*layers).child.offset(to as isize)) = l;
        if main0 == k {
            main0 = to;
        } else if main0 == to {
            main0 = k;
        }
        (*d).layer = to;
    } else if cmd == 27 && n < 64 {
        if type_width(t) + num(l, c"thickness".as_ptr().cast_mut()) > 1200.0f64 {
            native_prompt(
                (*d).host,
                wide_ptr!("Copying this layer would make the wall thicker than 100 feet."),
                wide_ptr!("Wall Types"),
                (0 | 48) as u32,
            );
            return;
        }
        let clone: *mut Json = push(layers, copy(l));
        if k + 1 < n {
            memmove(
                (*layers).child.offset(k as isize).offset(2isize) as *mut c_void,
                (*layers).child.offset(k as isize).offset(1isize) as *mut c_void,
                (((n - k - 1) as usize) * size_of::<*mut Json>()),
            );
        }
        (*(*layers).child.offset((k + 1) as isize)) = clone;
        if main0 > k {
            main0 += 1;
        }
        (*d).layer = k + 1;
    } else if cmd == 28 && n > 1 {
        if main0 == k {
            let mut best: f64 = -1i32 as f64;
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(layers) {
                    {
                        let other: *mut Json = at(layers, i);
                        if i == k || num(other, c"thickness".as_ptr().cast_mut()) < 0.0625f64 {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        let score: f64 = ((if (is(
                            other,
                            c"role".as_ptr().cast_mut(),
                            c"framing".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            1000
                        } else {
                            0
                        }) as f64)
                            + num(other, c"thickness".as_ptr().cast_mut());
                        if score > best {
                            best = score;
                            main0 = i;
                        }
                    }
                    i += 1;
                }
            }
            if best < 0.0f64 {
                native_prompt(
                    (*d).host,
                    wide_ptr!("Keep one main layer at least 1/16 inch thick."),
                    wide_ptr!("Wall Types"),
                    (0 | 48) as u32,
                );
                return;
            }
        }
        remove_at(layers, k);
        if main0 > k {
            main0 -= 1;
        }
    }
    setnum(t, c"main".as_ptr().cast_mut(), main0 as f64);
}

unsafe fn type_segment(dc: *mut c_void, x0: i32, y0: i32, x1: i32, y1: i32) {
    MoveToEx(dc, x0, y0, null_mut::<tagPOINT>());
    LineTo(dc, x1, y1);
}

unsafe fn preview_layer(dc: *mut c_void, mut r: tagRECT, l: *mut Json, scale: f64) {
    if r.bottom <= r.top {
        return;
    }
    let mat: *mut i8 = text(l, c"material".as_ptr().cast_mut());
    let air: bool = is(l, c"role".as_ptr().cast_mut(), c"air".as_ptr().cast_mut());
    let c: u32 = plan_color(app.lib, plan(), mat, 14868438u32);
    let fill: u32 = (if (air as i32) != 0 {
        ui_palette.field
    } else {
        ((((((c >> 16) as u8) as i32) | ((((((c >> 8) & 255u32) as u8) as u16) as i32) << 8))
            as u32)
            | ((((c & 255u32) as u8) as u32) << 16))
    });
    theme_fill(dc, &raw mut r, fill);
    let hatch: f64 = wall_layer_hatch(mat);
    if !air && hatch != 0.0 {
        let save: i32 = SaveDC(dc);
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        SetDCPenColor(
            dc,
            blend_color(
                fill,
                ((((60u8 as i32) | (((50u8 as u16) as i32) << 8)) as u32) | ((40u8 as u32) << 16)),
                0.55f64,
            ),
        );
        let step: i32 = fmax(4.0f64, round(fabs(hatch) * scale)) as i32;
        let dy: i32 = r.bottom - r.top;
        {
            let mut x: i32 = r.left - dy;
            while x < r.right {
                {
                    if hatch > 0.0f64 {
                        type_segment(dc, x, r.bottom, x + dy, r.top);
                    }
                    if hatch < 0.0f64 || hatch == 3.0f64 {
                        type_segment(dc, x, r.top, x + dy, r.bottom);
                    }
                }
                x += step;
            }
        }
        RestoreDC(dc, save);
    }
    if !is(
        l,
        c"role".as_ptr().cast_mut(),
        c"framing".as_ptr().cast_mut(),
    ) {
        return;
    }
    let stud: i32 = fmax(2.0f64, round(1.5f64 * scale)) as i32;
    let space: f64 = clamp(
        number(l, c"spacing".as_ptr().cast_mut(), 16.0f64) * scale,
        (stud + 2) as f64,
        100000.0f64,
    );
    {
        let mut a: f64 = (r.left as f64) + space * 0.5f64;
        'cycle2: while (a < ((r.right - stud) as f64)) {
            {
                let x: i32 = round(a) as i32;
                SetDCPenColor(
                    dc,
                    ((((109u8 as i32) | (((98u8 as u16) as i32) << 8)) as u32)
                        | ((82u8 as u32) << 16)),
                );
                SetDCBrushColor(
                    dc,
                    ((((221u8 as i32) | (((197u8 as u16) as i32) << 8)) as u32)
                        | ((153u8 as u32) << 16)),
                );
                Rectangle(dc, x, r.top, x + stud, r.bottom);
                type_segment(dc, x, r.top, x + stud, r.bottom - 1);
                type_segment(dc, x, r.bottom - 1, x + stud, r.top);
                if !flag(l, c"insulation".as_ptr().cast_mut()) {
                    {
                        a += space;
                        continue 'cycle2;
                    }
                }
                let left: f64 = (x + stud + 2) as f64;
                let right: f64 = fmin((a + space) - 2.0f64, (r.right as f64) - 2.0f64);
                let b: f64 = fmin(
                    (right - left) * 0.3f64,
                    ((r.bottom - r.top) as f64) * 0.5f64 - 1.5f64,
                );
                let mid: f64 = ((r.top + r.bottom) as f64) * 0.5f64;
                if b < 1.5f64 {
                    {
                        a += space;
                        continue 'cycle2;
                    }
                }
                SetDCPenColor(
                    dc,
                    ((((201u8 as i32) | (((116u8 as u16) as i32) << 8)) as u32)
                        | ((106u8 as u32) << 16)),
                );
                MoveToEx(
                    dc,
                    round(left + b) as i32,
                    round(mid + b) as i32,
                    null_mut::<tagPOINT>(),
                );
                {
                    let mut t: f64 = 0.25f64;
                    while t * b * 0.18f64 <= right - left - 2.0f64 * b {
                        LineTo(
                            dc,
                            round(left + b * ((1.0f64 + 0.18f64 * t) - sin(t))) as i32,
                            round(mid + b * cos(t)) as i32,
                        );
                        t += 0.25f64;
                    }
                }
            }
            a += space;
        }
    }
}

unsafe fn preview_bounds(d: *mut TypeEditor, mut r: tagRECT, scale: *mut f64) -> tagRECT {
    let total: f64 = type_width(edited_type(d));
    let mut pad: tagRECT = tagRECT {
        left: 4,
        top: 13,
        right: 72,
        bottom: 13,
    };
    MapDialogRect((*d).host, &raw mut pad);
    r.left += pad.left;
    r.right -= pad.right;
    r.top += pad.top;
    r.bottom -= pad.bottom;
    (*scale) = (if (total > 0.0f64 && fpclassify(2, 1, -1i32, -2i32, 0, total as f64) <= 0) {
        clamp(
            ((r.bottom - r.top) as f64) / total,
            0.0f64,
            (pad.top as f64) * 0.7f64,
        )
    } else {
        0.0f64
    });
    r.bottom = r.top
        + (if (*scale) > 0.0f64 {
            (round((*scale) * total) as i32)
        } else {
            0
        });
    return r;
}

unsafe fn draw_type_preview(d: *mut TypeEditor, item: *mut tagDRAWITEMSTRUCT) {
    let dc: *mut c_void = (*item).hDC;
    let mut area: tagRECT = (*item).rcItem;
    theme_fill(dc, &raw mut area, ui_palette.raised);
    let mut scale: f64 = 0.0;
    let r: tagRECT = preview_bounds(d, area, &raw mut scale);
    if scale <= 0.0f64 || r.right <= r.left {
        return;
    }
    let save: i32 = SaveDC(dc);
    SelectObject(dc, GetStockObject(19));
    SelectObject(dc, GetStockObject(18));
    SelectObject(
        dc,
        SendMessageW((*d).list, 49u32, 0u64, 0i64) as *mut c_void,
    );
    SetBkMode(dc, 1);
    SetTextColor(dc, ui_palette.text);
    let mut top: tagRECT = tagRECT {
        left: r.left,
        top: area.top,
        right: r.right,
        bottom: r.top,
    };
    let mut bottom: tagRECT = tagRECT {
        left: r.left,
        top: r.bottom,
        right: r.right,
        bottom: area.bottom,
    };
    DrawTextW(
        dc,
        wide_ptr!("EXTERIOR"),
        -1i32,
        &raw mut top,
        ((0 | 4) | 32) as u32,
    );
    DrawTextW(
        dc,
        wide_ptr!("INTERIOR"),
        -1i32,
        &raw mut bottom,
        ((0 | 0) | 32) as u32,
    );
    let mut y: f64 = r.top as f64;
    let t: *mut Json = edited_type(d);
    let layers: *mut Json = get(t, c"layers".as_ptr().cast_mut());
    let mut selected0: tagRECT = zeroed::<tagRECT>();
    {
        let mut i: i32 = 0;
        while i < count(layers) {
            {
                let l: *mut Json = at(layers, i);
                let mut strip: tagRECT = tagRECT {
                    left: r.left,
                    top: round(y) as i32,
                    right: r.right,
                    bottom: 0,
                };
                y += num(l, c"thickness".as_ptr().cast_mut()) * scale;
                strip.bottom = round(y) as i32;
                preview_layer(dc, strip, l, scale);
                if i == (*d).layer {
                    selected0 = strip;
                }
                SetDCBrushColor(
                    dc,
                    ((((74u8 as i32) | (((71u8 as u16) as i32) << 8)) as u32)
                        | ((64u8 as u32) << 16)),
                );
                FrameRect(dc, &raw mut strip, GetStockObject(18));
                if (i as f64) == num(t, c"main".as_ptr().cast_mut()) {
                    InflateRect(&raw mut strip, -1i32, -1i32);
                    if strip.bottom > strip.top {
                        FrameRect(dc, &raw mut strip, GetStockObject(18));
                    }
                }
            }
            i += 1;
        }
    }
    SetDCBrushColor(dc, ui_palette.accent);
    if selected0.bottom > selected0.top {
        FrameRect(dc, &raw mut selected0, GetStockObject(18));
        selected0.left -= 4;
        selected0.right = selected0.left + 4;
        FillRect(dc, &raw mut selected0, GetStockObject(18));
    }
    SetDCPenColor(dc, ui_palette.accent);
    let x: i32 = r.right + 18;
    type_segment(dc, x, r.top, x, r.bottom);
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let end: i32 = if i != 0 { r.top } else { r.bottom };
                type_segment(dc, r.right + 4, end, x + 6, end);
                type_segment(dc, x - 4, end + 4, x + 4, end - 4);
            }
            i += 1;
        }
    }
    let mut label: tagRECT = tagRECT {
        left: x + 10,
        top: r.top - 16,
        right: area.right - 2,
        bottom: r.bottom + 16,
    };
    SetTextColor(dc, ui_palette.accent);
    DrawTextW(
        dc,
        &raw mut (*d).original_width as *mut u16,
        -1i32,
        &raw mut label,
        (((0 | 4) | 32) | 32768) as u32,
    );
    RestoreDC(dc, save);
}

unsafe extern "C" fn preview_click(
    child: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    ref_: u64,
    data: u64,
) -> i64 {
    ref_;
    if msg == 513u32 || msg == 515u32 {
        let d: *mut TypeEditor = data as *mut TypeEditor;
        let mut r: tagRECT = zeroed::<tagRECT>();
        GetClientRect(child, &raw mut r);
        let mut scale: f64 = 0.0;
        r = preview_bounds(d, r, &raw mut scale);
        let p: tagPOINT = tagPOINT {
            x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        if scale > 0.0f64 && PtInRect(&raw mut r, p) != 0 {
            let mut y: f64 = (((p.y - r.top) as f64) + 0.5f64) / scale;
            let layers: *mut Json = get(edited_type(d), c"layers".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(layers) {
                    {
                        y -= num(at(layers, i), c"thickness".as_ptr().cast_mut());
                        if y >= 0.0f64 {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        {
                            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                            _macro_lvi.stateMask = (2 | 1) as u32;
                            _macro_lvi.state = (2 | 1) as u32;
                            SendMessageW(
                                (*d).grid,
                                (4096 + 43) as u32,
                                i as u64,
                                &raw mut _macro_lvi as i64,
                            );
                        }
                        (SendMessageW(
                            (*d).grid,
                            (4096 + 19) as u32,
                            i as u64,
                            (((((((0u64 & 65535u64) as u16) as u32)
                                | ((((0u64 & 65535u64) as u16) as u32) << 16))
                                as i32) as u32) as i64),
                        ) as i32);
                        SetFocus((*d).grid);
                        if msg == 515u32 {
                            SendMessageW((*d).host, 273u32, 23u64, 0i64);
                        }
                        return 0i64;
                    }
                    i += 1;
                }
            }
        }
    }
    return DefSubclassProc(child, msg, wp, lp);
}

unsafe fn delete_wall_types(d: *mut TypeEditor, bulk: bool) {
    let t: *mut Json = edited_type(d);
    let remove: i32 = if (bulk as i32) != 0 {
        unused_count(d)
    } else {
        (!used_type(d, t) as i32)
    };
    if remove < 1 || remove >= count((*d).types) {
        return;
    }
    let mut prompt: [u16; 2048] = [0; 2048];
    let mut name: [u16; 512] = [0; 512];
    if bulk {
        swprintf(
            &raw mut prompt as *mut u16,
            (((size_of::<[u16; 2048]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Delete %d unused wall type%ls?"),
            remove,
            if remove == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < count((*d).types) {
                {
                    let o: *mut Json = at((*d).types, i);
                    if used_type(d, o) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    wide(
                        &raw mut name as *mut u16,
                        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                        text(o, c"name".as_ptr().cast_mut()),
                    );
                    if (wcslen(&raw mut prompt as *mut u16)
                        + wcslen(&raw mut name as *mut u16)
                        + 16usize
                        >= (((size_of::<[u16; 2048]>() / size_of::<u16>()) as i32) as usize)
                        || i > 36)
                    {
                        wcscat(&raw mut prompt as *mut u16, wide_ptr!("\n..."));
                        break 'cycle1;
                    }
                    wcscat(&raw mut prompt as *mut u16, wide_ptr!("\n"));
                    wcscat(&raw mut prompt as *mut u16, &raw mut name as *mut u16);
                }
                i += 1;
            }
        }
    } else {
        wide(
            &raw mut name as *mut u16,
            ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
            text(t, c"name".as_ptr().cast_mut()),
        );
        swprintf(
            &raw mut prompt as *mut u16,
            (((size_of::<[u16; 2048]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Delete the wall type \"%ls\"?"),
            &raw mut name as *mut u16,
        );
    }
    if native_prompt(
        (*d).host,
        &raw mut prompt as *mut u16,
        wide_ptr!("Delete"),
        ((4 | 32) | 256) as u32,
    ) != 6
    {
        return;
    }
    let mut next: i32 = (*d).index;
    {
        let mut i: i32 = count((*d).types) - 1;
        'cycle2: while i >= 0 {
            {
                let o: *mut Json = at((*d).types, i);
                if (if (bulk as i32) != 0 {
                    (used_type(d, o) as i32)
                } else {
                    ((i != (*d).index) as i32)
                }) != 0
                {
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                if i == next {
                    next = 0;
                } else if i < next {
                    next -= 1;
                }
                remove_at((*d).types, i);
            }
            i -= 1;
        }
    }
    (*d).index = next;
}

unsafe fn type_command(d: *mut TypeEditor, cmd: i32) {
    if cmd == 2 {
        EndDialog((*d).host, 2i64);
        return;
    }
    let sel: i32 = (SendMessageW((*d).list, 392u32, 0u64, 0i64) as u32) as i32;
    if !read_type(d) {
        ((SendMessageW((*d).list, 390u32, (*d).index as u64, 0i64) as u32) as i32);
        return;
    }
    if cmd == 1 {
        EndDialog((*d).host, 1i64);
        return;
    }
    let t: *mut Json = edited_type(d);
    if cmd == 11 && !at((*d).types, sel).is_null() {
        (*d).index = sel;
    } else if cmd == 12 || cmd == 13 {
        if !new_wall_definition(d, if cmd == 13 { t } else { null_mut::<Json>() }).is_null() {
            (*d).index = count((*d).types) - 1;
        }
    } else if cmd == 14 || cmd == 15 {
        delete_wall_types(d, cmd == 15);
    } else if cmd == 21 {
        (*d).exterior = t;
    } else if cmd == 22 {
        (*d).interior = t;
    } else if cmd >= 23 && cmd <= 29 {
        layer_action(d, cmd);
    }
    show_type(d, cmd >= 11 && cmd <= 15);
    if cmd == 12 || cmd == 13 {
        SetFocus(GetDlgItem((*d).host, 16));
        SendDlgItemMessageW((*d).host, 16, 177u32, 0u64, -1i32 as i64);
    }
}

unsafe fn type_columns(grid: *mut c_void) {
    let mut titles: [*mut u16; 7] = [
        wide_ptr!("Main"),
        wide_ptr!("Layer"),
        wide_ptr!("Thickness"),
        wide_ptr!("Material"),
        wide_ptr!("Role"),
        wide_ptr!("Studs"),
        wide_ptr!("Insulated"),
    ];
    let mut widths: [i32; 7] = [7, 21, 13, 20, 12, 16, 11];
    fit_report_columns(
        grid,
        &raw mut titles as *mut *mut u16,
        &raw mut widths as *mut i32,
        ((size_of::<[i32; 7]>() / size_of::<i32>()) as i32),
    );
}

unsafe extern "C" fn types_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut TypeEditor = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut TypeEditor);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 17] = unsafe {
            [
                DialogAnchor {
                    id: 11,
                    flags: GROW_Y,
                },
                DialogAnchor {
                    id: 12,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 13,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 14,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 15,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 23,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 24,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 25,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 26,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 27,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 28,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 29,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 30,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 31,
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
            ]
        };
        d = lp as *mut TypeEditor;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).host = h;
        (*d).list = GetDlgItem(h, 11);
        (*d).grid = GetDlgItem(h, 10);
        (*d).filling = true;
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 17]>() / size_of::<DialogAnchor>()) as i32),
        );
        SetWindowSubclass(
            GetDlgItem(h, 30),
            preview_click as *mut c_void,
            1u64,
            d as u64,
        );
        SendDlgItemMessageW(h, 16, 197u32, 380u64, 0i64);
        SendDlgItemMessageW(h, 18, 197u32, 100u64, 0i64);
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 5]>() / size_of::<*mut u16>()) as i32)) {
                ((SendMessageW(
                    GetDlgItem(h, 17),
                    323u32,
                    0u64,
                    *(&raw mut use_labels as *mut *mut u16).offset(i as isize) as i64,
                ) as u32) as i32);
                i += 1;
            }
        }
        (SendMessageW(
            (*d).grid,
            (4096 + 54) as u32,
            0u64,
            ((32 | 65536) | 1) as i64,
        ) as u32);
        type_columns((*d).grid);
        show_type(d, true);
        SetFocus((*d).list);
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        if msg == 5u32 {
            type_columns((*d).grid);
        }
        return 1i64;
    }
    if msg == 43u32 && wp == 30u64 {
        draw_type_preview(d, lp as *mut tagDRAWITEMSTRUCT);
        return 1i64;
    }
    if (*d).filling {
        return 0i64;
    }
    if msg == 78u32 && wp == 10u64 {
        let hdr: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*hdr).code == (-101i32 as u32) {
            let k: i32 = (SendMessageW(
                (*d).grid,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            if k >= 0 {
                (*d).layer = k;
                layer_buttons(d);
            }
        } else if (*hdr).code == (-4i32 as u32)
            || ((*hdr).code == (-3i32 as u32) && (*(lp as *mut tagNMITEMACTIVATE)).iItem >= 0)
        {
            type_command(d, 23);
        } else if (*hdr).code == (-155i32 as u32)
            && ((*(lp as *mut tagLVKEYDOWN)).wVKey as i32) == 46
        {
            type_command(d, 28);
        } else {
            return 0i64;
        }
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if ((cmd == 16 || cmd == 18) && event == 768) || (cmd == 17 && event == 1) {
        (*d).headline_dirty = true;
        SetDlgItemTextW(
            h,
            31,
            wide_ptr!("Click Apply or OK to use the name, use and total thickness."),
        );
        return 1i64;
    }
    if (cmd == 11 && event == 1)
        || (event == 0
            && (cmd == 1
                || cmd == 2
                || (cmd >= 12 && cmd <= 15)
                || cmd == 19
                || (cmd >= 21 && cmd <= 29)))
    {
        type_command(d, cmd);
        return 1i64;
    }
    return 0i64;
}

unsafe fn edit_wall_types() {
    let p: *mut Json = plan();
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let s: *mut Json = settings(p);
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    if count(types) == 0 {
        return;
    }
    let mut d: TypeEditor = TypeEditor {
        types: copy(types),
        usage: node(OBJECT),
        ..zeroed()
    };
    d.exterior = find_id(d.types, text(s, c"exteriorWallType".as_ptr().cast_mut()));
    d.interior = find_id(d.types, text(s, c"interiorWallType".as_ptr().cast_mut()));
    if d.exterior.is_null() {
        d.exterior = at(d.types, 0);
    }
    if d.interior.is_null() {
        d.interior = d.exterior;
    }
    {
        let mut i: i32 = 0;
        while i < count(d.types) {
            if at(d.types, i) == d.exterior {
                d.index = i;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                let a: *mut i8 = text(w, c"typeId".as_ptr().cast_mut());
                let b: *mut i8 = text(
                    get(w, c"pony".as_ptr().cast_mut()),
                    c"lowerTypeId".as_ptr().cast_mut(),
                );
                if (*a) != 0 {
                    setnum(d.usage, a, num(d.usage, a) + 1.0f64);
                }
                if (*b as i32) != 0 && !(strcmp(a, b) == 0) {
                    setnum(d.usage, b, num(d.usage, b) + 1.0f64);
                }
            }
            i += 1;
        }
    }
    if native_dialog(
        app.instance,
        (223u16 as u64) as *mut u16,
        app.main,
        types_proc as *mut c_void,
        &raw mut d as i64,
    ) == 1i64
        && (json_stamp(0u64, types) != json_stamp(0u64, d.types)
            || !is(s, c"exteriorWallType".as_ptr().cast_mut(), id(d.exterior))
            || !is(s, c"interiorWallType".as_ptr().cast_mut(), id(d.interior)))
    {
        setstr(s, c"exteriorWallType".as_ptr().cast_mut(), id(d.exterior));
        setstr(s, c"interiorWallType".as_ptr().cast_mut(), id(d.interior));
        setnum(
            s,
            c"exteriorWallThickness".as_ptr().cast_mut(),
            type_width(d.exterior),
        );
        setnum(
            s,
            c"interiorWallThickness".as_ptr().cast_mut(),
            type_width(d.interior),
        );
        put(p, c"wallTypes".as_ptr().cast_mut(), d.types);
        {
            let mut i: i32 = 0;
            'cycle3: while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if (*text(w, c"typeId".as_ptr().cast_mut())) == 0 {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    let width: f64 =
                        type_width(find_id(d.types, text(w, c"typeId".as_ptr().cast_mut())));
                    if width > 0.0f64
                        && fabs(width - num(w, c"thickness".as_ptr().cast_mut())) > 1e-06f64
                    {
                        setnum(w, c"thickness".as_ptr().cast_mut(), width);
                    }
                }
                i += 1;
            }
        }
        d.types = null_mut::<Json>();
        changed(true);
    }
    drop(d.types);
    drop(d.usage);
}

unsafe fn edit_new_wall(reset: bool) {
    let tool: i32 = app.tool;
    let variant: i32 = app.variant;
    if variant == DRAW_RAILING {
        edit_railing_preset(reset);
        return;
    }
    let preset: *mut WallPreset = wall_preset(tool, variant);
    if preset.is_null() {
        return;
    }
    if reset {
        (*preset) = zeroed::<WallPreset>();
    } else {
        let data: *mut Json = node(OBJECT);
        let slab: bool = variant == SLAB_FOOTING;
        let kind: bool = (tool == EXTERIOR || tool == INTERIOR || tool == ROOM)
            && (variant == 0 || variant == CURVE_INT || variant == CURVE_EXT);
        let pony: bool = variant == PONY_WALL || variant == CURVE_PONY || variant == GLASS_PONY;
        let width: f64 = drawing_width(tool, variant);
        let height: f64 = drawing_height(tool, variant);
        let current: i32 = drawing_kind(tool, variant);
        setnum(data, c"width".as_ptr().cast_mut(), width);
        setnum(data, c"height".as_ptr().cast_mut(), height);
        setstr(
            data,
            c"kind".as_ptr().cast_mut(),
            if current == DIVIDER {
                c"divider".as_ptr().cast_mut()
            } else {
                (if current == HALF_WALL {
                    c"railing".as_ptr().cast_mut()
                } else {
                    (if current == FOUNDATION {
                        c"foundation".as_ptr().cast_mut()
                    } else {
                        c"wall".as_ptr().cast_mut()
                    })
                })
            },
        );
        let split: *mut Json = (if (pony as i32) != 0 {
            pony_defaults(plan(), null_mut::<Json>(), height, variant == GLASS_PONY)
        } else {
            null_mut::<Json>()
        });
        let mut info: [i8; 512] = [0; 512];
        let mut size: [i8; 64] = [0; 64];
        plan_length(
            &raw mut size as *mut i8,
            num(split, c"height".as_ptr().cast_mut()),
            plan(),
        );
        let lower: *mut Json = find_id(
            get(plan(), c"wallTypes".as_ptr().cast_mut()),
            text(split, c"lowerTypeId".as_ptr().cast_mut()),
        );
        snprintf(
            &raw mut info as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s below %s".as_ptr().cast_mut(),
            text(lower, c"name".as_ptr().cast_mut()),
            &raw mut size as *mut i8,
        );
        let mut f: [Setting; 4] = [
            Setting {
                page: wide_ptr!("New wall"),
                path: c"width".as_ptr().cast_mut(),
                label: if (slab as i32) != 0 {
                    wide_ptr!("Width")
                } else {
                    wide_ptr!("Thickness")
                },
                type_: POSITIVE,
                initial: 0.0f64,
                min: 0.01f64,
                max: 1200.0f64,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("New wall"),
                path: c"height".as_ptr().cast_mut(),
                label: if (slab as i32) != 0 {
                    wide_ptr!("Depth")
                } else {
                    wide_ptr!("Height")
                },
                type_: POSITIVE,
                initial: 0.0f64,
                min: 1.0f64,
                max: 12000.0f64,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("New wall"),
                path: c"defaults".as_ptr().cast_mut(),
                label: wide_ptr!("Use plan defaults"),
                type_: CHECK_BOX,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("New wall"),
                path: if (kind as i32) != 0 {
                    c"kind".as_ptr().cast_mut()
                } else {
                    c"info".as_ptr().cast_mut()
                },
                label: if (kind as i32) != 0 {
                    wide_ptr!("Kind")
                } else {
                    wide_ptr!("Lower wall")
                },
                type_: if (kind as i32) != 0 {
                    CHOICE
                } else {
                    READ_FIELD
                },
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: if (kind as i32) != 0 {
                    c"wall=Wall|divider=Room divider|railing=Half wall|foundation=Foundation"
                        .as_ptr()
                        .cast_mut()
                } else {
                    (&raw mut info as *mut i8)
                },
                ..zeroed()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: if (slab as i32) != 0 {
                wide_ptr!("New Slab Footings")
            } else {
                (if (pony as i32) != 0 {
                    wide_ptr!("New Pony Walls")
                } else {
                    wide_ptr!("New Walls")
                })
            },
            target: data,
            fields: &raw mut f as *mut Setting,
            count: (if (kind as i32) != 0 || (pony as i32) != 0 {
                ((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32)
            } else {
                (((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32) - 1)
            }),
            ..zeroed()
        };
        let ok: bool = inspect_settings(&raw mut ui);
        if ok {
            let next: i32 = if !kind {
                current
            } else {
                (if (is(
                    data,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    DIVIDER
                } else {
                    (if (is(
                        data,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        HALF_WALL
                    } else {
                        (if (is(
                            data,
                            c"kind".as_ptr().cast_mut(),
                            c"foundation".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            FOUNDATION
                        } else {
                            (if tool == INTERIOR { INTERIOR } else { EXTERIOR })
                        })
                    })
                })
            };
            if next != current {
                (*preset) = WallPreset {
                    kind: next,
                    ..zeroed()
                };
            }
            if flag(data, c"defaults".as_ptr().cast_mut()) {
                (*preset) = zeroed::<WallPreset>();
            } else {
                if fabs(width - num(data, c"width".as_ptr().cast_mut())) > 0.0001f64 {
                    (*preset).width = num(data, c"width".as_ptr().cast_mut());
                }
                if fabs(height - num(data, c"height".as_ptr().cast_mut())) > 0.0001f64 {
                    (*preset).height = num(data, c"height".as_ptr().cast_mut());
                }
            }
        }
        drop(split);
        drop(data);
        if !ok {
            return;
        }
    }
    dock_refresh(true);
    update_ui();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn wall_command(cmd: i32) -> bool {
    if cmd == NEW_WALL_OPTIONS || cmd == RESET_WALL_OPTIONS {
        edit_new_wall(cmd == RESET_WALL_OPTIONS);
        return true;
    }
    if cmd >= CURVE_EXT && cmd <= CURVE_PONY {
        let base: i32 = if cmd == CURVE_FOUND {
            FOUNDATION
        } else {
            (if cmd == CURVE_HALF {
                HALF_WALL
            } else {
                (if cmd == CURVE_INT { INTERIOR } else { EXTERIOR })
            })
        };
        start_variant(base, cmd, null_mut::<Json>());
        return true;
    }
    'cases1: {
        match cmd {
            FIX_WALLS => {
                select_one(null_mut::<Json>());
                if repair_connections(plan(), level_id(), 6.0f64) != 0 {
                    changed(true);
                } else {
                    notice(wide_ptr!("No loose wall ends within joining distance."));
                }
            }
            WALL_TYPES_EDIT => {
                edit_wall_types();
            }
            WALL_REGION => {
                start_variant(
                    if app.view == PLAN_VIEW
                        || (walker_view() as i32) != 0
                        || app.view == FRAME_VIEW
                    {
                        EXTERIOR
                    } else {
                        SELECT_TOOL
                    },
                    cmd,
                    null_mut::<Json>(),
                );
            }
            WALL_HATCH | SLAB_FOOTING | PONY_WALL | GLASS_WALL | GLASS_PONY => {
                start_variant(
                    if cmd == SLAB_FOOTING {
                        FOUNDATION
                    } else {
                        EXTERIOR
                    },
                    cmd,
                    null_mut::<Json>(),
                );
            }
            POLYGON_ROOM => {
                let data: *mut Json =
                    if !get(app.prefs, c"polygonRoom".as_ptr().cast_mut()).is_null() {
                        copy(get(app.prefs, c"polygonRoom".as_ptr().cast_mut()))
                    } else {
                        node(OBJECT)
                    };
                let mut fields: [Setting; 3] = [
                    Setting {
                        page: wide_ptr!("Room"),
                        path: c"by".as_ptr().cast_mut(),
                        label: wide_ptr!("Define by"),
                        type_: CHOICE,
                        initial: 0.0f64,
                        min: 0.0f64,
                        max: 0.0f64,
                        options: c"side=Side length|corner=Radius to corner|flat=Radius to side"
                            .as_ptr()
                            .cast_mut(),
                        ..zeroed()
                    },
                    Setting {
                        page: wide_ptr!("Room"),
                        path: c"sides".as_ptr().cast_mut(),
                        label: wide_ptr!("Number of sides"),
                        type_: INTEGER,
                        initial: 6.0f64,
                        min: 3.0f64,
                        max: 64.0f64,
                        ..zeroed()
                    },
                    Setting {
                        page: wide_ptr!("Room"),
                        path: c"size".as_ptr().cast_mut(),
                        label: wide_ptr!("Side length or radius"),
                        type_: POSITIVE,
                        initial: 120.0f64,
                        min: 12.0f64,
                        max: 100000.0f64,
                        ..zeroed()
                    },
                ];
                let mut ui: Inspector = Inspector {
                    title: wide_ptr!("Polygon Shaped Room"),
                    target: data,
                    fields: &raw mut fields as *mut Setting,
                    count: ((size_of::<[Setting; 3]>() / size_of::<Setting>()) as i32),
                    ..zeroed()
                };
                if inspect_settings(&raw mut ui) {
                    put(app.prefs, c"polygonRoom".as_ptr().cast_mut(), copy(data));
                    preferences_save();
                    start_variant(ROOM, cmd, data);
                } else {
                    drop(data);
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

#[no_mangle]
pub unsafe extern "C" fn wall_draw(a: V, b: V) -> bool {
    if app.variant >= CURVE_EXT && app.variant <= CURVE_PONY {
        app.bending = true;
        app.bend_a = a;
        app.bend_b = b;
        app.chain = false;
        status();
        redraw();
        return true;
    }
    if app.variant == WALL_REGION {
        let w: *mut Json = region_wall_at(a);
        if !w.is_null() {
            let before: i32 = count(get(plan(), c"wallRegions".as_ptr().cast_mut()));
            let o: *mut Json = wall_region(
                w,
                a,
                b,
                dist(a, b) * tool_zoom() < 4.0f64,
                c"stone-ledgestone".as_ptr().cast_mut(),
            );
            if !o.is_null() {
                select_one(o);
                if before != count(get(plan(), c"wallRegions".as_ptr().cast_mut())) {
                    changed(true);
                } else {
                    update_ui();
                }
            }
        }
        return true;
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn wall_click(p: V) -> bool {
    if ((app.bending as i32) != 0 && app.variant >= CURVE_EXT && app.variant <= CURVE_PONY) {
        let a: V = app.bend_a;
        let b: V = app.bend_b;
        app.bending = false;
        changed(build_curve(a, b, p, 7.5f64, app.variant));
        return true;
    }
    if app.variant == WALL_HATCH {
        let w: *mut Json = nearest_wall(p, 18.0f64 / tool_zoom(), null_mut::<Json>());
        if !w.is_null() {
            if (*text(w, c"hatch".as_ptr().cast_mut())) != 0 {
                unset(w, c"hatch".as_ptr().cast_mut());
            } else {
                setstr(
                    w,
                    c"hatch".as_ptr().cast_mut(),
                    c"diagonal".as_ptr().cast_mut(),
                );
            }
            select_one(w);
            changed(true);
        }
        return true;
    }
    if app.variant == POLYGON_ROOM {
        let o: *mut Json = app.tool_options;
        let sides: i32 = clamp(
            number(o, c"sides".as_ptr().cast_mut(), 6.0f64),
            3.0f64,
            64.0f64,
        ) as i32;
        changed(build_polygon(
            p,
            sides,
            if (*text(o, c"by".as_ptr().cast_mut()) as i32) != 0 {
                text(o, c"by".as_ptr().cast_mut())
            } else {
                c"side".as_ptr().cast_mut()
            },
            number(o, c"size".as_ptr().cast_mut(), 120.0f64),
        ));
        return true;
    }
    return false;
}
