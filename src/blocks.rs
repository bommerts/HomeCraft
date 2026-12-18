use crate::*;
#[no_mangle]
pub unsafe extern "C" fn block_point(b: *mut Json, p: V) -> V {
    let scaled: V = v(
        p.x * number(b, c"sx".as_ptr().cast_mut(), 1.0f64),
        p.y * number(b, c"sy".as_ptr().cast_mut(), 1.0f64),
    );
    return add(
        pt(b, c"at".as_ptr().cast_mut()),
        rotate(scaled, num(b, c"angle".as_ptr().cast_mut())),
    );
}

unsafe fn map_path(b: *mut Json, pts: *mut Json) {
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            setxy(at(pts, i), block_point(b, xy(at(pts, i))));
            i += 1;
        }
    }
}

unsafe fn scaled_ellipse(out: *mut Json, s: *mut Json, x: f64, y: f64, angle: f64) {
    let rx: f64 = num(s, c"rx".as_ptr().cast_mut());
    let ry: f64 = num(s, c"ry".as_ptr().cast_mut());
    let rot: f64 = num(s, c"rot".as_ptr().cast_mut());
    if fabs(fabs(x) - fabs(y)) < 1e-09f64 || fabs(sin(rot)) < 1e-10f64 {
        setnum(out, c"rx".as_ptr().cast_mut(), rx * fabs(x));
        setnum(out, c"ry".as_ptr().cast_mut(), ry * fabs(y));
        setnum(
            out,
            c"rot".as_ptr().cast_mut(),
            angle + (if x * y < 0.0f64 { (-rot) } else { rot }),
        );
        return;
    }
    let c: f64 = cos(rot);
    let d: f64 = sin(rot);
    let a: f64 = x * c * rx;
    let b: f64 = (-x) * d * ry;
    let g: f64 = y * d * rx;
    let h: f64 = y * c * ry;
    let xx: f64 = a * a + b * b;
    let yy: f64 = g * g + h * h;
    let xy0: f64 = a * g + b * h;
    let large: f64 = sqrt(0.5f64 * (xx + yy + hypot(xx - yy, 2.0f64 * xy0)));
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, large as f64) <= 0) || large < 1e-12f64) {
        return;
    }
    setnum(out, c"rx".as_ptr().cast_mut(), large);
    setnum(
        out,
        c"ry".as_ptr().cast_mut(),
        fabs(x * y * rx * ry) / large,
    );
    setnum(
        out,
        c"rot".as_ptr().cast_mut(),
        angle + 0.5f64 * atan2(2.0f64 * xy0, xx - yy),
    );
}

