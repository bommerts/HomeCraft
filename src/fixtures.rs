use crate::*;
use std::ffi::{CStr, CString};
unsafe fn item_of(o: *mut Json) -> *mut Json {
    return get(
        get(scene_library().data, c"items".as_ptr().cast_mut()),
        text(o, c"catalogId".as_ptr().cast_mut()),
    );
}

unsafe fn fixture(o: *mut Json) -> *mut Json {
    return get(item_of(o), c"fx".as_ptr().cast_mut());
}

fn thousandth(x: f64) -> f64 {
    return round(x * 1000.0f64) / 1000.0f64;
}

fn at_precision(q: V) -> V {
    return v(thousandth(q.x), thousandth(q.y));
}

unsafe fn angle_diff(angle: f64) -> f64 {
    return remainder(angle, 2.0f64 * 3.141592653589793f64);
}

unsafe fn needs_surface(o: *mut Json) -> bool {
    return (*text(item_of(o), c"special".as_ptr().cast_mut()) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn inserted_item(o: *mut Json) -> bool {
    return is(
        item_of(o),
        c"special".as_ptr().cast_mut(),
        c"counter".as_ptr().cast_mut(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn carries_object(parent: *mut Json, o: *mut Json) -> bool {
    return parent != o
        && (*id(parent) as i32) != 0
        && (is(
            get(o, c"host".as_ptr().cast_mut()),
            c"id".as_ptr().cast_mut(),
            id(parent),
        ) as i32)
            != 0
        && (is(
            o,
            c"levelId".as_ptr().cast_mut(),
            text(parent, c"levelId".as_ptr().cast_mut()),
        ) as i32)
            != 0
        && (inserted_item(o) as i32) != 0;
}

fn catalog_item<'a>(lib: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    lib.field(c"items").field(item.text(c"catalogId"))
}

fn surface_height<'a>(
    lookup: SurfaceLookup<'a>,
    parent: PlanRef<'a>,
    counter: bool,
) -> Option<f64> {
    let def = catalog_item(lookup.loaded, parent);
    if parent.is_null() || !def.text(c"special").is_empty() {
        return None;
    }
    let height = if !cabinet_spec(lookup.loaded, parent).is_null() {
        let c = cabinet_dimensions(lookup, parent);
        if counter && !c.top {
            return None;
        }
        c.z + c.height + c.thick
    } else {
        let surface = def.field(c"surface");
        if counter || surface.is_null() || def.is(c"mount", c"ceiling") {
            return None;
        }
        let mut h = parent.num(c"height");
        if surface.kind() == NUMBER {
            h = clamp(surface.scalar_number(), 0., h)
        }
        if surface.as_text() == c"table" && parent.field(c"props").option(c"chairs", true) {
            h *= 30. / 38.;
        }
        parent.num(c"elevation") + h
    };
    height.is_finite().then_some(height)
}

fn fixture_offset(spec: PlanRef<'_>) -> f64 {
    if spec.field(c"fx").is(c"counter", c"in") {
        -0.5
    } else {
        0.
    }
}

unsafe fn support_height(p: *mut Json, o: *mut Json, counter: bool) -> f64 {
    surface_height(
        unsafe { SurfaceLookup::active(p) },
        unsafe { PlanRef::from_raw(o) },
        counter,
    )
    .unwrap_or(f64::NAN)
}

unsafe fn over_support(p: *mut Json, o: *mut Json, pos: V) -> bool {
    if !cabinet_type(o).is_null() {
        let mut fp: Footprint = cabinet_outline(cabinet(p, o), true);
        return inside(pos, &raw mut fp.pt as *mut V, fp.n);
    }
    let local: V = rotate(sub(pos, xy(o)), -num(o, c"rotation".as_ptr().cast_mut()));
    return fabs(local.x) <= num(o, c"width".as_ptr().cast_mut()) * 0.5f64 + 0.0001f64
        && fabs(local.y) <= num(o, c"depth".as_ptr().cast_mut()) * 0.5f64 + 0.0001f64;
}

#[no_mangle]
pub unsafe extern "C" fn support_at(
    p: *mut Json,
    o: *mut Json,
    pos: V,
    height: *mut f64,
) -> *mut Json {
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let mut lower: *mut Json = null_mut::<Json>();
    let mut upper: *mut Json = null_mut::<Json>();
    let counter: bool = inserted_item(o);
    let mut below: f64 = -(1e+300f64 as f32) as f64;
    let mut above: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let parent: *mut Json = at(objects, i);
                if parent == o
                    || !is(
                        parent,
                        c"levelId".as_ptr().cast_mut(),
                        text(o, c"levelId".as_ptr().cast_mut()),
                    )
                    || ((*id(o) as i32) != 0
                        && (is(
                            get(parent, c"host".as_ptr().cast_mut()),
                            c"id".as_ptr().cast_mut(),
                            id(o),
                        ) as i32)
                            != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let top: f64 = support_height(p, parent, counter);
                if (!(fpclassify(2, 1, -1i32, -2i32, 0, top as f64) <= 0)
                    || !over_support(p, parent, pos))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((counter as i32) != 0
                    || num(parent, c"elevation".as_ptr().cast_mut()) < 12.0f64)
                {
                    if top > below {
                        lower = parent;
                        below = top;
                    }
                } else if top < above {
                    upper = parent;
                    above = top;
                }
            }
            i += 1;
        }
    }
    if !height.is_null() {
        (*height) = if !lower.is_null() {
            below
        } else {
            (if !upper.is_null() {
                above
            } else {
                (f32::NAN as f64)
            })
        };
    }
    return if !lower.is_null() { lower } else { upper };
}

unsafe fn remember_support(o: *mut Json, parent: *mut Json, dz: f64) {
    let h: *mut Json = put(o, c"host".as_ptr().cast_mut(), node(OBJECT));
    let mut local: V = V::default();
    let mut lr: f64 = 0.0f64;
    if !parent.is_null() {
        local = at_precision(rotate(
            sub(xy(o), xy(parent)),
            -num(parent, c"rotation".as_ptr().cast_mut()),
        ));
        lr = angle_diff(
            num(o, c"rotation".as_ptr().cast_mut()) - num(parent, c"rotation".as_ptr().cast_mut()),
        );
    }
    setstr(h, c"id".as_ptr().cast_mut(), id(parent));
    setnum(h, c"lx".as_ptr().cast_mut(), local.x);
    setnum(h, c"ly".as_ptr().cast_mut(), local.y);
    setnum(h, c"lr".as_ptr().cast_mut(), lr);
    setnum(h, c"dz".as_ptr().cast_mut(), thousandth(dz));
    setxy(h, xy(o));
    setnum(
        h,
        c"r".as_ptr().cast_mut(),
        num(o, c"rotation".as_ptr().cast_mut()),
    );
    setnum(
        h,
        c"z".as_ptr().cast_mut(),
        num(o, c"elevation".as_ptr().cast_mut()),
    );
}

unsafe fn standard_offset(o: *mut Json) -> f64 {
    fixture_offset(unsafe { PlanRef::from_raw(item_of(o)) })
}

#[no_mangle]
pub unsafe extern "C" fn attach_object(p: *mut Json, o: *mut Json, parent: *mut Json, delta: f64) {
    let top: f64 = support_height(p, parent, inserted_item(o));
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, top as f64) <= 0) || parent == o) {
        remember_support(
            o,
            null_mut::<Json>(),
            num(o, c"elevation".as_ptr().cast_mut()),
        );
        return;
    }
    let dz: f64 = (if (fpclassify(2, 1, -1i32, -2i32, 0, delta as f64) <= 0) {
        delta
    } else {
        standard_offset(o)
    });
    setnum(o, c"elevation".as_ptr().cast_mut(), thousandth(top + dz));
    remember_support(o, parent, dz);
}