#[no_mangle]
pub unsafe extern "C" fn stretched_curve(b: *mut Json, s: *mut Json) -> bool {
    return ((is(s, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0
        || ((is(
            s,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && (flag(s, c"oval".as_ptr().cast_mut()) as i32) != 0))
        && fabs(
            fabs(number(b, c"sx".as_ptr().cast_mut(), 1.0f64))
                - fabs(number(b, c"sy".as_ptr().cast_mut(), 1.0f64)),
        ) > 1e-06f64;
}

unsafe fn stretch_curve(out: *mut Json, b: *mut Json, s: *mut Json) {
    let curve: CadPath = cad_path(s, 192);
    let pts: *mut Json = put(out, c"pts".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: i32 = 0;
        while i < curve.n {
            push(pts, point(block_point(b, *curve.p.offset(i as isize))));
            i += 1;
        }
    }
    setstr(
        out,
        c"kind".as_ptr().cast_mut(),
        c"polyline".as_ptr().cast_mut(),
    );
    if curve.closed {
        setbool(out, c"closed".as_ptr().cast_mut(), true);
    }
    let mut keys: [*mut i8; 4] = [
        c"rx".as_ptr().cast_mut(),
        c"ry".as_ptr().cast_mut(),
        c"rot".as_ptr().cast_mut(),
        c"oval".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            unset(out, *(&raw mut keys as *mut *mut i8).offset(i as isize));
            i += 1;
        }
    }
    free(curve.p as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn cad_place_shape(b: *mut Json, s: *mut Json) -> *mut Json {
    let out: *mut Json = copy(s);
    setstr(
        out,
        c"levelId".as_ptr().cast_mut(),
        text(b, c"levelId".as_ptr().cast_mut()),
    );
    map_path(b, get(out, c"pts".as_ptr().cast_mut()));
    let x: f64 = number(b, c"sx".as_ptr().cast_mut(), 1.0f64);
    let y: f64 = number(b, c"sy".as_ptr().cast_mut(), 1.0f64);
    let ang: f64 = num(b, c"angle".as_ptr().cast_mut());
    if is(
        s,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        if fabs(fabs(x) - fabs(y)) > 1e-06f64 {
            setstr(
                out,
                c"kind".as_ptr().cast_mut(),
                c"ellipse".as_ptr().cast_mut(),
            );
            setnum(
                out,
                c"rx".as_ptr().cast_mut(),
                num(s, c"r".as_ptr().cast_mut()) * fabs(x),
            );
            setnum(
                out,
                c"ry".as_ptr().cast_mut(),
                num(s, c"r".as_ptr().cast_mut()) * fabs(y),
            );
            setnum(out, c"rot".as_ptr().cast_mut(), ang);
            unset(out, c"r".as_ptr().cast_mut());
        } else {
            setnum(
                out,
                c"r".as_ptr().cast_mut(),
                num(s, c"r".as_ptr().cast_mut()) * fabs(x),
            );
        }
    } else if stretched_curve(b, s) {
        stretch_curve(out, b, s);
    } else if is(
        s,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    ) {
        scaled_ellipse(out, s, x, y, ang);
    }
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn cad_place_text(b: *mut Json, s: *mut Json) -> *mut Json {
    let out: *mut Json = copy(s);
    setstr(
        out,
        c"levelId".as_ptr().cast_mut(),
        text(b, c"levelId".as_ptr().cast_mut()),
    );
    setpt(
        out,
        c"at".as_ptr().cast_mut(),
        block_point(b, pt(s, c"at".as_ptr().cast_mut())),
    );
    let k: f64 = sqrt(fabs(
        number(b, c"sx".as_ptr().cast_mut(), 1.0f64) * number(b, c"sy".as_ptr().cast_mut(), 1.0f64),
    ));
    setnum(
        out,
        c"size".as_ptr().cast_mut(),
        number(s, c"size".as_ptr().cast_mut(), 8.0f64) * k,
    );
    if !get(s, c"width".as_ptr().cast_mut()).is_null() {
        setnum(
            out,
            c"width".as_ptr().cast_mut(),
            num(s, c"width".as_ptr().cast_mut()) * k,
        );
    }
    setnum(
        out,
        c"angle".as_ptr().cast_mut(),
        num(s, c"angle".as_ptr().cast_mut()) + num(b, c"angle".as_ptr().cast_mut()),
    );
    let leaders: *mut Json = get(out, c"leaders".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(leaders) {
            map_path(b, get(at(leaders, i), c"pts".as_ptr().cast_mut()));
            i += 1;
        }
    }
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn placed_member(def: *mut Json, b: *mut Json, index: i32) -> *mut Json {
    let shapes: *mut Json = get(def, c"shapes".as_ptr().cast_mut());
    let s: *mut Json = at(shapes, index);
    if !s.is_null() {
        return cad_place_shape(b, s);
    }
    let t: *mut Json = at(
        get(def, c"texts".as_ptr().cast_mut()),
        index - count(shapes),
    );
    return if !t.is_null() {
        cad_place_text(b, t)
    } else {
        null_mut::<Json>()
    };
}

#[no_mangle]
pub unsafe extern "C" fn cad_block_members(p: *mut Json, b: *mut Json) -> *mut Json {
    let def: *mut Json = find_id(
        get(p, c"cadBlockDefs".as_ptr().cast_mut()),
        text(b, c"def".as_ptr().cast_mut()),
    );
    let members: *mut Json = node(ARRAY);
    let shapes: *mut Json = get(def, c"shapes".as_ptr().cast_mut());
    let texts: *mut Json = get(def, c"texts".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(shapes) {
            push(members, cad_place_shape(b, at(shapes, i)));
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(texts) {
            push(members, cad_place_text(b, at(texts, i)));
            i += 1;
        }
    }
    return members;
}

unsafe fn member_bounds(box_: *mut Bounds, p: *mut Json, o: *mut Json) {
    if is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) {
        let mut b: NoteBox = note_box(p, o);
        {
            let mut j: i32 = 0;
            while j < 4 {
                include(
                    box_,
                    note_location(
                        &raw mut b,
                        b.left + (if (j % 2) != 0 { b.width } else { 0.0f64 }),
                        if j < 2 { 0.0f64 } else { b.height },
                    ),
                );
                j += 1;
            }
        }
        free_note_box(&raw mut b);
        return;
    }
    include_cad(box_, o);
}

#[no_mangle]
pub unsafe extern "C" fn cad_block_bounds(p: *mut Json, b: *mut Json) -> Bounds {
    let mut bounds0: Bounds = zeroed::<Bounds>();
    let def: *mut Json = find_id(
        get(p, c"cadBlockDefs".as_ptr().cast_mut()),
        text(b, c"def".as_ptr().cast_mut()),
    );
    let mut item: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        while ({
            let value = placed_member(def, b, i);
            item = value;
            value
        } != (null_mut::<c_void>() as *mut Json))
        {
            {
                member_bounds(&raw mut bounds0, p, item);
                drop(item);
            }
            i += 1;
        }
    }
    return bounds0;
}

#[no_mangle]
pub unsafe extern "C" fn cad_insert(
    p: *mut Json,
    def: *mut Json,
    level: *mut i8,
    q: V,
) -> *mut Json {
    if def.is_null() || (*id(def)) == 0 || level.is_null() {
        return null_mut::<Json>();
    }
    let b: *mut Json = create(p, c"cadBlocks".as_ptr().cast_mut(), level);
    setstr(b, c"def".as_ptr().cast_mut(), id(def));
    setpt(b, c"at".as_ptr().cast_mut(), q);
    return b;
}

unsafe fn block_name(p: *mut Json, def: *mut Json) {
    let defs: *mut Json = get(p, c"cadBlockDefs".as_ptr().cast_mut());
    let mut buf: [i8; 80] = [0; 80];
    let mut number0: i32 = 1;
    'cycle1: loop {
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 80]>(),
            c"Block %d".as_ptr().cast_mut(),
            {
                let place = &raw mut number0;
                let old = *place;
                *place += 1;
                old
            },
        );
        let mut used: bool = false;
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(defs) {
                if is(
                    at(defs, i),
                    c"name".as_ptr().cast_mut(),
                    &raw mut buf as *mut i8,
                ) {
                    used = true;
                    break 'cycle2;
                }
                i += 1;
            }
        }
        if !used {
            break 'cycle1;
        }
    }
    setstr(def, c"name".as_ptr().cast_mut(), &raw mut buf as *mut i8);
}

#[no_mangle]
pub unsafe extern "C" fn cad_make_block() -> *mut Json {
    let n: i32 = selection_count();
    if n < 2 {
        return null_mut::<Json>();
    }
    let mut box_: Bounds = zeroed::<Bounds>();
    let p: *mut Json = plan();
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let o: *mut Json = selected_at(i);
                if !here(o)
                    || (!cad_selected(o)
                        && (!is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut())
                            || !(strcmp(entity_group(p, o), c"annotations".as_ptr().cast_mut())
                                == 0)))
                {
                    return null_mut::<Json>();
                }
                member_bounds(&raw mut box_, p, o);
            }
            i += 1;
        }
    }
    if !box_.valid {
        return null_mut::<Json>();
    }
    let center: V = mul(add(box_.lo, box_.hi), 0.5f64);
    let def: *mut Json = create(p, c"cadBlockDefs".as_ptr().cast_mut(), null_mut::<i8>());
    let shapes: *mut Json = put(def, c"shapes".as_ptr().cast_mut(), node(ARRAY));
    let texts: *mut Json = put(def, c"texts".as_ptr().cast_mut(), node(ARRAY));
    block_name(p, def);
    let frame: *mut Json = node(OBJECT);
    setpt(frame, c"at".as_ptr().cast_mut(), mul(center, -1i32 as f64));
    {
        let mut i: i32 = n - 1;
        while i >= 0 {
            {
                let o: *mut Json = selected_at(i);
                let child: *mut Json = if (is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"text".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    push(texts, cad_place_text(frame, o))
                } else {
                    push(shapes, cad_place_shape(frame, o))
                };
                let layer: *mut i8 = object_layer(p, o, null_mut::<i8>());
                if !layer.is_null() {
                    setstr(child, c"layer".as_ptr().cast_mut(), layer);
                }
            }
            i -= 1;
        }
    }
    drop(frame);
    {
        let mut i: i32 = n - 1;
        while i >= 0 {
            erase(p, selected_at(i));
            i -= 1;
        }
    }
    let b: *mut Json = cad_insert(p, def, level_id(), center);
    select_one(b);
    return b;
}