unsafe fn remove_builtin(o: *mut Json, parent: *mut Json) {
    let type_: *mut Json = cabinet_type(parent);
    if type_.is_null() {
        return;
    }
    let family: *mut i8 = text(fixture(o), c"family".as_ptr().cast_mut());
    if !strstr(family, c"sink".as_ptr().cast_mut()).is_null() {
        let opt: *mut Json = ensure(parent, c"props".as_ptr().cast_mut(), OBJECT);
        if is(
            type_,
            c"type".as_ptr().cast_mut(),
            c"sink".as_ptr().cast_mut(),
        ) {
            setstr(
                opt,
                c"sink".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            );
        } else if is(
            type_,
            c"family".as_ptr().cast_mut(),
            c"vanity".as_ptr().cast_mut(),
        ) {
            setstr(
                opt,
                c"vanitySink".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            );
        } else if (is(
            type_,
            c"type".as_ptr().cast_mut(),
            c"island".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && (is(
                opt,
                c"fixture".as_ptr().cast_mut(),
                c"sink".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            setstr(
                opt,
                c"fixture".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            );
        }
    } else if strcmp(family, c"cooktop".as_ptr().cast_mut()) == 0
        && (is(
            type_,
            c"type".as_ptr().cast_mut(),
            c"island".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && (is(
            get(parent, c"props".as_ptr().cast_mut()),
            c"fixture".as_ptr().cast_mut(),
            c"cooktop".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setstr(
            get(parent, c"props".as_ptr().cast_mut()),
            c"fixture".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn land_object(p: *mut Json, o: *mut Json, pos: V) {
    if !needs_surface(o) {
        return;
    }
    let mut parent: *mut Json = support_at(p, o, pos, null_mut::<f64>());
    if parent.is_null() {
        parent = support_at(p, o, xy(o), null_mut::<f64>());
    }
    if !parent.is_null() && (inserted_item(o) as i32) != 0 {
        let c: Cabinet = cabinet(p, parent);
        let angle: f64 = num(parent, c"rotation".as_ptr().cast_mut());
        let quarter: f64 = round(
            (angle_diff(num(o, c"rotation".as_ptr().cast_mut()) - angle) * 2.0f64)
                / 3.141592653589793f64,
        ) * 3.141592653589793f64
            * 0.5f64;
        let dx: f64 = (if strcmp(c.type_, c"vanity-double".as_ptr().cast_mut()) == 0 {
            (((if dot(sub(pos, c.center), c.u) < 0.0f64 {
                (-1i32)
            } else {
                1
            }) as f64)
                * (c.width * 0.25f64 + 1.0f64))
        } else {
            0.0f64
        });
        setnum(
            o,
            c"rotation".as_ptr().cast_mut(),
            angle_diff(angle + quarter),
        );
        setxy(
            o,
            at_precision(cabinet_xy(c, dx, (c.seat + c.overhang) * 0.5f64)),
        );
        if (*id(o)) != 0 {
            remove_builtin(o, parent);
        }
    } else if !parent.is_null() && !over_support(p, parent, xy(o)) {
        setxy(o, at_precision(pos));
    }
    attach_object(p, o, parent, f32::NAN as f64);
}

#[no_mangle]
pub unsafe extern "C" fn follow_support(p: *mut Json, o: *mut Json, parent: *mut Json) -> bool {
    let h: *mut Json = get(o, c"host".as_ptr().cast_mut());
    if (*id(h)) == 0
        || !is(parent, c"id".as_ptr().cast_mut(), id(h))
        || !is(
            parent,
            c"levelId".as_ptr().cast_mut(),
            text(o, c"levelId".as_ptr().cast_mut()),
        )
    {
        return false;
    }
    let top: f64 = support_height(p, parent, inserted_item(o));
    if !(fpclassify(2, 1, -1i32, -2i32, 0, top as f64) <= 0) {
        return false;
    }
    let dz: f64 =
        if fabs(num(o, c"elevation".as_ptr().cast_mut()) - num(h, c"z".as_ptr().cast_mut()))
            > 0.0001f64
        {
            (num(o, c"elevation".as_ptr().cast_mut()) - top)
        } else {
            num(h, c"dz".as_ptr().cast_mut())
        };
    let r: f64 = num(parent, c"rotation".as_ptr().cast_mut());
    let q: V = at_precision(add(
        xy(parent),
        rotate(
            v(
                num(h, c"lx".as_ptr().cast_mut()),
                num(h, c"ly".as_ptr().cast_mut()),
            ),
            r,
        ),
    ));
    setxy(o, q);
    setnum(
        o,
        c"rotation".as_ptr().cast_mut(),
        angle_diff(r + num(h, c"lr".as_ptr().cast_mut())),
    );
    setnum(o, c"elevation".as_ptr().cast_mut(), thousandth(top + dz));
    setxy(h, q);
    setnum(
        h,
        c"r".as_ptr().cast_mut(),
        num(o, c"rotation".as_ptr().cast_mut()),
    );
    setnum(
        h,
        c"z".as_ptr().cast_mut(),
        num(o, c"elevation".as_ptr().cast_mut()),
    );
    setnum(h, c"dz".as_ptr().cast_mut(), thousandth(dz));
    return true;
}

unsafe fn sync_object(p: *mut Json, o: *mut Json, migration: bool) {
    let h: *mut Json = get(o, c"host".as_ptr().cast_mut());
    if !needs_surface(o) {
        if !h.is_null() {
            unset(o, c"host".as_ptr().cast_mut());
        }
        return;
    }
    if h.is_null() || (*h).kind != OBJECT || get(h, c"id".as_ptr().cast_mut()).is_null() {
        if !migration {
            land_object(p, o, xy(o));
            return;
        }
        let mut z: f64 = 0.0;
        let parent: *mut Json = support_at(p, o, xy(o), &raw mut z);
        let offset: f64 = num(o, c"elevation".as_ptr().cast_mut()) - z;
        if !parent.is_null() && fabs(offset - standard_offset(o)) <= 1.0f64 {
            remember_support(o, parent, offset);
        } else {
            remember_support(
                o,
                null_mut::<Json>(),
                num(o, c"elevation".as_ptr().cast_mut()),
            );
        }
        return;
    }
    let linked: bool = (*id(h) as i32) != 0;
    let mut parent: *mut Json = (if (linked as i32) != 0 {
        find_id(get(p, c"objects".as_ptr().cast_mut()), id(h))
    } else {
        null_mut::<Json>()
    });
    if parent == o
        || !is(
            parent,
            c"levelId".as_ptr().cast_mut(),
            text(o, c"levelId".as_ptr().cast_mut()),
        )
    {
        parent = null_mut::<Json>();
    }
    let top: f64 = support_height(p, parent, inserted_item(o));
    if !(fpclassify(2, 1, -1i32, -2i32, 0, top as f64) <= 0) {
        parent = null_mut::<Json>();
    }
    let moved: bool = dist(xy(o), xy(h)) > 0.0001f64
        || fabs(angle_diff(
            num(o, c"rotation".as_ptr().cast_mut()) - num(h, c"r".as_ptr().cast_mut()),
        )) > 0.0001f64;
    if (moved as i32) != 0 || ((linked as i32) != 0 && parent.is_null()) {
        let next: *mut Json = support_at(p, o, xy(o), null_mut::<f64>());
        if next.is_null() && !parent.is_null() && !inserted_item(o) {
            setnum(
                o,
                c"elevation".as_ptr().cast_mut(),
                number(
                    item_of(o),
                    c"elevation".as_ptr().cast_mut(),
                    num(o, c"elevation".as_ptr().cast_mut()),
                ),
            );
        }
        if !next.is_null() && (inserted_item(o) as i32) != 0 && next != parent {
            remove_builtin(o, next);
        }
        attach_object(
            p,
            o,
            next,
            if !parent.is_null() {
                num(h, c"dz".as_ptr().cast_mut())
            } else {
                (f32::NAN as f64)
            },
        );
    } else if !parent.is_null() {
        follow_support(p, o, parent);
    } else if fabs(num(o, c"elevation".as_ptr().cast_mut()) - num(h, c"z".as_ptr().cast_mut()))
        > 0.0001f64
    {
        remember_support(
            o,
            null_mut::<Json>(),
            num(o, c"elevation".as_ptr().cast_mut()),
        );
    }
}

fn rugs_first(mut objects: PlanEdit<'_>, library: PlanRef<'_>) {
    let items = library.field(c"items");
    let covering = |row: PlanRef<'_>| {
        let id = row.text(c"catalogId");
        id.to_bytes().starts_with(b"furn-rug-") || items.field(id).is(c"category", c"Decor/Rugs")
    };
    let mut furniture = false;
    let unordered = objects.view().children().any(|o| {
        if covering(o) {
            return furniture;
        }
        furniture = true;
        false
    });
    if unordered {
        objects.stable_order_by(|o| !covering(o));
    }
}

fn order_hosts(mut objects: PlanEdit<'_>) {
    for i in (0..objects.view().count()).rev() {
        let rows = objects.view();
        let host = rows.at(i).field(c"host").id();
        if host.is_empty() {
            continue;
        }
        let position = (i + 1..rows.count()).find(|&j| rows.at(j).is(c"id", host));
        if let Some(j) = position {
            objects.move_slot(i, j);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_fixtures(p: *mut Json, migration: bool) {
    attach_treatments(p, migration);
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    // SAFETY: the scene catalog and the editable fixture list are disjoint.
    rugs_first(
        PlanEdit::from_raw(objects),
        PlanRef::from_raw(scene_library().data),
    );
    let mut specials: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let it: *mut Json = item_of(o);
                let fx: *mut Json = get(it, c"fx".as_ptr().cast_mut());
                if !get(it, c"special".as_ptr().cast_mut()).is_null()
                    || !get(o, c"host".as_ptr().cast_mut()).is_null()
                {
                    specials = true;
                }
                if fx.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let initial: *mut Json = get(it, c"defaultProps".as_ptr().cast_mut());
                let mut props: *mut Json = get(o, c"props".as_ptr().cast_mut());
                if (migration as i32) != 0 && !initial.is_null() {
                    props = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
                    {
                        let mut j: i32 = 0;
                        while j < count(initial) {
                            {
                                let a: *mut Json = at(initial, j);
                                if !(*a).key.is_null()
                                    && (*(*a).key as i32) != 95
                                    && get(props, (*a).key).is_null()
                                {
                                    put(props, (*a).key, copy(a));
                                }
                            }
                            j += 1;
                        }
                    }
                }
                if !get(props, c"_wall".as_ptr().cast_mut()).is_null() {
                    unset(props, c"_wall".as_ptr().cast_mut());
                    if !migration
                        && (is(
                            it,
                            c"id".as_ptr().cast_mut(),
                            c"fx-fireplace-masonry".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        masonry_wall(p, o, true);
                    }
                }
                if (flag(fx, c"toCeiling".as_ptr().cast_mut()) as i32) != 0
                    && (option(props, c"toCeiling".as_ptr().cast_mut(), true) as i32) != 0
                {
                    let level: *mut Json = find_id(
                        get(p, c"levels".as_ptr().cast_mut()),
                        text(o, c"levelId".as_ptr().cast_mut()),
                    );
                    let h: f64 = thousandth(
                        num(level, c"height".as_ptr().cast_mut())
                            - num(o, c"elevation".as_ptr().cast_mut()),
                    );
                    if h >= 6.0f64 {
                        setnum(o, c"height".as_ptr().cast_mut(), h);
                    }
                }
            }
            i += 1;
        }
    }
    if !specials {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < count(objects) {
            sync_object(p, at(objects, i), migration);
            i += 1;
        }
    }
    order_hosts(PlanEdit::from_raw(objects));
}

#[test]
fn floor_coverings_keep_their_order_and_children_follow_hosts() {
    let mut items = json::Owned::from_bytes(
        br#"[
        {"id":"trim","host":{"id":"case"}},{"id":"first","catalogId":"woven"},
        {"id":"case"},{"id":"second","catalogId":"furn-rug-white"},{"id":"other"}]"#,
    )
    .unwrap();
    let lib = json::Owned::from_bytes(br#"{"items":{"woven":{"category":"Decor/Rugs"}}}"#).unwrap();
    rugs_first(items.edit(), lib.view());
    order_hosts(items.edit());
    assert_eq!(
        items.view().children().map(|i| i.id()).collect::<Vec<_>>(),
        [c"first", c"second", c"case", c"trim", c"other"]
    );
}

#[no_mangle]
pub unsafe extern "C" fn counter_cutout(o: *mut Json) -> *mut Json {
    let fx: *mut Json = fixture(o);
    if !flag(fx, c"cutout".as_ptr().cast_mut()) || (*id(get(o, c"host".as_ptr().cast_mut()))) == 0 {
        return null_mut::<Json>();
    }
    let mut w: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64 - 1.0f64;
    let mut d: f64 = num(o, c"depth".as_ptr().cast_mut()) * 0.5f64 - 1.0f64;
    if w < 0.5f64 || d < 0.5f64 {
        return null_mut::<Json>();
    }
    let bath: bool = is(
        fx,
        c"family".as_ptr().cast_mut(),
        c"bath-sink".as_ptr().cast_mut(),
    );
    let under: bool = is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"fx-sink-undermount-bath".as_ptr().cast_mut(),
    );
    let mut cz: f64 = 0.0f64;
    if bath {
        w -= if (under as i32) != 0 { 0.25f64 } else { 0.0f64 };
        d -= 2.0f64;
        cz = num(o, c"depth".as_ptr().cast_mut()) * 0.5f64
            - (d + (if (under as i32) != 0 { 0.0f64 } else { 0.75f64 }))
            - (if (under as i32) != 0 { 1.0f64 } else { 0.25f64 });
        if d < 0.5f64 || w < 0.5f64 {
            return null_mut::<Json>();
        }
    }
    let pts: *mut Json = node(ARRAY);
    let cook: bool = is(
        fx,
        c"family".as_ptr().cast_mut(),
        c"cooktop".as_ptr().cast_mut(),
    );
    let n: i32 = if (bath as i32) != 0 {
        40
    } else {
        (if (cook as i32) != 0 { 4 } else { 28 })
    };
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut q: V = V::default();
                if bath {
                    let a: f64 = (2.0f64 * 3.141592653589793f64 * (i as f64)) / (n as f64);
                    let x: f64 = cos(a);
                    let y: f64 = sin(a);
                    let power: f64 = if (under as i32) != 0 { 3.2f64 } else { 2.2f64 };
                    let t: f64 = pow(
                        pow(fabs(x / w), power) + pow(fabs(y / d), power),
                        (-1.0f64) / power,
                    );
                    q = v(x * t, cz + y * t);
                } else {
                    let j: i32 = if (cook as i32) != 0 { i } else { (i / 7) };
                    let a: f64 = (((j - 1) as f64) + ((i % 7) as f64) / 6.0f64)
                        * 3.141592653589793f64
                        * 0.5f64;
                    let r: f64 = if (cook as i32) != 0 {
                        0.0f64
                    } else {
                        fmin(1.0f64, fmin(w, d) * 0.95f64)
                    };
                    q = v(
                        (((if j < 2 { 1 } else { (-1i32) }) as f64) * (w - r) + r * cos(a)),
                        ((if j == 0 || j == 3 { (-1i32) } else { 1 }) as f64) * (d - r)
                            + r * sin(a),
                    );
                }
                if flag(o, c"mirrored".as_ptr().cast_mut()) {
                    q.x = -q.x;
                }
                push(
                    pts,
                    point(add(
                        xy(o),
                        rotate(q, num(o, c"rotation".as_ptr().cast_mut())),
                    )),
                );
            }
            i += 1;
        }
    }
    normalize_outline(pts);
    return pts;
}

fn replace_fixture(lib: PlanRef<'_>, mut item: PlanEdit<'_>, replacement: PlanRef<'_>) -> bool {
    let old = catalog_item(lib, item.view());
    let fx = replacement.field(c"fx");
    if item.view().is_null()
        || fx.is_null()
        || !old.field(c"fx").is(c"family", fx.text(c"family"))
        || item.view().is(c"catalogId", replacement.id())
    {
        return false;
    }
    let back = rotate(
        v(
            0.,
            (replacement.num(c"depth") - item.view().num(c"depth")) * 0.5,
        ),
        item.view().num(c"rotation"),
    );
    item.set_xy(at_precision(add(item.view().xy(), back)));
    if (item.view().num(c"elevation") - old.num(c"elevation")).abs() < 0.0001 {
        item.set_number(c"elevation", replacement.num(c"elevation"));
    }
    let mut values = json::Owned::empty_object();
    let props = item.view().field(c"props");
    for field in replacement.field(c"defaultProps").children() {
        let Some(key) = field.key().filter(|key| !key.to_bytes().starts_with(b"_")) else {
            continue;
        };
        let previous = props.field(key);
        values
            .edit()
            .copy_value(key, if previous.is_null() { field } else { previous });
    }
    if values.view().count() > 0 {
        item.replace(c"props", values);
    } else {
        item.unset(c"props");
    }
    item.set_text(c"catalogId", replacement.id());
    for key in [c"width", c"depth", c"height"] {
        item.set_number(key, replacement.num(key));
    }
    if !catalog_item(lib, item.view()).text(c"special").is_empty() {
        item.unset(c"host")
    }
    true
}

/// # Safety
/// The item is editable. The replacement is an independent, readable
/// catalog entry from a library live until the change completes.
#[no_mangle]
pub unsafe extern "C" fn fixture_replacement(p: *mut Json, o: *mut Json, item: *mut Json) -> bool {
    if p.is_null() || o.is_null() {
        return false;
    }
    unsafe {
        replace_fixture(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(o),
            PlanRef::from_raw(item),
        )
    }
}

#[no_mangle]
pub unsafe extern "C" fn fixture_schedule(p: *mut Json, level: *mut i8) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut j: i32 = 0;
        'cycle1: while j < count(levels) {
            {
                let l: *mut Json = at(levels, j);
                if !level.is_null() && !is(l, c"id".as_ptr().cast_mut(), level) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let mut rooms: Faces = Faces::default();
                let mut ready: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(objects) {
                        {
                            let o: *mut Json = at(objects, i);
                            if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let fx: *mut Json = fixture(o);
                            if fx.is_null() {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !ready {
                                rooms = detect(p, id(l));
                                ready = true;
                            }
                            let at0: i32 = room_at(&raw mut rooms, xy(o));
                            let room: *mut i8 = (if at0 < 0 {
                                c"".as_ptr().cast_mut()
                            } else {
                                room_name(
                                    scene_library(),
                                    p,
                                    (*rooms.room.offset(at0 as isize)).tag,
                                )
                            });
                            let mut w: [i8; 64] = [0; 64];
                            let mut d: [i8; 64] = [0; 64];
                            let mut h: [i8; 64] = [0; 64];
                            let mut size: [i8; 256] = [0; 256];
                            let mut title: [i8; 512] = [0; 512];
                            let mut hint: [i8; 768] = [0; 768];
                            plan_length(
                                &raw mut w as *mut i8,
                                num(o, c"width".as_ptr().cast_mut()),
                                p,
                            );
                            plan_length(
                                &raw mut d as *mut i8,
                                num(o, c"depth".as_ptr().cast_mut()),
                                p,
                            );
                            plan_length(
                                &raw mut h as *mut i8,
                                num(o, c"height".as_ptr().cast_mut()),
                                p,
                            );
                            snprintf(
                                &raw mut size as *mut i8,
                                size_of::<[i8; 256]>(),
                                c"%s \xc3\x97 %s \xc3\x97 %s".as_ptr().cast_mut(),
                                &raw mut w as *mut i8,
                                &raw mut d as *mut i8,
                                &raw mut h as *mut i8,
                            );
                            let name: *mut i8 = text(item_of(o), c"name".as_ptr().cast_mut());
                            let kind: *mut i8 = text(fx, c"kind".as_ptr().cast_mut());
                            snprintf(
                                &raw mut title as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"%s   %s   %s".as_ptr().cast_mut(),
                                name,
                                room,
                                text(l, c"name".as_ptr().cast_mut()),
                            );
                            snprintf(
                                &raw mut hint as *mut i8,
                                size_of::<[i8; 768]>(),
                                c"%s   %s   %s".as_ptr().cast_mut(),
                                kind,
                                &raw mut size as *mut i8,
                                text(fx, c"spec".as_ptr().cast_mut()),
                            );
                            let row: *mut Json =
                                list_row(rows, &raw mut title as *mut i8, &raw mut hint as *mut i8);
                            setstr(row, c"id".as_ptr().cast_mut(), id(o));
                            setstr(row, c"name".as_ptr().cast_mut(), name);
                            setstr(row, c"kind".as_ptr().cast_mut(), kind);
                            setstr(
                                row,
                                c"level".as_ptr().cast_mut(),
                                text(l, c"name".as_ptr().cast_mut()),
                            );
                            setstr(row, c"size".as_ptr().cast_mut(), &raw mut size as *mut i8);
                            setstr(row, c"room".as_ptr().cast_mut(), room);
                            setstr(
                                row,
                                c"spec".as_ptr().cast_mut(),
                                text(fx, c"spec".as_ptr().cast_mut()),
                            );
                            setnum(
                                row,
                                c"order".as_ptr().cast_mut(),
                                (if strcmp(kind, c"Appliance".as_ptr().cast_mut()) == 0 {
                                    0
                                } else {
                                    (if strcmp(kind, c"Plumbing".as_ptr().cast_mut()) == 0 {
                                        1
                                    } else {
                                        2
                                    })
                                }) as f64,
                            );
                        }
                        i += 1;
                    }
                }
                if ready {
                    free_faces(&raw mut rooms);
                }
            }
            j += 1;
        }
    }
    if count(rows) > 1 {
        PlanEdit::from_raw(rows).sort_rows(|x, y| {
            (x.num(c"order") as i32)
                .cmp(&(y.num(c"order") as i32))
                .then_with(|| compare_names(x.text(c"name"), y.text(c"name")))
        });
    }
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn fixture_command(cmd: i32) -> bool {
    'cases1: {
        match cmd {
            FX_APPLIANCES => {
                panel_reveal(P_BROWSER, c"core/Interiors/Appliances".as_ptr().cast_mut());
                return true;
            }
            FX_PLUMBING => {
                panel_reveal(
                    P_BROWSER,
                    c"core/Interiors/Bath and Kitchen Fixtures"
                        .as_ptr()
                        .cast_mut(),
                );
                return true;
            }
            FX_FIREPLACES => {
                panel_reveal(
                    P_BROWSER,
                    c"core/Architectural/Fireplaces".as_ptr().cast_mut(),
                );
                return true;
            }
            FX_REPORT => {
                object_report(c"fixtures".as_ptr().cast_mut());
                return true;
            }
            FX_LAND => {
                let o: *mut Json = app().sel.get();
                let parent: *mut Json = if !o.is_null() {
                    support_at(plan(), o, xy(o), null_mut::<f64>())
                } else {
                    null_mut::<Json>()
                };
                if !needs_surface(o) || parent.is_null() {
                    notice(wide_ptr!(
                        "Select a countertop fixture or a tabletop item over a supporting surface."
                    ));
                } else {
                    land_object(plan(), o, xy(o));
                    changed(true);
                }
                return true;
            }
            _ => {
                return false;
            }
        }
    }
}

/* Share the exact footprint, rotation, surface and fit rules between both views and the saved object. */

#[no_mangle]
pub unsafe extern "C" fn placement_preview(pos: V, fits: *mut bool) -> *mut Json {
    let item: *mut Json = app().item.get();
    let p: *mut Json = plan();
    (*fits) = true;
    if item.is_null() {
        return null_mut::<Json>();
    }
    if !cabinet_type(item).is_null() {
        return cabinet_preview(item, pos, fits);
    }
    let sits: bool =
        (get(item, c"special".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let fx: bool = (get(item, c"fx".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let free0: bool = keydown(17);
    let range: f64 = if app().view.get() == PLAN_VIEW {
        (14.0f64 / fmax(0.05f64, tool_zoom()))
    } else {
        8.0f64
    };
    let wall: *mut Json = (if (sits as i32) != 0 {
        null_mut::<Json>()
    } else {
        nearest_wall(
            pos,
            fmax(
                if (fx as i32) != 0 {
                    (num(item, c"depth".as_ptr().cast_mut()) * 0.5f64 + 5.0f64)
                } else {
                    8.0f64
                },
                range,
            ),
            null_mut::<Json>(),
        )
    });
    let mut angle: f64 = 0.0;
    let q: V = item_placement(item, pos, wall, &raw mut angle);
    let o: *mut Json = preview_item(p, floor_data(), item, q, angle);
    if sits {
        if !free0 {
            land_object(p, o, pos);
        } else {
            remember_support(
                o,
                null_mut::<Json>(),
                num(o, c"elevation".as_ptr().cast_mut()),
            );
        }
    } else if fx {
        if !free0 && (is_appliance(item) as i32) != 0 {
            (*fits) = cabinet_fit(
                p,
                o,
                pos,
                clamp(12.0f64 / fmax(tool_zoom(), 0.05f64), 2.0f64, 8.0f64),
                false,
            );
        } else if free0 {
            unset(
                get(o, c"props".as_ptr().cast_mut()),
                c"_wall".as_ptr().cast_mut(),
            );
        }
    }
    if !o.is_null()
        && !get(item, c"plant".as_ptr().cast_mut()).is_null()
        && !get(app().tool_options.get(), c"render".as_ptr().cast_mut()).is_null()
    {
        setstr(
            ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
            c"render".as_ptr().cast_mut(),
            text(app().tool_options.get(), c"render".as_ptr().cast_mut()),
        );
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn place_item(pos: V) -> *mut Json {
    let mut fits: bool = false;
    let draft: *mut Json = placement_preview(pos, &raw mut fits);
    let mut o: *mut Json = null_mut::<Json>();
    if (fits as i32) != 0 && !draft.is_null() {
        let p: *mut Json = plan();
        o = create(p, c"objects".as_ptr().cast_mut(), level_id());
        merge_fields(o, draft);
        if inserted_item(o) {
            let parent: *mut Json = find_id(
                get(p, c"objects".as_ptr().cast_mut()),
                text(
                    get(o, c"host".as_ptr().cast_mut()),
                    c"id".as_ptr().cast_mut(),
                ),
            );
            if !parent.is_null() {
                remove_builtin(o, parent);
            }
        }
    } else if !cabinet_type(app().item.get()).is_null() {
        notice(wide_ptr!("There is not enough room here for this cabinet. Hold Ctrl to place it without snapping."));
    } else {
        notice(wide_ptr!(
            "This appliance needs more space. Hold Ctrl to place it freely."
        ));
    }
    drop(draft);
    return o;
}

fn fixture_types(lib: PlanRef<'_>, fx: PlanRef<'_>) -> json::Owned {
    let family = fx.text(c"family");
    let mut rows = json::Owned::empty_array();
    if family.is_empty() {
        return rows;
    }
    for item in lib.field(c"items").children() {
        let spec = item.field(c"fx");
        if !spec.is(c"family", family) {
            continue;
        }
        let variant = spec.text(c"variant");
        let mut row = json::Owned::empty_object();
        row.edit().set_text(
            c"label",
            if variant.is_empty() {
                item.text(c"name")
            } else {
                variant
            },
        );
        row.edit().set_text(c"hint", spec.text(c"spec"));
        row.edit().set_text(c"id", item.id());
        rows.edit().append_owned(row);
    }
    rows
}

fn adjust_seating(mut item: PlanEdit<'_>, on: bool) {
    if item.ensure_object(c"props").view().option(c"chairs", true) == on {
        return;
    }
    let shift = if on { 28. } else { -28. };
    if !item.view().is(c"catalogId", c"furn-dining-table-4") {
        item.set_number(c"width", fmax(12., item.view().num(c"width") + shift));
    }
    item.set_number(c"depth", fmax(12., item.view().num(c"depth") + shift));
    item.set_number(
        c"height",
        item.view().num(c"height") * if on { 38. / 30. } else { 30. / 38. },
    );
    item.field(c"props").set_flag(c"chairs", on);
}

/// # Safety
/// The object is editable for the duration of the size change.
#[no_mangle]
pub unsafe extern "C" fn change_table_seating(o: *mut Json, on: bool) {
    adjust_seating(unsafe { PlanEdit::from_raw(o) }, on)
}

fn fixture_sizes(lib: PlanRef<'_>, mut item: PlanEdit<'_>, draft: PlanRef<'_>) {
    if !draft.field(c"catalogId").is_null() {
        replace_fixture(lib, item.reborrow(), catalog_item(lib, draft));
    }
    let changes = draft.field(c"props");
    if !changes.field(c"chairs").is_null() {
        adjust_seating(item.reborrow(), changes.flag(c"chairs"))
    }
    if !changes.field(c"seat").is_null() {
        item.set_number(
            c"height",
            if changes.is(c"seat", c"counter") {
                35.
            } else {
                41.
            },
        )
    }
    if !changes.field(c"hearthDepth").is_null() && draft.field(c"depth").is_null() {
        let diff = changes.num(c"hearthDepth") - item.view().field(c"props").num(c"hearthDepth");
        item.set_number(c"depth", item.view().num(c"depth") + diff);
        item.set_xy(add(
            item.view().xy(),
            rotate(v(0., diff * 0.5), item.view().num(c"rotation")),
        ));
    }
}

fn fixture_parent<'a>(lookup: SurfaceLookup<'a>, item: PlanRef<'a>) -> Option<(PlanRef<'a>, f64)> {
    let parent = lookup
        .plan
        .field(c"objects")
        .find_id(item.field(c"host").id());
    let counter = catalog_item(lookup.loaded, item).is(c"special", c"counter");
    Some((parent, surface_height(lookup, parent, counter)?))
}

fn apply_options(
    lib: PlanRef<'_>,
    mut plan: PlanEdit<'_>,
    index: i32,
    mut draft: json::Owned,
) -> bool {
    fixture_sizes(lib, plan.field(c"objects").at(index), draft.view());
    let place = draft.view().flag(c"placeOnSupport");
    draft.edit().unset(c"placeOnSupport");
    let view = plan.view();
    let row = view.field(c"objects").at(index);
    let offset = draft.view().field(c"_supportOffset");
    if !offset.is_null() {
        let lookup = SurfaceLookup {
            library: lib,
            loaded: lib,
            plan: view,
        };
        if let Some((_, top)) = fixture_parent(lookup, row) {
            let z =
                thousandth(top + fixture_offset(catalog_item(lib, row)) + offset.scalar_number());
            draft.edit().set_number(c"elevation", z);
        }
        draft.edit().unset(c"_supportOffset");
    }
    let position = if !draft.view().field(c"inWall").is_null() {
        let change = masonry_position(view, row, draft.view().flag(c"inWall"));
        draft.edit().unset(c"inWall");
        change
    } else {
        None
    };
    let mut item = plan.field(c"objects").into_at(index);
    if let Some(q) = position {
        item.set_xy(q)
    }
    item.merge_from(draft.view());
    place
}

fn fixture_options(fields: &mut InspectorFields, spec: PlanRef<'_>, light: bool) {
    let fx = spec.field(c"fx");
    let defaults = spec.field(c"defaultProps");
    let fixture = wide_str!("Fixture");
    let fire = wide_str!("Fireplace");
    let chimney = wide_str!("Chimney");
    let furniture = wide_str!("Furniture");
    let lighting = wide_str!("Lighting");
    let has = |key: &CStr| !defaults.field(key).is_null();
    if has(c"toCeiling") || fx.flag(c"toCeiling") {
        fields
            .add(
                fixture,
                c"props.toCeiling",
                wide_str!("Extend to ceiling"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if has(c"dispenser") {
        fields.add(
            fixture,
            c"props.dispenser",
            wide_str!("Ice and water dispenser"),
            CHECK_BOX,
        );
    }
    if has(c"lid") {
        fields
            .add(fixture, c"props.lid", wide_str!("Lid position"), CHOICE)
            .options(c"closed=Closed|open=Open");
    }
    if has(c"fittings") {
        fields
            .add(
                fixture,
                c"props.fittings",
                wide_str!("Spout and valve"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if has(c"shower") {
        fields.add(
            fixture,
            c"props.shower",
            wide_str!("Shower head"),
            CHECK_BOX,
        );
    }
    if has(c"door") {
        fields
            .add(fixture, c"props.door", wide_str!("Door hinge"), CHOICE)
            .initial(1.)
            .options(c"left=Left|right=Right");
    }
    if has(c"fire") {
        fields
            .add(fire, c"props.fire", wide_str!("Fire lit"), CHECK_BOX)
            .initial(1.);
    }
    if has(c"fireboxWidth") {
        fields
            .add(
                fire,
                c"props.fireboxWidth",
                wide_str!("Firebox width"),
                POSITIVE,
            )
            .range(36., 6., 180.);
    }
    if has(c"fireboxHeight") {
        fields
            .add(
                fire,
                c"props.fireboxHeight",
                wide_str!("Firebox height"),
                POSITIVE,
            )
            .range(29., 6., 180.);
    }
    if has(c"mantel") {
        fields
            .add(fire, c"props.mantel", wide_str!("Mantel"), CHECK_BOX)
            .initial(1.);
    }
    if has(c"mantelHeight") {
        fields
            .add(
                fire,
                c"props.mantelHeight",
                wide_str!("Mantel height"),
                POSITIVE,
            )
            .range(54., 6., 360.);
    }
    if has(c"hearthDepth") {
        fields
            .add(
                fire,
                c"props.hearthDepth",
                wide_str!("Hearth depth"),
                DISTANCE,
            )
            .range(18., 0., 120.);
    }
    if has(c"hearthHeight") {
        fields
            .add(
                fire,
                c"props.hearthHeight",
                wide_str!("Hearth height"),
                DISTANCE,
            )
            .range(1., 0., 96.);
    }
    if has(c"pad") {
        fields
            .add(fire, c"props.pad", wide_str!("Hearth pad"), CHECK_BOX)
            .initial(1.);
    }
    if has(c"chimney") {
        let options = if spec.is(c"id", c"fx-fireplace-corner") {
            c"auto=Automatic|none=None"
        } else {
            c"auto=Automatic|exterior=Exterior|none=None"
        };
        fields
            .add(chimney, c"props.chimney", wide_str!("Chimney"), CHOICE)
            .options(options);
    }
    if has(c"chimneyWidth") {
        fields
            .add(chimney, c"props.chimneyWidth", wide_str!("Width"), POSITIVE)
            .range(30., 12., 240.);
    }
    if has(c"chimneyDepth") {
        fields
            .add(chimney, c"props.chimneyDepth", wide_str!("Depth"), POSITIVE)
            .range(20., 12., 240.);
    }
    if has(c"pipe") {
        fields
            .add(chimney, c"props.pipe", wide_str!("Stovepipe"), CHOICE)
            .options(c"ceiling=To ceiling|roof=Through roof|none=None");
    }
    if has(c"chairs") {
        fields
            .add(
                furniture,
                c"props.chairs",
                wide_str!("Include chairs"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if has(c"seats") {
        let max = if spec.is(c"id", c"furn-loveseat") {
            3.
        } else {
            4.
        };
        fields
            .add(
                furniture,
                c"props.seats",
                wide_str!("Seat cushions"),
                INTEGER,
            )
            .range(3., 1., max);
    }
    if has(c"seat") {
        fields
            .add(furniture, c"props.seat", wide_str!("Seat height"), CHOICE)
            .options(c"counter=Counter (24 in)|bar=Bar (30 in)");
    }
    if has(c"headboard") {
        fields
            .add(
                furniture,
                c"props.headboard",
                wide_str!("Headboard"),
                CHOICE,
            )
            .options(c"upholstered=Upholstered|panel=Panel|slat=Slats");
    }
    if has(c"shelves") {
        fields
            .add(furniture, c"props.shelves", wide_str!("Shelves"), INTEGER)
            .range(4., 0., 12.);
    }
    if has(c"books") {
        fields
            .add(
                furniture,
                c"props.books",
                wide_str!("Show books"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if has(c"cover") {
        fields.add(furniture, c"props.cover", wide_str!("Cover"), CHECK_BOX);
    }
    if has(c"lit") {
        fields
            .add(furniture, c"props.lit", wide_str!("Fire lit"), CHECK_BOX)
            .initial(1.);
    }
    if has(c"state") {
        fields
            .add(furniture, c"props.state", wide_str!("Curtains"), CHOICE)
            .options(c"open=Open|closed=Closed");
    }
    if !light && has(c"lumens") {
        fields
            .add(
                lighting,
                c"props.lumens",
                wide_str!("Brightness in lumens"),
                REAL_VALUE,
            )
            .range(800., 0., 200000.);
    }
    if !light && has(c"kelvin") {
        fields
            .add(
                lighting,
                c"props.kelvin",
                wide_str!("Color temperature (K)"),
                REAL_VALUE,
            )
            .range(2700., 1000., 15000.);
    }
    if has(c"surround") {
        if fx.is(c"kind", c"Fireplace") {
            fields.add(fire, c"props.surround", wide_str!("Surround"), CHECK_BOX);
        } else {
            fields
                .add(
                    fixture,
                    c"props.surround",
                    wide_str!("Surround walls"),
                    CHOICE,
                )
                .options(c"three=Three walls|back=Back only|none=None");
        }
    }
}

fn fixture_fields(lookup: SurfaceLookup<'_>, item: PlanRef<'_>, stock: bool) -> InspectorFields {
    let lib = lookup.loaded;
    let spec = catalog_item(lib, item);
    let fx = spec.field(c"fx");
    let mut fields = InspectorFields::default();
    let general = wide_str!("General");
    let position = wide_str!("Position");
    let types = fixture_types(lib, fx);
    if types.view().count() > 1 {
        fields
            .add(general, c"catalogId", wide_str!("Type"), CHOICE)
            .items(types);
    }
    fields.add(general, c"label", wide_str!("Label"), LABEL);
    let minimum = if stock { 0.01 } else { 0.1 };
    for (key, name) in [
        (c"width", wide_str!("Width").as_slice()),
        (c"depth", wide_str!("Depth")),
        (c"height", wide_str!("Height")),
    ] {
        fields
            .add(general, key, name, POSITIVE)
            .range(24., minimum, 6000.);
    }
    fields
        .add(
            general,
            c"elevation",
            wide_str!("Bottom above floor"),
            DISTANCE,
        )
        .range(0., -1200., 12000.);
    fields.add(
        general,
        c"rotation",
        wide_str!("Rotation in degrees"),
        DEGREES,
    );
    fields.add(general, c"mirrored", wide_str!("Mirror"), CHECK_BOX);
    fields.add(position, c"x", wide_str!("Center X"), DISTANCE);
    fields.add(position, c"y", wide_str!("Center Y"), DISTANCE);
    if stock && spec.is(c"layer", c"plants") {
        fields
            .add(
                position,
                c"props.followTerrain",
                wide_str!("Sits on terrain"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if !fx.text(c"spec").is_empty() {
        fields
            .add(position, c"_spec", wide_str!("Specification"), READ_FIELD)
            .options(fx.text(c"spec"));
    }
    let length = |z| CString::new(plan_length_text(lookup.plan, z).as_bytes()).unwrap_or_default();
    if !spec.text(c"special").is_empty() {
        let counter = spec.is(c"special", c"counter");
        if let Some((parent, top)) = fixture_parent(lookup, item) {
            let name = if !parent.text(c"label").is_empty() {
                parent.text(c"label")
            } else {
                catalog_item(lib, parent).text(c"name")
            };
            fields
                .add(
                    position,
                    c"_host",
                    if counter {
                        wide_str!("Inserted into")
                    } else {
                        wide_str!("Sits on")
                    },
                    READ_FIELD,
                )
                .options(name);
            let dz = thousandth(item.num(c"elevation") - top - fixture_offset(spec));
            fields
                .add(
                    position,
                    c"_supportOffset",
                    if counter {
                        wide_str!("Vertical offset")
                    } else {
                        wide_str!("Offset from surface")
                    },
                    DISTANCE,
                )
                .range(dz, -1200., 12000.);
        } else {
            fields.add(
                position,
                c"placeOnSupport",
                wide_str!("Place on supporting surface"),
                CHECK_BOX,
            );
        }
        if counter {
            let top = length(item.num(c"elevation") - fixture_offset(spec));
            fields
                .add(
                    position,
                    c"_counter",
                    wide_str!("Counter height"),
                    READ_FIELD,
                )
                .options(&top);
        }
    }
    if spec.is(c"id", c"fx-fireplace-masonry") {
        fields
            .add(position, c"inWall", wide_str!("Built into wall"), CHECK_BOX)
            .initial(f64::from(u8::from(in_wall(lookup.plan, item))));
    }
    fixture_options(&mut fields, spec, provides_light(lib, item));
    if let Some(stack) = chimney_shape(lib, lookup.plan, item) {
        fields
            .add(
                wide_str!("Chimney"),
                c"_top",
                wide_str!("Top elevation"),
                READ_FIELD,
            )
            .options(&length(stack.top));
    }
    fields
}

fn fixture_defaults(item: PlanRef<'_>, spec: PlanRef<'_>) -> Option<json::Owned> {
    let mut defaults = item.duplicate()?;
    let mut props = json::Owned::empty_object();
    props.edit().merge_from(spec.field(c"defaultProps"));
    props.edit().merge_from(item.field(c"props"));
    defaults.edit().replace(c"props", props);
    Some(defaults)
}

/// # Safety
/// The active drawing and library belong to this thread. The original
/// identity is looked up again after the modal inspector returns.
#[no_mangle]
pub unsafe extern "C" fn fixture_specification(o: *mut Json) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    let lookup = unsafe { SurfaceLookup::active(plan()) };
    let Some(target) = DrawingRow::capture(lookup.plan, c"objects", o) else {
        return false;
    };
    let item = lookup.plan.field(c"objects").resolve_child(o);
    let spec = catalog_item(lookup.loaded, item);
    let stock = !spec.field(c"collection").is_null();
    if spec.is_null()
        || (!stock && spec.field(c"fx").is_null() && !spec.id().to_bytes().starts_with(b"furn-"))
    {
        return false;
    }
    let Some(mut defaults) = fixture_defaults(item, spec) else {
        return false;
    };
    let mut fields = fixture_fields(lookup, item, stock);
    let page = LightPage::add(
        &mut fields,
        lookup.loaded,
        lookup.plan,
        item,
        app().lights_mode.get(),
    );
    let light = page.is_some();
    let mut title = [0u16; 256];
    write_wide(&mut title, spec.text(c"name"));
    let mut draft = json::Owned::empty_object();
    if unsafe {
        LightPage::show(
            page,
            null_mut(),
            &title,
            fields,
            &mut draft,
            Some(&mut defaults),
        )
    } {
        let mut current = unsafe { PlanEdit::from_raw(plan()) };
        let Some(index) = target.locate(current.view()) else {
            return true;
        };
        if light {
            FixtureChange::consume(draft.edit()).apply(current.reborrow(), index);
        }
        let lib = unsafe { PlanRef::from_raw(scene_library().data) };
        if apply_options(lib, current.reborrow(), index, draft) {
            let item = current.view().field(c"objects").at(index);
            let (o, pos) = (item.as_ptr().cast_mut(), item.xy());
            // SAFETY: the checked row still belongs to the same drawing.
            unsafe {
                land_object(plan(), o, pos);
            }
        }
        unsafe { changed(true) };
    }
    true
}

unsafe fn shelf_box(
    s: *mut Scene,
    c: Cabinet,
    left: f64,
    right: f64,
    z0: f64,
    z1: f64,
    bottom: f64,
    top: f64,
    color0: u32,
) {
    let mut q: [V; 4] = [
        cabinet_xy(c, left, z0),
        cabinet_xy(c, right, z0),
        cabinet_xy(c, right, z1),
        cabinet_xy(c, left, z1),
    ];
    model_block(s, &raw mut q as *mut V, bottom, top, color0);
}

unsafe fn shelf_model(s: *mut Scene, o: *mut Json, base: f64) {
    let c: Cabinet = cabinet((*s).plan, o);
    let props: *mut Json = c.props;
    let w: f64 = c.width * 0.5f64;
    let d: f64 = c.depth * 0.5f64;
    let thick: f64 = fmin(0.875f64, fmin(w, d) * 0.5f64);
    let n: i32 = clamp(
        round(number(
            props,
            c"shelves".as_ptr().cast_mut(),
            num(
                get(item_of(o), c"defaultProps".as_ptr().cast_mut()),
                c"shelves".as_ptr().cast_mut(),
            ),
        )),
        0.0f64,
        12.0f64,
    ) as i32;
    let color0: u32 = surface_finish(
        s,
        o,
        c"body".as_ptr().cast_mut(),
        null_mut::<i8>(),
        10384982u32,
    );
    shelf_box(
        s,
        c,
        -w,
        w,
        -d,
        (-d) + thick * 0.6f64,
        base,
        base + c.height,
        color0,
    );
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let l: f64 = if i != 0 { (w - thick) } else { (-w) };
                shelf_box(s, c, l, l + thick, -d, d, base, base + c.height, color0);
            }
            i += 1;
        }
    }
    let step: f64 = (c.height - thick) / ((n + 1) as f64);
    let mut slots: [*mut i8; 3] = [
        c"books".as_ptr().cast_mut(),
        c"books2".as_ptr().cast_mut(),
        c"books3".as_ptr().cast_mut(),
    ];
    let mut books: [u32; 3] = [0; 3];
    {
        let mut j: i32 = 0;
        while j < 3 {
            books[j as usize] =
                surface_finish(s, o, slots[j as usize], null_mut::<i8>(), 6443842u32);
            j += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i <= n + 1 {
            {
                let z: f64 = base + step * (i as f64);
                shelf_box(s, c, (-w) + thick, w - thick, -d, d, z, z + thick, color0);
                if !option(props, c"books".as_ptr().cast_mut(), true)
                    || i > n
                    || step < thick + 1.0f64
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut x: f64 = (-w) + thick + 0.4f64;
                let mut j: i32 = 0;
                'cycle4: while x < w * 0.75f64 && j < 96 {
                    let width: f64 = 0.7f64 + (((i * 31 + j * 13) % 6) as f64) * 0.16f64;
                    let y: f64 = d - 1.0f64 - ((j % 4) as f64) * 0.2f64;
                    if x + width > w - thick || y <= (-d) + thick {
                        break 'cycle4;
                    }
                    shelf_box(
                        s,
                        c,
                        x,
                        x + width,
                        fmax((-d) + thick, y - 7.0f64),
                        y,
                        z + thick,
                        z + thick
                            + fmin(11.0f64, step - thick - 1.0f64)
                                * (0.77f64 + (((j * 17 + i * 3) % 9) as f64) * 0.025f64),
                        books[((i + j * 2) % 3) as usize],
                    );
                    x += width + 0.05f64;
                    j += 1;
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn item_mesh(s: *mut Scene, o: *mut Json, base: f64) -> bool {
    if (is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"furn-bookshelf".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"catalogId".as_ptr().cast_mut(),
            c"furn-bookcase".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        shelf_model(s, o, base);
        return true;
    }
    return hearth_mesh(s, o, base);
}

#[no_mangle]
pub unsafe extern "C" fn accepts_treatment(o: *mut Json) -> bool {
    let def: *mut Json = definition(scene_library(), o);
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    ) {
        return !is(
            def,
            c"family".as_ptr().cast_mut(),
            c"niche".as_ptr().cast_mut(),
        );
    }
    if !is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) {
        return false;
    }
    if is(
        def,
        c"family".as_ptr().cast_mut(),
        c"sliding".as_ptr().cast_mut(),
    ) {
        return true;
    }
    if !is(
        def,
        c"family".as_ptr().cast_mut(),
        c"double".as_ptr().cast_mut(),
    ) && !is(
        def,
        c"family".as_ptr().cast_mut(),
        c"hinged".as_ptr().cast_mut(),
    ) {
        return false;
    }
    let design: *mut i8 = if (*text(o, c"design".as_ptr().cast_mut()) as i32) != 0 {
        text(o, c"design".as_ptr().cast_mut())
    } else {
        text(def, c"design".as_ptr().cast_mut())
    };
    return !strstr(design, c"lite".as_ptr().cast_mut()).is_null()
        || !strstr(design, c"glass".as_ptr().cast_mut()).is_null();
}

#[no_mangle]
pub unsafe extern "C" fn blind_default(o: *mut Json) -> f64 {
    blind_default_for(PlanRef::from_raw(o))
}

fn blind_default_for(o: PlanRef<'_>) -> f64 {
    match o.field(c"treatments").text(c"blinds").to_bytes() {
        b"roller" => 45.0,
        b"roman" => 55.0,
        b"cellular" => 60.0,
        _ => 100.0,
    }
}

unsafe fn under_treatment(p: *mut Json, o: *mut Json) -> *mut Json {
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mut nearest: *mut Json = null_mut::<Json>();
    let mut best: f64 = f64::INFINITY;
    let back: V = add(
        xy(o),
        rotate(
            v(0.0f64, (-num(o, c"depth".as_ptr().cast_mut())) * 0.5f64),
            num(o, c"rotation".as_ptr().cast_mut()),
        ),
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let op: *mut Json = at(ops, i);
                if !accepts_treatment(op) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let w: *mut Json = host(p, op);
                if w.is_null()
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                    || length(vec(w)) < 0.01f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let u: V = unit(vec(w));
                let q: V = sub(back, pt(w, c"a".as_ptr().cast_mut()));
                if fabs(cross(q, u)) > num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 3.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let dx: f64 = fabs(dot(q, u) - num(op, c"offset".as_ptr().cast_mut()));
                if dx <= num(op, c"width".as_ptr().cast_mut()) * 0.5f64 + 6.0f64 && dx < best {
                    nearest = op;
                    best = dx;
                }
            }
            i += 1;
        }
    }
    return nearest;
}

unsafe fn attach_treatments(p: *mut Json, migration: bool) {
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let opt: *mut Json = get(o, c"props".as_ptr().cast_mut());
                if get(opt, c"_attach".as_ptr().cast_mut()).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                unset(opt, c"_attach".as_ptr().cast_mut());
                if migration {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let op: *mut Json = under_treatment(p, o);
                if op.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: *mut Json = ensure(op, c"treatments".as_ptr().cast_mut(), OBJECT);
                if is(
                    o,
                    c"catalogId".as_ptr().cast_mut(),
                    c"furn-curtains".as_ptr().cast_mut(),
                ) {
                    setstr(
                        t,
                        c"curtains".as_ptr().cast_mut(),
                        if (is(
                            opt,
                            c"state".as_ptr().cast_mut(),
                            c"closed".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"panels-closed".as_ptr().cast_mut()
                        } else {
                            c"panels".as_ptr().cast_mut()
                        },
                    );
                } else if !get(opt, c"curtains".as_ptr().cast_mut()).is_null() {
                    setstr(
                        t,
                        c"curtains".as_ptr().cast_mut(),
                        text(opt, c"curtains".as_ptr().cast_mut()),
                    );
                } else if !get(opt, c"blinds".as_ptr().cast_mut()).is_null() {
                    setstr(
                        t,
                        c"blinds".as_ptr().cast_mut(),
                        text(opt, c"blinds".as_ptr().cast_mut()),
                    );
                    unset(t, c"lowered".as_ptr().cast_mut());
                } else {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if p == plan() && (selected(o) as i32) != 0 {
                    toggle_selection(o);
                    if !selected(op) {
                        toggle_selection(op);
                    }
                }
                erase(p, o);
                i -= 1;
            }
            i += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WindowCover {
    pub scene: *mut Scene,
    pub center: V,
    pub u: V,
    pub n: V,
    pub floor: f64,
    pub sill: f64,
    pub top: f64,
    pub w: f64,
    pub trim: f64,
    pub curtain: u32,
    pub sheer: u32,
    pub rod: u32,
    pub blind: u32,
    pub shade: u32,
}
unsafe fn cover_point(c: *mut WindowCover, x: f64, y: f64) -> V {
    return add((*c).center, add(mul((*c).u, x), mul((*c).n, y)));
}

unsafe fn cover_xyz(c: *mut WindowCover, x: f64, y: f64, h: f64) -> V3 {
    let p: V = cover_point(c, x, y);
    return V3 {
        x: p.x,
        y: h,
        z: p.y,
    };
}

unsafe fn rail_cover(c: *mut WindowCover, x0: f64, x1: f64, y: f64, z: f64, radius: f64, rgb: u32) {
    cylinder_model(
        (*c).scene,
        cover_xyz(c, x0, y, z),
        cover_xyz(c, x1, y, z),
        radius,
        radius,
        12,
        rgb,
    );
}

unsafe fn slat(c: *mut WindowCover, x: f64, w: f64, y: f64, d: f64, z0: f64, z1: f64, rgb: u32) {
    let a: V = cover_point(c, x - w * 0.5f64, y);
    let b: V = cover_point(c, x + w * 0.5f64, y);
    bar_model((*c).scene, a, b, d, z0, z1, rgb);
}

unsafe fn pleats(
    c: *mut WindowCover,
    from: f64,
    to: f64,
    bottom: f64,
    top: f64,
    y: f64,
    wave: f64,
    period: f64,
    rgb: u32,
) {
    if from >= to || bottom >= top {
        return;
    }
    let n: i32 = clamp(ceil(((to - from) * 8.0f64) / period), 8.0f64, 1200.0f64) as i32;
    let mut prev0: V3 = cover_xyz(c, from, y, bottom);
    let mut prev1: V3 = cover_xyz(c, from, y, top);
    {
        let mut i: i32 = 1;
        while i <= n {
            {
                let x: f64 = from + ((to - from) * (i as f64)) / (n as f64);
                let z: f64 = y + wave * sin(((x - from) * 2.0f64 * 3.141592653589793f64) / period);
                let a: V3 = cover_xyz(c, x, z, bottom);
                let b: V3 = cover_xyz(c, x, z, top);
                model_quad((*c).scene, prev0, a, b, prev1, rgb);
                prev0 = a;
                prev1 = b;
            }
            i += 1;
        }
    }
}

unsafe fn drapes(c: *mut WindowCover, t: *mut Json) {
    let type_: *mut i8 = text(t, c"curtains".as_ptr().cast_mut());
    if (*type_) == 0 || strcmp(type_, c"none".as_ptr().cast_mut()) == 0 {
        return;
    }
    let mut half: f64 = (*c).w * 0.5f64 + (*c).trim;
    if strcmp(type_, c"cafe".as_ptr().cast_mut()) == 0 {
        let mid: f64 = ((*c).sill + (*c).top) * 0.5f64;
        rail_cover(c, -half, half, 1.6f64, mid, 0.3f64, (*c).rod);
        pleats(
            c,
            -half,
            -0.2f64,
            (*c).sill + 0.25f64,
            mid - 0.2f64,
            1.6f64,
            0.7f64,
            2.8f64,
            (*c).curtain,
        );
        pleats(
            c,
            0.2f64,
            half,
            (*c).sill + 0.25f64,
            mid - 0.2f64,
            1.6f64,
            0.7f64,
            2.8f64,
            (*c).curtain,
        );
        return;
    }
    half += 8.0f64;
    let top: f64 = (*c).top
        + (*c).trim
        + clamp(
            number(t, c"above".as_ptr().cast_mut(), 4.0f64),
            0.0f64,
            48.0f64,
        );
    let rod: f64 = top - 1.0f64;
    let bottom: f64 = fmin(
        (*c).floor
            + clamp(
                number(t, c"floor".as_ptr().cast_mut(), 0.5f64),
                0.0f64,
                120.0f64,
            ),
        rod - 6.0f64,
    );
    let closed: bool = strcmp(type_, c"panels-closed".as_ptr().cast_mut()) == 0;
    let width: f64 = if (closed as i32) != 0 {
        (half - 1.2f64)
    } else {
        clamp(half * 0.36f64, 8.0f64, half - 2.0f64)
    };
    let period: f64 = if (closed as i32) != 0 { 4.4f64 } else { 2.4f64 };
    rail_cover(c, -half, half, 4.5f64, rod, 0.55f64, (*c).rod);
    {
        let mut j: i32 = 0;
        while j < 2 {
            {
                let x: f64 = if j != 0 {
                    (half - 1.0f64 - width)
                } else {
                    ((-half) + 1.0f64)
                };
                pleats(
                    c,
                    x,
                    x + width,
                    bottom,
                    rod - 0.4f64,
                    4.5f64,
                    if (closed as i32) != 0 { 1.1f64 } else { 1.7f64 },
                    period,
                    (*c).curtain,
                );
                let end: f64 = if j != 0 { half } else { (-half) };
                rail_cover(
                    c,
                    end - 0.8f64,
                    end + 0.8f64,
                    4.5f64,
                    rod,
                    1.05f64,
                    (*c).rod,
                );
                let n: i32 = clamp(round(width / period), 1.0f64, 256.0f64) as i32;
                {
                    let mut k: i32 = 0;
                    while k < n {
                        {
                            let loc: f64 = x + (width * ((k as f64) + 0.5f64)) / (n as f64);
                            rail_cover(
                                c,
                                loc - 0.12f64,
                                loc + 0.12f64,
                                4.5f64,
                                rod,
                                0.76f64,
                                (*c).rod,
                            );
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    if strcmp(type_, c"sheers".as_ptr().cast_mut()) == 0 {
        rail_cover(
            c,
            (-half) + 0.5f64,
            half - 0.5f64,
            2.4f64,
            rod - 0.6f64,
            0.3f64,
            (*c).rod,
        );
        pleats(
            c,
            (-half) + 1.0f64,
            half - 1.0f64,
            bottom + 0.5f64,
            rod - 0.9f64,
            2.4f64,
            0.6f64,
            3.2f64,
            (*c).sheer,
        );
    }
    if strcmp(type_, c"valance".as_ptr().cast_mut()) == 0 {
        pleats(
            c,
            (-half) - 2.0f64,
            half + 2.0f64,
            rod - 13.0f64,
            top + 0.5f64,
            6.3f64,
            0.8f64,
            3.0f64,
            (*c).curtain,
        );
        slat(
            c,
            0.0f64,
            half * 2.0f64 + 4.4f64,
            3.7f64,
            7.4f64,
            top + 0.5f64,
            top + 1.25f64,
            (*c).curtain,
        );
    }
}

unsafe fn blinds(c: *mut WindowCover, o: *mut Json, t: *mut Json) {
    let style: *mut i8 = text(t, c"blinds".as_ptr().cast_mut());
    if (*style) == 0 || strcmp(style, c"none".as_ptr().cast_mut()) == 0 {
        return;
    }
    let outside: bool = is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut());
    let width: f64 = if (outside as i32) != 0 {
        ((*c).w + 2.0f64 * (*c).trim + 1.0f64)
    } else {
        fmax(4.0f64, (*c).w - 0.75f64)
    };
    let top: f64 = (*c).top
        + (if (outside as i32) != 0 {
            ((*c).trim + 1.75f64)
        } else {
            (-0.4f64)
        });
    let bottom: f64 = (*c).sill
        + (if (outside as i32) != 0 {
            0.5f64
        } else {
            0.4f64
        });
    let y: f64 = if (outside as i32) != 0 {
        2.6f64
    } else {
        (-1.3f64)
    };
    let fraction: f64 = clamp(
        number(t, c"lowered".as_ptr().cast_mut(), blind_default(o)),
        0.0f64,
        100.0f64,
    ) * 0.01f64;
    let length0: f64 = fmax(0.0f64, top - 2.0f64 - bottom);
    let low: f64 = top - 2.0f64 - length0 * fraction;
    slat(c, 0.0f64, width, y, 2.2f64, top - 2.0f64, top, (*c).blind);
    if strcmp(style, c"mini-blinds".as_ptr().cast_mut()) == 0
        || strcmp(style, c"blinds".as_ptr().cast_mut()) == 0
    {
        let wood: bool = strcmp(style, c"blinds".as_ptr().cast_mut()) == 0;
        let spacing: f64 = if (wood as i32) != 0 { 1.75f64 } else { 0.85f64 };
        let depth: f64 = (if (wood as i32) != 0 { 2 } else { 1 }) as f64;
        let thick: f64 = if (wood as i32) != 0 { 0.12f64 } else { 0.04f64 };
        {
            let mut i: i32 = 1;
            'cycle1: while i <= 1024 {
                {
                    let z: f64 = top - 2.0f64 - spacing * (i as f64);
                    if z <= low + 0.5f64 {
                        break 'cycle1;
                    }
                    let x: f64 = width * 0.5f64 - 0.1f64;
                    let a: V3 = cover_xyz(c, -x, y - depth * 0.45f64, z + depth * 0.22f64);
                    let b: V3 = cover_xyz(c, x, y - depth * 0.45f64, z + depth * 0.22f64);
                    let near1: V3 = cover_xyz(c, x, y + depth * 0.45f64, z - depth * 0.22f64);
                    let near0: V3 = cover_xyz(c, -x, y + depth * 0.45f64, z - depth * 0.22f64);
                    model_quad((*c).scene, a, b, near1, near0, (*c).blind);
                }
                i += 1;
            }
        }
        let raised: i32 = clamp(
            round((length0 * (1.0f64 - fraction)) / spacing),
            0.0f64,
            40.0f64,
        ) as i32;
        {
            let mut i: i32 = 0;
            while i < raised {
                {
                    let z: f64 = top - 2.2f64 - ((i + 1) as f64) * thick * 1.4f64;
                    slat(
                        c,
                        0.0f64,
                        width - 0.2f64,
                        y,
                        depth,
                        z,
                        z + thick,
                        (*c).blind,
                    );
                }
                i += 1;
            }
        }
        slat(
            c,
            0.0f64,
            width - 0.1f64,
            y,
            depth + 0.15f64,
            low,
            low + (if (wood as i32) != 0 { 0.8f64 } else { 0.45f64 }),
            (*c).blind,
        );
        {
            let mut i: i32 = -1i32;
            while i <= 1 {
                slat(
                    c,
                    (i as f64) * width * 0.33f64,
                    0.08f64,
                    y + depth * 0.5f64,
                    0.06f64,
                    low,
                    top - 2.0f64,
                    (*c).blind,
                );
                i += 2;
            }
        }
    } else if strcmp(style, c"vertical".as_ptr().cast_mut()) == 0 {
        let extent: f64 = fmax(3.0f64, width * fmax(0.12f64, fraction));
        let angle: f64 = if fraction < 0.99f64 { 1.35f64 } else { 0.7f64 };
        let leaves: i32 = clamp(floor(extent / 3.0f64), 1.0f64, 1000.0f64) as i32;
        {
            let mut i: i32 = 0;
            while i < leaves {
                {
                    let x: f64 = ((-width) * 0.5f64
                        + 1.75f64
                        + (i as f64)
                            * (if fraction < 0.99f64 {
                                fmin(3.0f64, extent / (leaves as f64))
                            } else {
                                ((width - 3.5f64) / fmax(1.0f64, (leaves - 1) as f64))
                            }));
                    let mid: V = cover_point(c, fmin(x, width * 0.5f64 - 1.75f64), y + 0.4f64);
                    let arm: V = mul(rotate((*c).u, angle), 1.75f64);
                    bar_model(
                        (*c).scene,
                        sub(mid, arm),
                        add(mid, arm),
                        0.06f64,
                        if (outside as i32) != 0 {
                            ((*c).floor + 0.75f64)
                        } else {
                            bottom
                        },
                        top - 2.2f64,
                        (*c).blind,
                    );
                }
                i += 1;
            }
        }
    } else if strcmp(style, c"roller".as_ptr().cast_mut()) == 0 {
        rail_cover(
            c,
            (-width) * 0.5f64 + 0.3f64,
            width * 0.5f64 - 0.3f64,
            y + 0.3f64,
            top - 1.0f64,
            1.0f64,
            (*c).shade,
        );
        slat(
            c,
            0.0f64,
            width - 0.8f64,
            y + 1.1f64,
            0.06f64,
            low,
            top - 2.0f64,
            (*c).shade,
        );
        slat(
            c,
            0.0f64,
            width - 0.6f64,
            y + 1.1f64,
            0.5f64,
            low - 0.45f64,
            low + 0.45f64,
            (*c).blind,
        );
    } else if strcmp(style, c"roman".as_ptr().cast_mut()) == 0 {
        slat(
            c,
            0.0f64,
            width - 0.4f64,
            y + 0.6f64,
            0.12f64,
            low + 1.5f64,
            top - 0.5f64,
            (*c).shade,
        );
        {
            let mut i: i32 = 0;
            while i < (if fraction > 0.97f64 { 1 } else { 3 }) {
                rail_cover(
                    c,
                    (-width) * 0.5f64 + 0.2f64,
                    width * 0.5f64 - 0.2f64,
                    y + 0.9f64,
                    low + 1.5f64 + (i as f64) * 2.6f64,
                    1.25f64,
                    (*c).shade,
                );
                i += 1;
            }
        }
    } else if strcmp(style, c"cellular".as_ptr().cast_mut()) == 0 {
        {
            let mut i: i32 = 0;
            'cycle6: while i < 1024 {
                {
                    let z: f64 = top - 3.5f64 - (i as f64) * 1.5f64;
                    if z < low - 0.01f64 {
                        break 'cycle6;
                    }
                    slat(
                        c,
                        0.0f64,
                        width - 0.4f64,
                        y + 0.3f64,
                        0.9f64,
                        z + 0.125f64,
                        z + 1.375f64,
                        (*c).shade,
                    );
                    slat(
                        c,
                        0.0f64,
                        width - 0.4f64,
                        y + 0.3f64,
                        0.6f64,
                        z,
                        z + 0.25f64,
                        (*c).shade,
                    );
                }
                i += 1;
            }
        }
        slat(
            c,
            0.0f64,
            width - 0.4f64,
            y + 0.3f64,
            1.0f64,
            low - 0.7f64,
            low,
            (*c).blind,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn treatment_model(s: *mut Scene, o: *mut Json, w: *mut Json, sill: f64) {
    let t: *mut Json = get(o, c"treatments".as_ptr().cast_mut());
    if t.is_null()
        || !accepts_treatment(o)
        || !visible((*s).plan, c"window-treatments".as_ptr().cast_mut(), true)
    {
        return;
    }
    let mid: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
    let mut u: V = unit(vec(w));
    let mut n: V = perp(u);
    let side = -f64::from(read_opening_sides((*s).lib, (*s).plan, (*s).faces, w, o).direction);
    n = mul(n, side);
    u = mul(u, side);
    let r: *mut Json = resolve_opening((*s).plan, definition((*s).lib, o), o);
    let trim: *mut Json = get(r, c"casing".as_ptr().cast_mut());
    let cw: f64 = if (option(trim, c"interior".as_ptr().cast_mut(), true) as i32) != 0
        && !is(
            trim,
            c"style".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) {
        clamp(
            number(trim, c"width".as_ptr().cast_mut(), 3.5f64),
            0.0f64,
            36.0f64,
        )
    } else {
        0.0f64
    };
    drop(r);
    let mut c: WindowCover = WindowCover {
        scene: s,
        center: add(
            mid,
            mul(n, num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64),
        ),
        u: u,
        n: n,
        floor: sill - num(o, c"sill".as_ptr().cast_mut()),
        sill: sill,
        top: sill + num(o, c"height".as_ptr().cast_mut()),
        w: num(o, c"width".as_ptr().cast_mut()),
        trim: cw,
        curtain: surface_finish(
            s,
            o,
            c"curtain".as_ptr().cast_mut(),
            c"fabric-linen".as_ptr().cast_mut(),
            14801352u32,
        ),
        sheer: surface_finish(
            s,
            o,
            c"sheer".as_ptr().cast_mut(),
            c"furn-sheer".as_ptr().cast_mut(),
            15921126u32,
        ),
        rod: surface_finish(
            s,
            o,
            c"rod".as_ptr().cast_mut(),
            c"metal-black".as_ptr().cast_mut(),
            3157808u32,
        ),
        blind: surface_finish(
            s,
            o,
            c"blind".as_ptr().cast_mut(),
            if (is(
                t,
                c"blinds".as_ptr().cast_mut(),
                c"blinds".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"wood-white-oak".as_ptr().cast_mut()
            } else {
                c"plastic-white".as_ptr().cast_mut()
            },
            16184814u32,
        ),
        shade: surface_finish(
            s,
            o,
            c"shade".as_ptr().cast_mut(),
            c"fabric-white".as_ptr().cast_mut(),
            16052975u32,
        ),
    };
    drapes(&raw mut c, t);
    blinds(&raw mut c, o, t);
}

#[test]
fn replacement_keeps_supported_options_and_aligns_the_back_edge() {
    let lib = json::Owned::from_bytes(
        br#"{"items":{
        "a":{"fx":{"family":"sink"},"elevation":2},
        "b":{"id":"b","fx":{"family":"sink"},"elevation":3,"width":42,"height":20,"depth":24,
        "special":"counter","defaultProps":{"color":"blue","drain":2,"_private":4}},
        "c":{"id":"c","fx":{"family":"tub"}}}}"#,
    )
    .unwrap();
    let mut o = json::Owned::from_bytes(
        br#"{"catalogId":"a","elevation":2,"depth":20,"x":30,"y":70,
       "host":{"id":"old"},"props":{"color":"red","removed":1}}"#,
    )
    .unwrap();
    let before = o.view().stamp(0);
    let items = lib.view().field(c"items");
    assert!(!replace_fixture(lib.view(), o.edit(), items.field(c"c")));
    assert_eq!(o.view().stamp(0), before);
    assert!(replace_fixture(lib.view(), o.edit(), items.field(c"b")));
    assert_eq!(o.view().num(c"y"), 72.);
    assert_eq!(o.view().num(c"elevation"), 3.);
    assert!(o.view().field(c"host").is_null());
    let props = o.view().field(c"props");
    assert_eq!(props.count(), 2);
    assert_eq!(props.text(c"color"), c"red");
    assert_eq!(props.num(c"drain"), 2.);
}

#[test]
fn furniture_seating_and_hearth_edits_keep_dimensions_consistent() {
    let mut table = json::Owned::from_bytes(br#"{"width":64,"depth":54,"height":38}"#).unwrap();
    adjust_seating(table.edit(), false);
    assert_eq!(table.view().num(c"width"), 36.);
    assert_eq!(table.view().num(c"height"), 30.);
    adjust_seating(table.edit(), false);
    assert_eq!(table.view().num(c"depth"), 26.);
    adjust_seating(table.edit(), true);
    assert_eq!(table.view().num(c"width"), 64.);
    table.edit().set_text(c"catalogId", c"furn-dining-table-4");
    adjust_seating(table.edit(), false);
    assert_eq!(table.view().num(c"width"), 64.);
    assert_eq!(table.view().num(c"depth"), 26.);
    let mut fireplace =
        json::Owned::from_bytes(br#"{"x":10,"y":45,"depth":36,"props":{"hearthDepth":18}}"#)
            .unwrap();
    let draft = json::Owned::from_bytes(br#"{"props":{"hearthDepth":22}}"#).unwrap();
    fixture_sizes(PlanRef::empty(), fireplace.edit(), draft.view());
    assert_eq!(fireplace.view().num(c"depth"), 40.);
    assert_eq!(fireplace.view().num(c"y"), 47.);
}