unsafe fn explode_parts(b: *mut Json) -> bool {
    if b.is_null()
        || get(b, c"def".as_ptr().cast_mut()).is_null()
        || !(strcmp(entity_group(plan(), b), c"cadBlocks".as_ptr().cast_mut()) == 0)
    {
        return false;
    }
    let members: *mut Json = cad_block_members(plan(), b);
    if count(members) == 0 || count(members) > 4096 {
        drop(members);
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < count(members) {
            {
                let src: *mut Json = at(members, i);
                let o: *mut Json = create(
                    plan(),
                    if (is(
                        src,
                        c"kind".as_ptr().cast_mut(),
                        c"text".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        c"annotations".as_ptr().cast_mut()
                    } else {
                        c"cadShapes".as_ptr().cast_mut()
                    },
                    text(b, c"levelId".as_ptr().cast_mut()),
                );
                {
                    let mut k: i32 = 0;
                    while k < count(src) {
                        {
                            let val: *mut Json = at(src, k);
                            if !(strcmp((*val).key, c"id".as_ptr().cast_mut()) == 0)
                                && !(strcmp((*val).key, c"levelId".as_ptr().cast_mut()) == 0)
                            {
                                put(o, (*val).key, copy(val));
                            }
                        }
                        k += 1;
                    }
                }
                toggle_selection(o);
            }
            i += 1;
        }
    }
    drop(members);
    erase(plan(), b);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cad_explode(b: *mut Json) -> bool {
    if b.is_null()
        || get(b, c"def".as_ptr().cast_mut()).is_null()
        || !(strcmp(entity_group(plan(), b), c"cadBlocks".as_ptr().cast_mut()) == 0)
    {
        return false;
    }
    select_one(null_mut::<Json>());
    return explode_parts(b);
}

unsafe fn explode_selection() -> bool {
    let n: i32 = selection_count();
    let mut total: i32 = 0;
    if n == 0 {
        return false;
    }
    let mut blocks: [*mut Json; 4096] = [null_mut::<Json>(); 4096];
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let b: *mut Json = selected_at(i);
                let def: *mut Json = find_id(
                    get(plan(), c"cadBlockDefs".as_ptr().cast_mut()),
                    text(b, c"def".as_ptr().cast_mut()),
                );
                let parts: i32 = count(get(def, c"shapes".as_ptr().cast_mut()))
                    + count(get(def, c"texts".as_ptr().cast_mut()));
                if def.is_null()
                    || parts == 0
                    || (item_locked(b) as i32) != 0
                    || !(strcmp(entity_group(plan(), b), c"cadBlocks".as_ptr().cast_mut()) == 0)
                    || parts > 4096 - total
                {
                    return false;
                }
                if fabs(
                    fabs(number(b, c"sx".as_ptr().cast_mut(), 1.0f64))
                        - fabs(number(b, c"sy".as_ptr().cast_mut(), 1.0f64)),
                ) > 1e-06f64
                {
                    notice(wide_ptr!(
                        "Restore the original size of a stretched CAD block before exploding it."
                    ));
                    return true;
                }
                (*(&raw mut blocks as *mut *mut Json).offset(i as isize)) = b;
                total += parts;
            }
            i += 1;
        }
    }
    select_one(null_mut::<Json>());
    {
        let mut i: i32 = 0;
        while i < n {
            if !explode_parts(*(&raw mut blocks as *mut *mut Json).offset(i as isize)) {
                changed(false);
                return true;
            }
            i += 1;
        }
    }
    changed(true);
    return true;
}

unsafe fn definition_bounds(def: *mut Json) -> Bounds {
    let mut local: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let list: *mut Json = get(
                    def,
                    if i != 0 {
                        c"texts".as_ptr().cast_mut()
                    } else {
                        c"shapes".as_ptr().cast_mut()
                    },
                );
                {
                    let mut k: i32 = 0;
                    while k < count(list) {
                        member_bounds(&raw mut local, plan(), at(list, k));
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return local;
}

#[no_mangle]
pub unsafe extern "C" fn cad_block_outline(b: *mut Json, q: *mut V) -> bool {
    let def: *mut Json = find_id(
        get(plan(), c"cadBlockDefs".as_ptr().cast_mut()),
        text(b, c"def".as_ptr().cast_mut()),
    );
    let local: Bounds = definition_bounds(def);
    if !local.valid {
        return false;
    }
    (*q.offset(0isize)) = block_point(b, local.lo);
    (*q.offset(1isize)) = block_point(b, v(local.hi.x, local.lo.y));
    (*q.offset(2isize)) = block_point(b, local.hi);
    (*q.offset(3isize)) = block_point(b, v(local.lo.x, local.hi.y));
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct BlockEdit {
    pub ui: *mut Inspector,
    pub span: [f64; 2],
    pub scale: [f64; 2],
}
unsafe fn save_block_name(def: *mut Json, mut name: *mut i8) -> bool {
    {
        let place = &raw mut name;
        *place = (*place).offset(strspn(name, c" \t\r\n".as_ptr().cast_mut()) as isize);
        *place
    };
    let mut n: usize = strlen(name);
    while n != 0
        && !strchr(
            c" \t\r\n".as_ptr().cast_mut(),
            *name.offset((n - 1usize) as isize) as i32,
        )
        .is_null()
    {
        n -= 1;
    }
    if n == 0 || n >= 4096usize {
        return false;
    }
    let mut buf: [i8; 4096] = [0; 4096];
    memcpy(
        (&raw mut buf as *mut i8) as *mut c_void,
        name as *mut c_void,
        n,
    );
    (*(&raw mut buf as *mut i8).offset(n as isize)) = 0 as i8;
    setstr(def, c"name".as_ptr().cast_mut(), &raw mut buf as *mut i8);
    return true;
}

unsafe extern "C" fn resize_block(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let e: *mut BlockEdit = context as *mut BlockEdit;
    let restore: bool = flag(edits, c"_original".as_ptr().cast_mut());
    let name: *mut i8 = text(edits, c"definitionName".as_ptr().cast_mut());
    (*(*e).ui).validation_error = (if !get(edits, c"definitionName".as_ptr().cast_mut()).is_null()
        && (*name.offset(strspn(name, c" \t\r\n".as_ptr().cast_mut()) as isize)) == 0
    {
        wide_ptr!("Enter a block name.")
    } else {
        null_mut::<u16>()
    });
    {
        let mut i: i32 = 0;
        'cycle1: while i < 2 {
            {
                let key: *mut i8 = if i != 0 {
                    c"sy".as_ptr().cast_mut()
                } else {
                    c"sx".as_ptr().cast_mut()
                };
                let size: *mut i8 = if i != 0 {
                    c"_height".as_ptr().cast_mut()
                } else {
                    c"_width".as_ptr().cast_mut()
                };
                let before: f64 = *(&raw mut (*e).scale as *mut f64).offset(i as isize);
                let span: f64 = *(&raw mut (*e).span as *mut f64).offset(i as isize);
                let displayed: f64 = span * fabs(before);
                let mut next: f64 = number(edits, key, before);
                let length0: f64 = number(edits, size, displayed);
                let resized: bool = span > 0.0001f64 && fabs(length0 - displayed) > 1e-07f64;
                if restore {
                    next = copysign(1.0f64, next);
                } else if resized {
                    next = copysign(length0 / span, next);
                } else if fabs(next - before) < 1e-10f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if fabs(next) < 0.001f64 || fabs(next) > 1000.0f64 {
                    (*(*e).ui).validation_error = wide_ptr!(
                        "Use a scale from 0.001 to 1,000. A negative scale mirrors the block."
                    );
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*(&raw mut (*e).scale as *mut f64).offset(i as isize)) = next;
                setnum(edits, key, next);
                if (resized as i32) != 0 || (restore as i32) != 0 {
                    refresh_inspector_field(h, key);
                }
                if span > 0.0001f64 {
                    setnum(edits, size, span * fabs(next));
                    if !resized || (restore as i32) != 0 {
                        refresh_inspector_field(h, size);
                    }
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_block_spec(o: *mut Json) -> bool {
    if get(o, c"def".as_ptr().cast_mut()).is_null()
        || !(strcmp(entity_group(plan(), o), c"cadBlocks".as_ptr().cast_mut()) == 0)
    {
        return false;
    }
    let def: *mut Json = find_id(
        get(plan(), c"cadBlockDefs".as_ptr().cast_mut()),
        text(o, c"def".as_ptr().cast_mut()),
    );
    let draft: *mut Json = copy(o);
    let layer: *mut i8 = object_layer(plan(), o, default_layer(o));
    let layers: *mut Json = cad_layer_choices(layer);
    let local: Bounds = definition_bounds(def);
    let w: f64 = local.hi.x - local.lo.x;
    let h: f64 = local.hi.y - local.lo.y;
    let sx: f64 = number(o, c"sx".as_ptr().cast_mut(), 1.0f64);
    let sy: f64 = number(o, c"sy".as_ptr().cast_mut(), 1.0f64);
    let mut info: [i8; 100] = [0; 100];
    snprintf(
        &raw mut info as *mut i8,
        size_of::<[i8; 100]>(),
        c"%d shapes, %d text notes".as_ptr().cast_mut(),
        count(get(def, c"shapes".as_ptr().cast_mut())),
        count(get(def, c"texts".as_ptr().cast_mut())),
    );
    setstr(
        draft,
        c"definitionName".as_ptr().cast_mut(),
        text(def, c"name".as_ptr().cast_mut()),
    );
    let mut f: [Setting; 14] = {
        let mut values = [zeroed::<Setting>(); 14];
        values[0] = Setting {
            page: wide_ptr!("Block"),
            path: c"definitionName".as_ptr().cast_mut(),
            label: wide_ptr!("Name for all instances"),
            type_: LABEL,
            ..zeroed()
        };
        values[1] = Setting {
            page: wide_ptr!("Block"),
            path: c"_parts".as_ptr().cast_mut(),
            label: wide_ptr!("Parts"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut info as *mut i8,
            ..zeroed()
        };
        values[2] = Setting {
            page: wide_ptr!("Block"),
            path: c"at.x".as_ptr().cast_mut(),
            label: wide_ptr!("Insertion X"),
            type_: DISTANCE,
            ..zeroed()
        };
        values[3] = Setting {
            page: wide_ptr!("Block"),
            path: c"at.y".as_ptr().cast_mut(),
            label: wide_ptr!("Insertion Y"),
            type_: DISTANCE,
            ..zeroed()
        };
        values[4] = Setting {
            page: wide_ptr!("Block"),
            path: c"_rotation".as_ptr().cast_mut(),
            label: wide_ptr!("Angle (degrees)"),
            type_: DEGREES,
            initial: -num(o, c"angle".as_ptr().cast_mut()),
            ..zeroed()
        };
        values
    };
    let mut n: i32 = 5;
    if !visiting_specs() {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Block"),
            path: c"_displayLayer".as_ptr().cast_mut(),
            label: wide_ptr!("Layer"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: layer,
            items: layers,
        };
    }
    if w > 0.0001f64 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Size"),
            path: c"_width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: w * fabs(sx),
            min: 0.1f64,
            max: 1000.0f64 * w,
            ..zeroed()
        };
    }
    if h > 0.0001f64 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Size"),
            path: c"_height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: h * fabs(sy),
            min: 0.1f64,
            max: 1000.0f64 * h,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Size"),
        path: c"sx".as_ptr().cast_mut(),
        label: wide_ptr!("X scale"),
        type_: REAL_VALUE,
        initial: 1.0f64,
        min: -1000i32 as f64,
        max: 1000.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Size"),
        path: c"sy".as_ptr().cast_mut(),
        label: wide_ptr!("Y scale"),
        type_: REAL_VALUE,
        initial: 1.0f64,
        min: -1000i32 as f64,
        max: 1000.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Size"),
        path: c"_original".as_ptr().cast_mut(),
        label: wide_ptr!("Restore original size"),
        type_: if (visiting_specs() as i32) != 0 {
            CHECK_BOX
        } else {
            ACTION_FIELD
        },
        ..zeroed()
    };
    let mut edit: BlockEdit = BlockEdit {
        span: [w, h],
        scale: [sx, sy],
        ..zeroed()
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("CAD Block Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        context: &raw mut edit as *mut c_void,
        on_edit: resize_block as *mut c_void,
        ..zeroed()
    };
    edit.ui = &raw mut ui;
    if inspect_settings(&raw mut ui) {
        let mut x: f64 = number(draft, c"sx".as_ptr().cast_mut(), 1.0f64);
        let mut y: f64 = number(draft, c"sy".as_ptr().cast_mut(), 1.0f64);
        if !get(draft, c"_width".as_ptr().cast_mut()).is_null() && w > 0.0001f64 {
            x = copysign(num(draft, c"_width".as_ptr().cast_mut()) / w, x);
        }
        if !get(draft, c"_height".as_ptr().cast_mut()).is_null() && h > 0.0001f64 {
            y = copysign(num(draft, c"_height".as_ptr().cast_mut()) / h, y);
        }
        if flag(draft, c"_original".as_ptr().cast_mut()) {
            x = copysign(1.0f64, x);
            y = copysign(1.0f64, y);
        }
        if fabs(x) < 0.001f64
            || fabs(y) < 0.001f64
            || !save_block_name(def, text(draft, c"definitionName".as_ptr().cast_mut()))
        {
            notice(wide_ptr!("Provide a block name and nonzero scale factors."));
        } else {
            put(
                o,
                c"at".as_ptr().cast_mut(),
                copy(get(draft, c"at".as_ptr().cast_mut())),
            );
            if !get(draft, c"_displayLayer".as_ptr().cast_mut()).is_null() {
                clear_layer(plan(), o);
                setstr(
                    o,
                    c"layer".as_ptr().cast_mut(),
                    text(draft, c"_displayLayer".as_ptr().cast_mut()),
                );
            }
            if !get(draft, c"_rotation".as_ptr().cast_mut()).is_null() {
                setnum(
                    o,
                    c"angle".as_ptr().cast_mut(),
                    -num(draft, c"_rotation".as_ptr().cast_mut()),
                );
            }
            if x == 1.0f64 {
                unset(o, c"sx".as_ptr().cast_mut());
            } else {
                setnum(o, c"sx".as_ptr().cast_mut(), x);
            }
            if y == 1.0f64 {
                unset(o, c"sy".as_ptr().cast_mut());
            } else {
                setnum(o, c"sy".as_ptr().cast_mut(), y);
            }
            changed(true);
        }
    }
    drop(layers);
    drop(draft);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cad_block_click(p: V) -> bool {
    if app.variant != CAD_INSERT_BLOCK {
        return false;
    }
    let def: *mut Json = find_id(
        get(plan(), c"cadBlockDefs".as_ptr().cast_mut()),
        text(app.tool_options, c"def".as_ptr().cast_mut()),
    );
    if def.is_null() {
        set_tool(SELECT_TOOL);
        return true;
    }
    let q: V = snap_position(p, false, keydown(17), keydown(83), keydown(16));
    let block: *mut Json = cad_insert(plan(), def, level_id(), q);
    set_tool(SELECT_TOOL);
    select_one(block);
    changed((block != (null_mut::<c_void>() as *mut Json)));
    return true;
}

unsafe fn uses(def: *mut Json) -> i32 {
    let blocks: *mut Json = get(plan(), c"cadBlocks".as_ptr().cast_mut());
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(blocks) {
            if is(at(blocks, i), c"def".as_ptr().cast_mut(), id(def)) {
                n += 1;
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn block_manager(insert: bool) {
    let defs: *mut Json = get(plan(), c"cadBlockDefs".as_ptr().cast_mut());
    if count(defs) == 0 {
        notice(wide_ptr!(
            "Select at least two CAD objects or text notes and choose Make CAD Block first."
        ));
        return;
    }
    let mut rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(defs) {
            {
                let d: *mut Json = at(defs, i);
                let mut detail: [i8; 192] = [0; 192];
                snprintf(
                    &raw mut detail as *mut i8,
                    size_of::<[i8; 192]>(),
                    c"%d shapes, %d text notes, %d instances"
                        .as_ptr()
                        .cast_mut(),
                    count(get(d, c"shapes".as_ptr().cast_mut())),
                    count(get(d, c"texts".as_ptr().cast_mut())),
                    uses(d),
                );
                list_row(
                    rows,
                    text(d, c"name".as_ptr().cast_mut()),
                    &raw mut detail as *mut i8,
                );
            }
            i += 1;
        }
    }
    let pick0: i32 = choose_item(
        null_mut::<c_void>(),
        if (insert as i32) != 0 {
            wide_ptr!("Insert CAD Block")
        } else {
            wide_ptr!("CAD Block Management")
        },
        rows,
        0,
        if (insert as i32) != 0 {
            wide_ptr!("Insert")
        } else {
            wide_ptr!("Manage")
        },
    );
    drop(rows);
    if pick0 < 0 {
        return;
    }
    let d: *mut Json = at(defs, pick0);
    if !insert {
        rows = node(ARRAY);
        list_row(
            rows,
            c"Insert".as_ptr().cast_mut(),
            c"Place another instance of this block.".as_ptr().cast_mut(),
        );
        list_row(
            rows,
            c"Rename".as_ptr().cast_mut(),
            c"Change the name for all instances in this plan."
                .as_ptr()
                .cast_mut(),
        );
        list_row(
            rows,
            c"Select all on this floor".as_ptr().cast_mut(),
            c"Select all instances on the current floor."
                .as_ptr()
                .cast_mut(),
        );
        if uses(d) == 0 {
            list_row(
                rows,
                c"Delete unused definition".as_ptr().cast_mut(),
                c"Remove this unused block from the plan."
                    .as_ptr()
                    .cast_mut(),
            );
        }
        let action: i32 = choose_item(
            null_mut::<c_void>(),
            wide_ptr!("Manage CAD Block"),
            rows,
            0,
            wide_ptr!("Apply"),
        );
        drop(rows);
        if action == 1 {
            let draft: *mut Json = copy(d);
            let mut form: Form = Form {
                title: wide_ptr!("Rename CAD Block"),
                ..zeroed()
            };
            field(
                &raw mut form,
                draft,
                c"name".as_ptr().cast_mut(),
                wide_ptr!("Name"),
                LABEL,
            );
            if ask(&raw mut form) {
                if save_block_name(d, text(draft, c"name".as_ptr().cast_mut())) {
                    changed(true);
                } else {
                    notice(wide_ptr!("Enter a block name."));
                }
            }
            drop(draft);
        } else if action == 2 {
            select_one(null_mut::<Json>());
            let a: *mut Json = get(plan(), c"cadBlocks".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(a) {
                    if (here(at(a, i)) as i32) != 0
                        && (is(at(a, i), c"def".as_ptr().cast_mut(), id(d)) as i32) != 0
                        && !item_locked(at(a, i))
                    {
                        toggle_selection(at(a, i));
                    }
                    i += 1;
                }
            }
            update_ui();
            redraw();
        } else if action == 3 && uses(d) == 0 {
            remove_at(defs, pick0);
            changed(true);
        }
        if action != 0 {
            return;
        }
    }
    let opts: *mut Json = node(OBJECT);
    setstr(opts, c"def".as_ptr().cast_mut(), id(d));
    start_variant(LINE_TOOL, CAD_INSERT_BLOCK, opts);
}

#[no_mangle]
pub unsafe extern "C" fn cad_block_command(cmd: i32) -> bool {
    if cmd == CAD_MAKE_BLOCK {
        if !cad_make_block().is_null() {
            changed(true);
        } else {
            notice(wide_ptr!(
                "Select at least two CAD shapes or text notes on this floor."
            ));
        }
    } else if cmd == CAD_EXPLODE {
        if !explode_selection() {
            notice(wide_ptr!(
                "Select CAD blocks with up to 4,096 members in total."
            ));
        }
    } else if cmd == CAD_BLOCKS || cmd == CAD_INSERT_BLOCK {
        block_manager(cmd == CAD_INSERT_BLOCK);
    } else {
        return false;
    }
    return true;
}
