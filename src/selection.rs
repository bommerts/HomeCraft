use crate::*;
static mut points: [*mut i8; 14] = unsafe {
    [
        c"a".as_ptr().cast_mut(),
        c"b".as_ptr().cast_mut(),
        c"at".as_ptr().cast_mut(),
        c"tip".as_ptr().cast_mut(),
        c"baseA".as_ptr().cast_mut(),
        c"baseB".as_ptr().cast_mut(),
        c"start".as_ptr().cast_mut(),
        c"end".as_ptr().cast_mut(),
        c"center".as_ptr().cast_mut(),
        c"origin".as_ptr().cast_mut(),
        c"labelAt".as_ptr().cast_mut(),
        c"refPoint".as_ptr().cast_mut(),
        c"p".as_ptr().cast_mut(),
        c"c".as_ptr().cast_mut(),
    ]
};
static mut paths: [*mut i8; 9] = unsafe {
    [
        c"pts".as_ptr().cast_mut(),
        c"mid".as_ptr().cast_mut(),
        c"outline".as_ptr().cast_mut(),
        c"points".as_ptr().cast_mut(),
        c"polygon".as_ptr().cast_mut(),
        c"vertices".as_ptr().cast_mut(),
        c"path".as_ptr().cast_mut(),
        c"breaks".as_ptr().cast_mut(),
        c"perimeter".as_ptr().cast_mut(),
    ]
};
#[no_mangle]
pub unsafe extern "C" fn item_bounds(o: *mut Json) -> Bounds {
    let mut b: Bounds = zeroed::<Bounds>();
    if o.is_null() {
        return b;
    }
    if o == get(plan(), c"terrain".as_ptr().cast_mut()) {
        return site_perimeter_bounds(plan());
    }
    if o == get(plan(), c"foundation".as_ptr().cast_mut()) {
        let layout: *mut Json = foundation_layout(plan());
        let loops: *mut Json = get(layout, c"loops".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(loops) {
                {
                    let ring: *mut Json = at(loops, i);
                    {
                        let mut j: i32 = 0;
                        while j < count(ring) {
                            include(&raw mut b, xy(at(ring, j)));
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        drop(layout);
        return b;
    }
    let sun: *mut Json = solar_source(o);
    if sun == o {
        let r: f64 = fmax(12.0f64, num(o, c"length".as_ptr().cast_mut()) * 1.4f64);
        include(&raw mut b, sub(pt(o, c"at".as_ptr().cast_mut()), v(r, r)));
        include(&raw mut b, add(pt(o, c"at".as_ptr().cast_mut()), v(r, r)));
        return b;
    }
    if !sun.is_null() {
        {
            let mut i: i32 = 0;
            while i < count(o) {
                {
                    let loop_: *mut Json = at(o, i);
                    {
                        let mut j: i32 = 0;
                        while j < count(loop_) {
                            include(&raw mut b, xy(at(loop_, j)));
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        return b;
    }
    if !get(o, c"pts".as_ptr().cast_mut()).is_null()
        && ((is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"ellipse".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"spline".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0)
    {
        include_cad(&raw mut b, o);
        return b;
    }
    if !get(o, c"shape".as_ptr().cast_mut()).is_null()
        && !get(o, c"x".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"piers".as_ptr().cast_mut()), id(o)) == o
    {
        let mut q: [V; 32] = [zeroed::<V>(); 32];
        let n: i32 = pier_outline(o, &raw mut q as *mut V);
        {
            let mut k: i32 = 0;
            while k < n {
                include(&raw mut b, *(&raw mut q as *mut V).offset(k as isize));
                k += 1;
            }
        }
        return b;
    }
    if !get(o, c"c".as_ptr().cast_mut()).is_null() && num(o, c"r".as_ptr().cast_mut()) > 0.0f64 {
        let r: V = v(
            num(o, c"r".as_ptr().cast_mut()),
            num(o, c"r".as_ptr().cast_mut()),
        );
        include(&raw mut b, sub(pt(o, c"c".as_ptr().cast_mut()), r));
        include(&raw mut b, add(pt(o, c"c".as_ptr().cast_mut()), r));
        return b;
    }
    if !get(o, c"type".as_ptr().cast_mut()).is_null()
        && !get(o, c"width".as_ptr().cast_mut()).is_null()
        && !find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(o)).is_null()
    {
        return stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>()).box_;
    }
    if !get(o, c"center".as_ptr().cast_mut()).is_null()
        && !get(o, c"planeId".as_ptr().cast_mut()).is_null()
    {
        let r: *mut Json = roof_at(
            plan(),
            text(o, c"levelId".as_ptr().cast_mut()),
            pt(o, c"center".as_ptr().cast_mut()),
            text(o, c"planeId".as_ptr().cast_mut()),
        );
        if !r.is_null() {
            let mut q: [V; 24] = [zeroed::<V>(); 24];
            let n: i32 = sky_outline(o, r, &raw mut q as *mut V);
            {
                let mut i: i32 = 0;
                while i < n {
                    include(&raw mut b, *(&raw mut q as *mut V).offset(i as isize));
                    i += 1;
                }
            }
            return b;
        }
    }
    if o == living_label() {
        let mut at0: V = zeroed::<V>();
        let mut area: f64 = 0.0;
        if living_area(&raw mut at0, &raw mut area) {
            include(&raw mut b, sub(at0, v(31.0f64, 11.0f64)));
            include(&raw mut b, add(at0, v(31.0f64, 11.0f64)));
        }
        return b;
    }
    if !get(o, c"scheduleId".as_ptr().cast_mut()).is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        return schedule_bounds(plan(), o);
    }
    if !get(o, c"position".as_ptr().cast_mut()).is_null()
        && !get(o, c"target".as_ptr().cast_mut()).is_null()
    {
        let s: *mut Json = get(o, c"section".as_ptr().cast_mut());
        include(
            &raw mut b,
            if !s.is_null() {
                pt(s, c"a".as_ptr().cast_mut())
            } else {
                camera_xz(o, c"position".as_ptr().cast_mut())
            },
        );
        include(
            &raw mut b,
            if !s.is_null() {
                pt(s, c"b".as_ptr().cast_mut())
            } else {
                camera_xz(o, c"target".as_ptr().cast_mut())
            },
        );
        return b;
    }
    if !get(o, c"offset".as_ptr().cast_mut()).is_null()
        && !get(o, c"a".as_ptr().cast_mut()).is_null()
        && get(o, c"wallId".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"dimensions".as_ptr().cast_mut()) == 0
    {
        return dim_bounds(plan(), o);
    }
    if !get(o, c"def".as_ptr().cast_mut()).is_null() && !get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        return cad_block_bounds(plan(), o);
    }
    if !get(o, c"src".as_ptr().cast_mut()).is_null() && !cad_source_data(plan(), o).is_null() {
        return imported_bounds(plan(), o);
    }
    if (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32) != 0
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        let mut box_: NoteBox = note_box(plan(), o);
        {
            let mut j: i32 = 0;
            while j < 4 {
                include(
                    &raw mut b,
                    note_location(
                        &raw mut box_,
                        box_.left + (if (j % 2) != 0 { box_.width } else { 0.0f64 }),
                        if j < 2 { 0.0f64 } else { box_.height },
                    ),
                );
                j += 1;
            }
        }
        free_note_box(&raw mut box_);
        return b;
    }
    let mut a0: V = zeroed::<V>();
    let mut b0: V = zeroed::<V>();
    if frame_endpoints(o, &raw mut a0, &raw mut b0) {
        include(&raw mut b, a0);
        include(&raw mut b, b0);
        return b;
    }
    let w: *mut Json = host(plan(), o);
    if !w.is_null()
        && !get(o, c"s0".as_ptr().cast_mut()).is_null()
        && !get(o, c"s1".as_ptr().cast_mut()).is_null()
    {
        let mut q: [V; 4] = [zeroed::<V>(); 4];
        let off: V = mul(
            perp(unit(vec(w))),
            ((if (is(o, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut()) as i32) != 0 {
                (-1i32)
            } else {
                1
            }) as f64)
                * num(w, c"thickness".as_ptr().cast_mut())
                * 0.5f64,
        );
        outline(
            get(plan(), c"walls".as_ptr().cast_mut()),
            w,
            &raw mut q as *mut V,
        );
        let mut spans: *mut Range1 = null_mut::<Range1>();
        let n: i32 = region_spans(plan(), w, o, &raw mut q as *mut V, &raw mut spans);
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    include(
                        &raw mut b,
                        add(along(w, (*spans.offset(i as isize)).lo), off),
                    );
                    include(
                        &raw mut b,
                        add(along(w, (*spans.offset(i as isize)).hi), off),
                    );
                }
                i += 1;
            }
        }
        free(spans as *mut c_void);
        return b;
    }
    if !w.is_null()
        && get(o, c"n".as_ptr().cast_mut()).is_null()
        && get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        let c: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
        let r: V = mul(unit(vec(w)), num(o, c"width".as_ptr().cast_mut()) * 0.5f64);
        include(&raw mut b, sub(c, r));
        include(&raw mut b, add(c, r));
    }
    if !get(o, c"up".as_ptr().cast_mut()).is_null()
        && !get(o, c"depth".as_ptr().cast_mut()).is_null()
        && !get(o, c"a".as_ptr().cast_mut()).is_null()
    {
        let mut q: [V; 4] = [zeroed::<V>(); 4];
        ceiling_corners(o, &raw mut q as *mut V);
        {
            let mut k: i32 = 0;
            while k < 4 {
                include(&raw mut b, *(&raw mut q as *mut V).offset(k as isize));
                k += 1;
            }
        }
    }
    if !get(o, c"at".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"roomTags".as_ptr().cast_mut()), id(o)) == o
    {
        let spec: *mut Json = get(o, c"labelSpec".as_ptr().cast_mut());
        let mut pos: V = pt(o, c"at".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle10: while i < app.faces.n {
                if (*app.faces.room.offset(i as isize)).tag == o {
                    pos = (*app.faces.room.offset(i as isize)).label;
                    break 'cycle10;
                }
                i += 1;
            }
        }
        include(
            &raw mut b,
            if (flag(spec, c"absolute".as_ptr().cast_mut()) as i32) != 0 {
                xy(spec)
            } else {
                add(pos, xy(spec))
            },
        );
        return b;
    }
    if !get(o, c"x".as_ptr().cast_mut()).is_null() && !get(o, c"y".as_ptr().cast_mut()).is_null() {
        let mut corners: [V; 4] = [zeroed::<V>(); 4];
        footprint(
            xy(o),
            num(o, c"rotation".as_ptr().cast_mut()),
            num(o, c"width".as_ptr().cast_mut()),
            num(o, c"depth".as_ptr().cast_mut()),
            &raw mut corners as *mut V,
        );
        {
            let mut k: i32 = 0;
            while k < 4 {
                include(&raw mut b, *(&raw mut corners as *mut V).offset(k as isize));
                k += 1;
            }
        }
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 14]>() / size_of::<*mut i8>()) as i32)) {
            {
                let value: *mut Json =
                    get(o, *(&raw mut points as *mut *mut i8).offset(j as isize));
                if !get(value, c"x".as_ptr().cast_mut()).is_null() {
                    include(&raw mut b, xy(value));
                }
            }
            j += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(o, *(&raw mut paths as *mut *mut i8).offset(j as isize));
                {
                    let mut i: i32 = 0;
                    while i < count(a) {
                        if !get(at(a, i), c"x".as_ptr().cast_mut()).is_null() {
                            include(&raw mut b, xy(at(a, i)));
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    if !get(o, c"from".as_ptr().cast_mut()).is_null()
        && !get(o, c"to".as_ptr().cast_mut()).is_null()
    {
        let objects: *mut Json = get(plan(), c"objects".as_ptr().cast_mut());
        include(
            &raw mut b,
            xy(find_id(objects, text(o, c"from".as_ptr().cast_mut()))),
        );
        include(
            &raw mut b,
            xy(find_id(objects, text(o, c"to".as_ptr().cast_mut()))),
        );
    }
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn selection_bounds() -> Bounds {
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let a: Bounds = item_bounds(selected_at(i));
                if a.valid {
                    include(&raw mut b, a.lo);
                    include(&raw mut b, a.hi);
                }
            }
            i += 1;
        }
    }
    return b;
}

unsafe fn middle(b: Bounds) -> V {
    return mul(add(b.lo, b.hi), 0.5f64);
}

unsafe fn direction(mut p: V, t: Transform) -> V {
    if t.reflect {
        p.y = -p.y;
    }
    return rotate(
        p,
        if (t.reflect as i32) != 0 {
            (2.0f64 * t.angle)
        } else {
            t.angle
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn mapped(p: V, t: Transform) -> V {
    return add(add(t.center, t.delta), direction(sub(p, t.center), t));
}

unsafe fn transform_point(q: *mut Json, t: Transform) {
    if !get(q, c"x".as_ptr().cast_mut()).is_null() && !get(q, c"y".as_ptr().cast_mut()).is_null() {
        setxy(q, mapped(xy(q), t));
    }
}

#[no_mangle]
pub unsafe extern "C" fn transform_item(o: *mut Json, t: Transform) {
    if !o.is_null() && o == get(plan(), c"terrain".as_ptr().cast_mut()) {
        let mut per: *mut Json = site_perimeter(o);
        if !per.is_null() && per != get(o, c"perimeter".as_ptr().cast_mut()) {
            per = put(o, c"perimeter".as_ptr().cast_mut(), copy(per));
        }
        {
            let mut i: i32 = 0;
            while i < count(per) {
                transform_point(at(per, i), t);
                i += 1;
            }
        }
        return;
    }
    if !get(o, c"pts".as_ptr().cast_mut()).is_null() && !run_info(o).is_null() {
        unset(o, c"startAt".as_ptr().cast_mut());
        unset(o, c"endAt".as_ptr().cast_mut());
    }
    if !get(o, c"position".as_ptr().cast_mut()).is_null()
        && !get(o, c"target".as_ptr().cast_mut()).is_null()
    {
        let s: *mut Json = get(o, c"section".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    let key: *mut i8 = if i != 0 {
                        c"target".as_ptr().cast_mut()
                    } else {
                        c"position".as_ptr().cast_mut()
                    };
                    camera_point(
                        o,
                        key,
                        mapped(camera_xz(o, key), t),
                        num(get(o, key), c"y".as_ptr().cast_mut()),
                    );
                    transform_point(
                        get(
                            s,
                            if i != 0 {
                                c"b".as_ptr().cast_mut()
                            } else {
                                c"a".as_ptr().cast_mut()
                            },
                        ),
                        t,
                    );
                }
                i += 1;
            }
        }
        if (t.reflect as i32) != 0 && !s.is_null() {
            setnum(
                s,
                c"look".as_ptr().cast_mut(),
                -num(s, c"look".as_ptr().cast_mut()),
            );
            let notes: *mut Json = get(o, c"notes".as_ptr().cast_mut());
            {
                let mut j: i32 = 0;
                while j < count(notes) {
                    {
                        let mut k: i32 = 0;
                        while k < 2 {
                            {
                                let q: *mut Json = get(
                                    at(notes, j),
                                    if k != 0 {
                                        c"b".as_ptr().cast_mut()
                                    } else {
                                        c"a".as_ptr().cast_mut()
                                    },
                                );
                                if !q.is_null() {
                                    setnum(
                                        q,
                                        c"x".as_ptr().cast_mut(),
                                        -num(q, c"x".as_ptr().cast_mut()),
                                    );
                                }
                            }
                            k += 1;
                        }
                    }
                    j += 1;
                }
            }
        }
        unset(o, c"auto".as_ptr().cast_mut());
        return;
    }
    if !get(o, c"points".as_ptr().cast_mut()).is_null()
        && !get(o, c"speed".as_ptr().cast_mut()).is_null()
    {
        transform_point(get(o, c"focus".as_ptr().cast_mut()), t);
        if t.reflect {
            let pts0: *mut Json = get(o, c"points".as_ptr().cast_mut());
            {
                let mut j: i32 = 0;
                while j < count(pts0) {
                    {
                        let key: *mut Json = get(at(pts0, j), c"key".as_ptr().cast_mut());
                        if !get(key, c"angle".as_ptr().cast_mut()).is_null() {
                            setnum(
                                key,
                                c"angle".as_ptr().cast_mut(),
                                -num(key, c"angle".as_ptr().cast_mut()),
                            );
                        }
                    }
                    j += 1;
                }
            }
        }
    }
    let mut start: V = zeroed::<V>();
    let mut end: V = zeroed::<V>();
    if frame_endpoints(o, &raw mut start, &raw mut end) {
        frame_set_ends(o, mapped(start, t), mapped(end, t));
        let g: *mut Json = get(o, c"g".as_ptr().cast_mut());
        let x: *mut Json = at(g, 8);
        let y: *mut Json = at(g, 10);
        if !x.is_null() && !y.is_null() && (*x).kind == NUMBER && (*y).kind == NUMBER {
            let axis: V = direction(v((*x).number, (*y).number), t);
            update_number(x, axis.x);
            update_number(y, axis.y);
        }
        return;
    }
    if flag(
        get(o, c"labelSpec".as_ptr().cast_mut()),
        c"absolute".as_ptr().cast_mut(),
    ) {
        transform_point(get(o, c"labelSpec".as_ptr().cast_mut()), t);
    }
    transform_point(o, t);
    let curve: *mut Json = get(o, c"curve".as_ptr().cast_mut());
    if !curve.is_null() {
        let c: V = mapped(
            v(
                num(curve, c"cx".as_ptr().cast_mut()),
                num(curve, c"cy".as_ptr().cast_mut()),
            ),
            t,
        );
        setnum(curve, c"cx".as_ptr().cast_mut(), c.x);
        setnum(curve, c"cy".as_ptr().cast_mut(), c.y);
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 14]>() / size_of::<*mut i8>()) as i32)) {
            transform_point(
                get(o, *(&raw mut points as *mut *mut i8).offset(j as isize)),
                t,
            );
            j += 1;
        }
    }
    let leaders: *mut Json = get(o, c"leaders".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(leaders) {
            {
                let pts: *mut Json = get(at(leaders, i), c"pts".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    while k < count(pts) {
                        transform_point(at(pts, k), t);
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(o, *(&raw mut paths as *mut *mut i8).offset(j as isize));
                {
                    let mut k: i32 = 0;
                    while k < count(a) {
                        transform_point(at(a, k), t);
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    let mut cut: [*mut i8; 2] = [c"holes".as_ptr().cast_mut(), c"cutouts".as_ptr().cast_mut()];
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            {
                let holes: *mut Json = get(o, *(&raw mut cut as *mut *mut i8).offset(j as isize));
                {
                    let mut k: i32 = 0;
                    while k < count(holes) {
                        {
                            let mut ring: *mut Json = at(holes, k);
                            if (*ring).kind == OBJECT {
                                ring = get(ring, c"pts".as_ptr().cast_mut());
                            }
                            {
                                let mut m: i32 = 0;
                                while m < count(ring) {
                                    transform_point(at(ring, m), t);
                                    m += 1;
                                }
                            }
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    if !get(get(o, c"n".as_ptr().cast_mut()), c"x".as_ptr().cast_mut()).is_null() {
        setpt(
            o,
            c"n".as_ptr().cast_mut(),
            direction(pt(o, c"n".as_ptr().cast_mut()), t),
        );
    }
    if !get(get(o, c"up".as_ptr().cast_mut()), c"x".as_ptr().cast_mut()).is_null() {
        setpt(
            o,
            c"up".as_ptr().cast_mut(),
            direction(pt(o, c"up".as_ptr().cast_mut()), t),
        );
    }
    if !t.reflect && t.angle == 0.0 {
        return;
    }
    if !get(o, c"offset".as_ptr().cast_mut()).is_null()
        && !get(o, c"a".as_ptr().cast_mut()).is_null()
        && get(o, c"wallId".as_ptr().cast_mut()).is_null()
        && ((is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"linear".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"horizontal".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"vertical".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"angular".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"aligned".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        if !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        ) && !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"aligned".as_ptr().cast_mut(),
        ) {
            let axis: V = direction(dim_axis(o), t);
            setstr(
                o,
                c"kind".as_ptr().cast_mut(),
                c"linear".as_ptr().cast_mut(),
            );
            setnum(o, c"dir".as_ptr().cast_mut(), atan2(axis.y, axis.x));
        }
        let exts: *mut Json = get(o, c"exts".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(exts) {
                {
                    let seg: *mut Json = get(at(exts, i), c"seg".as_ptr().cast_mut());
                    if !get(seg, c"dx".as_ptr().cast_mut()).is_null()
                        || !get(seg, c"dy".as_ptr().cast_mut()).is_null()
                    {
                        let diff: V = direction(
                            v(
                                num(seg, c"dx".as_ptr().cast_mut()),
                                num(seg, c"dy".as_ptr().cast_mut()),
                            ),
                            t,
                        );
                        setnum(seg, c"dx".as_ptr().cast_mut(), diff.x);
                        setnum(seg, c"dy".as_ptr().cast_mut(), diff.y);
                    }
                    if !get(seg, c"angle".as_ptr().cast_mut()).is_null() {
                        setnum(
                            seg,
                            c"angle".as_ptr().cast_mut(),
                            if (t.reflect as i32) != 0 {
                                (2.0f64 * t.angle - num(seg, c"angle".as_ptr().cast_mut()))
                            } else {
                                (num(seg, c"angle".as_ptr().cast_mut()) + t.angle)
                            },
                        );
                    }
                }
                i += 1;
            }
        }
        dim_detach_auto(o);
    }
    let block: bool = !get(o, c"def".as_ptr().cast_mut()).is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null();
    let note: bool = !get(o, c"at".as_ptr().cast_mut()).is_null()
        && (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32) != 0;
    let key: *mut i8 = if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"rot".as_ptr().cast_mut()
    } else {
        (if (block as i32) != 0 || (note as i32) != 0 {
            c"angle".as_ptr().cast_mut()
        } else {
            c"rotation".as_ptr().cast_mut()
        })
    };
    let object: bool =
        (get(o, c"catalogId".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    if !get(o, key).is_null()
        || (object as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (block as i32) != 0
        || (note as i32) != 0
    {
        let angle: f64 = num(o, key);
        setnum(
            o,
            key,
            if (t.reflect as i32) != 0 {
                ((2.0f64 * t.angle - angle)
                    + (if (object as i32) != 0 {
                        3.141592653589793f64
                    } else {
                        0.0f64
                    }))
            } else {
                (angle + t.angle)
            },
        );
    }
    if t.reflect {
        if block {
            setnum(
                o,
                c"sy".as_ptr().cast_mut(),
                -number(o, c"sy".as_ptr().cast_mut(), 1.0f64),
            );
        }
        if !get(o, c"src".as_ptr().cast_mut()).is_null() && !cad_source_data(plan(), o).is_null() {
            setbool(
                o,
                c"mirrorY".as_ptr().cast_mut(),
                !flag(o, c"mirrorY".as_ptr().cast_mut()),
            );
        }
        if object {
            setbool(
                o,
                c"mirrored".as_ptr().cast_mut(),
                !flag(o, c"mirrored".as_ptr().cast_mut()),
            );
        }
        if !get(o, c"thickness".as_ptr().cast_mut()).is_null()
            && !get(o, c"a".as_ptr().cast_mut()).is_null()
            && get(o, c"n".as_ptr().cast_mut()).is_null()
        {
            setbool(
                o,
                c"reverseLayers".as_ptr().cast_mut(),
                !flag(o, c"reverseLayers".as_ptr().cast_mut()),
            );
        }
        if !get(o, c"bulge".as_ptr().cast_mut()).is_null() {
            setnum(
                o,
                c"bulge".as_ptr().cast_mut(),
                -num(o, c"bulge".as_ptr().cast_mut()),
            );
        }
        if !get(o, c"offset".as_ptr().cast_mut()).is_null()
            && get(o, c"wallId".as_ptr().cast_mut()).is_null()
            && !is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"angular".as_ptr().cast_mut(),
            )
        {
            setnum(
                o,
                c"offset".as_ptr().cast_mut(),
                -num(o, c"offset".as_ptr().cast_mut()),
            );
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn translate_body(o: *mut Json, delta: V) {
    transform_item(
        o,
        Transform {
            delta: delta,
            ..zeroed()
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn transform_roof_children(plane: *mut Json, t: Transform) {
    let p: *mut Json = plan();
    if find_id(get(p, c"roofPlanes".as_ptr().cast_mut()), id(plane)) != plane {
        return;
    }
    let mut sets: [*mut i8; 2] = [
        c"skylights".as_ptr().cast_mut(),
        c"dormers".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            {
                let list: *mut Json = get(p, *(&raw mut sets as *mut *mut i8).offset(k as isize));
                {
                    let mut i: i32 = 0;
                    while i < count(list) {
                        {
                            let child: *mut Json = at(list, i);
                            if (is(child, c"planeId".as_ptr().cast_mut(), id(plane)) as i32) != 0
                                && !selected(child)
                            {
                                transform_item(child, t);
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn transform_selection(
    delta: V,
    angle: f64,
    center: V,
    reflect: bool,
) -> bool {
    if (app.sel.is_null()
        || !(fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            (delta.x + delta.y + angle + center.x + center.y) as f64,
        ) <= 0)
        || !resolve_frame_edit())
    {
        return false;
    }
    let p: *mut Json = plan();
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let t: Transform = Transform {
        delta: delta,
        center: center,
        angle: angle,
        reflect: reflect,
    };
    let mut with_walls: bool = false;
    let mut living: V = zeroed::<V>();
    let mut area: f64 = 0.0;
    let move_label: bool = (selected(living_label()) as i32) != 0
        && (living_area(&raw mut living, &raw mut area) as i32) != 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            if find_id(walls, id(selected_at(i))) == selected_at(i) {
                with_walls = true;
                break 'cycle1;
            }
            i += 1;
        }
    }
    if ((with_walls as i32) != 0 && !shift_walls(t, null_mut::<c_void>(), null_mut::<c_void>())) {
        return false;
    }
    if with_walls {
        follow_room_walls(t);
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < selection_count() {
            {
                let mut o: *mut Json = selected_at(i);
                let w: *mut Json = if !get(o, c"n".as_ptr().cast_mut()).is_null()
                    || !get(o, c"at".as_ptr().cast_mut()).is_null()
                {
                    null_mut::<Json>()
                } else {
                    host(p, o)
                };
                if automatic_room(o) {
                    if selection_count() > 1 || (delta.x == 0.0 && delta.y == 0.0 && angle == 0.0) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    o = stored_room(room_index(o));
                    if o.is_null() {
                        return false;
                    }
                }
                if o == get(p, c"foundation".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if o == living_label() {
                    if !with_walls && (move_label as i32) != 0 {
                        translate(o, sub(mapped(living, t), living), 0, v(0.0f64, 0.0f64));
                    }
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !get(o, c"wallId".as_ptr().cast_mut()).is_null()
                    && !get(o, c"at".as_ptr().cast_mut()).is_null()
                    && !selected(host(p, o))
                {
                    unset(o, c"wallId".as_ptr().cast_mut());
                }
                if !get(o, c"baseA".as_ptr().cast_mut()).is_null()
                    && !get(o, c"outline".as_ptr().cast_mut()).is_null()
                {
                    if !with_walls {
                        mark_plane(p, o);
                    }
                    transform_roof_children(o, t);
                }
                if !w.is_null() {
                    if !selected(w) {
                        let q: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
                        if !translate(o, sub(mapped(q, t), q), 0, v(0.0f64, 0.0f64)) {
                            return false;
                        }
                    }
                } else if !get(o, c"at".as_ptr().cast_mut()).is_null()
                    && selection_count() == 1
                    && find_id(get(p, c"roomTags".as_ptr().cast_mut()), id(o)) == o
                {
                    move_room_label(o, o, delta);
                    let spec: *mut Json = get(o, c"labelSpec".as_ptr().cast_mut());
                    if angle != 0.0 {
                        setnum(
                            spec,
                            c"angle".as_ptr().cast_mut(),
                            num(spec, c"angle".as_ptr().cast_mut())
                                + (angle * 180.0f64) / 3.141592653589793f64,
                        );
                    }
                } else {
                    if (with_walls as i32) != 0
                        && !get(o, c"a".as_ptr().cast_mut()).is_null()
                        && !get(o, c"thickness".as_ptr().cast_mut()).is_null()
                        && find_id(walls, id(o)) == o
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    transform_item(o, t);
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                let w: *mut Json = host(p, o);
                if w.is_null() || !here(w) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if num(o, c"offset".as_ptr().cast_mut())
                    < num(o, c"width".as_ptr().cast_mut()) * 0.5f64 - 0.01f64
                    || num(o, c"offset".as_ptr().cast_mut())
                        + num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                        > length(vec(w)) + 0.01f64
                {
                    return false;
                }
                if (reflect as i32) != 0 && (selected(w) as i32) != 0 {
                    flip_opening(o, c"swingRight".as_ptr().cast_mut(), false);
                }
            }
            i += 1;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn apply_transform(delta: V, angle: f64, copies: i32) -> bool {
    let b: Bounds = selection_bounds();
    if !b.valid || copies < 0 || copies > 200 {
        return false;
    }
    let center: V = middle(b);
    if copies == 0 {
        return transform_selection(delta, angle, center, false);
    }
    let clip: *mut Json = app.clipboard;
    app.clipboard = selection_clip(false);
    if app.clipboard.is_null() {
        app.clipboard = clip;
        return false;
    }
    let mut resources: [*mut i8; 7] = [
        c"textures".as_ptr().cast_mut(),
        c"customMaterials".as_ptr().cast_mut(),
        c"cadBlockDefs".as_ptr().cast_mut(),
        c"cadData".as_ptr().cast_mut(),
        c"userLayers".as_ptr().cast_mut(),
        c"wallTypes".as_ptr().cast_mut(),
        c"settings".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            unset(
                app.clipboard,
                *(&raw mut resources as *mut *mut i8).offset(i as isize),
            );
            i += 1;
        }
    }
    let mut total: i32 = 0;
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while !object_group_name(i).is_null() {
            n += count(get(app.clipboard, object_group_name(i)));
            i += 1;
        }
    }
    let mut ok: bool = (n > 0
        && n * copies <= ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1);
    let payload: *mut i8 = encode(app.clipboard);
    if payload.is_null()
        || strlen(payload) * (copies as usize) > (((32u32 * 1024u32 * 1024u32) as u64) as usize)
    {
        ok = false;
    }
    free(payload as *mut c_void);
    let created: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        (((((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1) as usize)
            * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    {
        let mut i: i32 = 1;
        while ((ok as i32) != 0 && i <= copies) {
            {
                let shift: V = mul(delta, i as f64);
                ok = paste_copy(shift);
                if (ok as i32) != 0 && angle != 0.0 {
                    let t: Transform = Transform {
                        delta: v(0.0f64, 0.0f64),
                        center: add(center, shift),
                        angle: angle * (i as f64),
                        reflect: false,
                    };
                    {
                        let mut k: i32 = 0;
                        while k < selection_count() {
                            {
                                let o: *mut Json = selected_at(k);
                                if get(o, c"wallId".as_ptr().cast_mut()).is_null()
                                    || !get(o, c"n".as_ptr().cast_mut()).is_null()
                                    || !get(o, c"at".as_ptr().cast_mut()).is_null()
                                {
                                    transform_item(o, t);
                                }
                            }
                            k += 1;
                        }
                    }
                }
                {
                    let mut k: i32 = 0;
                    while ((ok as i32) != 0 && k < selection_count()) {
                        {
                            if (total
                                >= ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>())
                                    as i32)
                                    + 1)
                            {
                                ok = false;
                            } else {
                                (*created.offset({
                                    let place = &raw mut total;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = selected_at(k);
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(app.clipboard);
    app.clipboard = clip;
    if (ok as i32) != 0 && total > 0 {
        select_one(*created.offset(0isize));
        {
            let mut i: i32 = 1;
            while i < total {
                (*(&raw mut app.others as *mut *mut Json).offset({
                    let place = &raw mut app.others_count;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *created.offset(i as isize);
                i += 1;
            }
        }
        merge_pasted_walls();
    }
    free(created as *mut c_void);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Position {
    pub o: *mut Json,
    pub coordinate: f64,
}
unsafe extern "C" fn sort_position(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Position = x as *mut Position;
    let b: *mut Position = y as *mut Position;
    return ((((*a).coordinate > (*b).coordinate) as i32)
        - (((*a).coordinate < (*b).coordinate) as i32));
}

#[no_mangle]
pub unsafe extern "C" fn align_items(how: i32) -> bool {
    let n: i32 = selection_count();
    if n < 2 || how < 0 || how > 7 {
        return false;
    }
    let b: Bounds = selection_bounds();
    let positions: *mut Position =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<Position>())) as *mut Position);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let o: *mut Json = selected_at(i);
                let r: Bounds = item_bounds(o);
                if !r.valid {
                    free(positions as *mut c_void);
                    return false;
                }
                let c: V = middle(r);
                let mut values: [f64; 8] = [r.lo.x, r.hi.x, r.lo.y, r.hi.y, c.x, c.y, c.x, c.y];
                (*positions.offset(i as isize)) = Position {
                    o: o,
                    coordinate: *(&raw mut values as *mut f64).offset(how as isize),
                };
            }
            i += 1;
        }
    }
    if how >= 6 {
        qsort(
            positions as *mut c_void,
            n as usize,
            size_of::<Position>(),
            sort_position as *mut c_void,
        );
    }
    let c: V = middle(b);
    let mut target: [f64; 6] = [b.lo.x, b.hi.x, b.lo.y, b.hi.y, c.x, c.y];
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        while (i < n && (ok as i32) != 0) {
            {
                let goal: f64 = (if how < 6 {
                    (*(&raw mut target as *mut f64).offset(how as isize))
                } else {
                    ((*positions.offset(0isize)).coordinate
                        + (((*positions.offset((n - 1) as isize)).coordinate
                            - (*positions.offset(0isize)).coordinate)
                            * (i as f64))
                            / ((n - 1) as f64))
                });
                let d: f64 = goal - (*positions.offset(i as isize)).coordinate;
                let x: bool = how < 2 || how == 4 || how == 6;
                if fabs(d) > 1e-07f64 {
                    ok = translate(
                        (*positions.offset(i as isize)).o,
                        if (x as i32) != 0 {
                            v(d, 0.0f64)
                        } else {
                            v(0.0f64, d)
                        },
                        0,
                        v(0.0f64, 0.0f64),
                    );
                }
            }
            i += 1;
        }
    }
    free(positions as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn edit_hint() -> *mut u16 {
    'cases1: {
        match app.edit_mode {
            LAYER_PICK => {
                return wide_ptr!("Pick the source layer from an object");
            }
            LAYER_PAINT => {
                static mut hint: [u16; 384] = unsafe { [0; 384] };
                let mut name: [u16; 256] = [0; 256];
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    if (*(&raw mut app.picked_layer as *mut i8) as i32) != 0 {
                        layer_display_name(&raw mut app.picked_layer as *mut i8)
                    } else {
                        c"Default layer".as_ptr().cast_mut()
                    },
                );
                swprintf(
                    &raw mut hint as *mut u16,
                    (((size_of::<[u16; 384]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("Click objects to move them to %ls. Esc finishes"),
                    &raw mut name as *mut u16,
                );
                return &raw mut hint as *mut u16;
            }
            ADD_BREAK => {
                return wide_ptr!("Click the point to insert a break");
            }
            POSITION_PASTE => {
                return wide_ptr!("Click the new center for the copy. Esc finishes");
            }
            POINT_MOVE => {
                return if app.edit_step != 0 {
                    wide_ptr!("Click the destination")
                } else {
                    wide_ptr!("Click a reference point to move from")
                };
            }
            CENTER_ITEM => {
                return wide_ptr!("Click a wall to center the selection along it");
            }
            PARALLEL_ITEM => {
                return wide_ptr!("Click a wall or line to make the selection parallel");
            }
            REFLECT_ITEM => {
                return wide_ptr!("Click a wall or line to reflect across");
            }
            ZOOM_REGION => {
                return wide_ptr!(
                    "Drag a box or click a point to zoom in. Esc returns to the previous tool"
                );
            }
            PAN_TOOL => {
                return wide_ptr!("Drag to pan. Esc finishes");
            }
            _ => {
                return wide_ptr!("Select Objects");
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn hover_paste(p: V, ctrl: bool, suspend: bool) {
    let snapped: V = snap_position(p, false, ctrl, suspend, false);
    let mut delta: V = sub(snapped, middle(app.paste.box_));
    if !ctrl && (option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0 {
        let grid: f64 = clamp(
            number(
                app.prefs,
                c"grid".as_ptr().cast_mut(),
                if units(plan()) >= MM {
                    (10.0f64 / 25.4f64)
                } else {
                    1.0f64
                },
            ),
            0.001f64,
            12000.0f64,
        );
        delta = mul(
            v(
                floor(delta.x / grid + 0.5f64),
                floor(delta.y / grid + 0.5f64),
            ),
            grid,
        );
    }
    app.paste.delta = delta;
    app.paste.placed = true;
}

unsafe fn center_on_wall(w: *mut Json, p: V) {
    let axis: V = unit(vec(w));
    let along0: f64 = dot(sub(p, pt(w, c"a".as_ptr().cast_mut())), axis);
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    wall_stretch(plan(), w, along0 + 1e-06f64, &raw mut lo, &raw mut hi);
    let target: f64 = (lo + hi) / 2.0f64;
    let n: i32 = selection_count();
    let mut others: i32 = 0;
    if n == 0 {
        return;
    }
    let saved: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        ((n as usize) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    {
        let mut i: i32 = 0;
        while i < n {
            (*saved.offset(i as isize)) = selected_at(i);
            i += 1;
        }
    }
    let mut ok: bool = true;
    let mut edited: bool = false;
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                let o: *mut Json = *saved.offset(i as isize);
                if item_locked(o) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !get(o, c"wallId".as_ptr().cast_mut()).is_null()
                    && !get(o, c"offset".as_ptr().cast_mut()).is_null()
                    && !get(o, c"width".as_ptr().cast_mut()).is_null()
                {
                    if host(plan(), o) == w
                        && num(o, c"offset".as_ptr().cast_mut()) >= lo
                        && num(o, c"offset".as_ptr().cast_mut()) <= hi
                    {
                        ok = place_opening(plan(), w, o, target);
                        if !ok {
                            break 'cycle2;
                        }
                        edited = true;
                    }
                } else {
                    if others != 0 {
                        (*(&raw mut app.others as *mut *mut Json).offset((others - 1) as isize)) =
                            o;
                    } else {
                        app.sel = o;
                    }
                    others += 1;
                }
            }
            i += 1;
        }
    }
    if (ok as i32) != 0 && others != 0 {
        app.others_count = others - 1;
        let b: Bounds = selection_bounds();
        if b.valid {
            let shift: f64 = target - dot(sub(middle(b), pt(w, c"a".as_ptr().cast_mut())), axis);
            ok = transform_selection(mul(axis, shift), 0.0f64, middle(b), false);
            edited = true;
        }
    }
    app.sel = *saved.offset(0isize);
    app.others_count = n - 1;
    if n > 1 {
        memcpy(
            (&raw mut app.others as *mut *mut Json) as *mut c_void,
            saved.offset(1isize) as *mut c_void,
            (((n - 1) as usize) * size_of::<*mut Json>()),
        );
    }
    free(saved as *mut c_void);
    edit_mode(0);
    if (edited as i32) != 0 || !ok {
        changed(ok);
    }
}

#[no_mangle]
pub unsafe extern "C" fn edit_click(p: V) -> bool {
    let mode: i32 = app.edit_mode;
    if mode == 0 || mode == PAN_TOOL || mode == ZOOM_REGION {
        return false;
    }
    if mode == POSITION_PASTE {
        hover_paste(
            p,
            (app.press_keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
        );
        let shift: V = app.paste.delta;
        edit_mode(0);
        if !app.clipboard.is_null() {
            snprintf(
                &raw mut app.action as *mut i8,
                size_of::<[i8; 128]>(),
                c"Paste".as_ptr().cast_mut(),
            );
            changed(paste_selection(shift));
        }
        return true;
    }
    let mut o: *mut Json = pick(p);
    let mut ok: bool = true;
    if mode == LAYER_PICK {
        if !o.is_null() {
            snprintf(
                &raw mut app.picked_layer as *mut i8,
                size_of::<[i8; 512]>(),
                c"%s".as_ptr().cast_mut(),
                object_layer(plan(), o, default_layer(o)),
            );
            edit_mode(LAYER_PAINT);
        }
        return true;
    }
    if mode == LAYER_PAINT {
        if !o.is_null() && !item_locked(o) {
            let dest: *mut i8 = if (*(&raw mut app.picked_layer as *mut i8) as i32) != 0 {
                (&raw mut app.picked_layer as *mut i8)
            } else {
                default_layer(o)
            };
            if strcmp(object_layer(plan(), o, default_layer(o)), dest) == 0 {
                return true;
            }
            assign_layer(o, &raw mut app.picked_layer as *mut i8);
            clear_locked_selection();
            changed(true);
        }
        return true;
    }
    if mode == CENTER_ITEM {
        let w: *mut Json =
            nearest_wall(p, 24.0f64 / fmax(0.002f64, tool_zoom()), null_mut::<Json>());
        if !w.is_null() {
            center_on_wall(w, p);
        }
        return true;
    }
    if mode == ADD_BREAK {
        if o.is_null() {
            o = app.sel;
        }
        if o.is_null()
            || (item_locked(o) as i32) != 0
            || !object_visible(plan(), o, default_layer(o), false)
        {
            return true;
        }
        if !get(o, c"thickness".as_ptr().cast_mut()).is_null()
            && !get(o, c"a".as_ptr().cast_mut()).is_null()
            && get(o, c"n".as_ptr().cast_mut()).is_null()
        {
            ok = split_wall(plan(), o, p);
        } else {
            let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
            if (count(pts) < 2
                || (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0)
            {
                return true;
            }
            let mut index: i32 = -1i32;
            let mut best: f64 = 1000000000000.0f64;
            let mut at0: V = zeroed::<V>();
            {
                let mut i: i32 = 1;
                while (i < count(pts)
                    + (if (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0 {
                        1
                    } else {
                        0
                    }))
                {
                    {
                        let a: V = xy(at(pts, i - 1));
                        let b: V = xy(at(pts, i % count(pts)));
                        let q: V = closest(p, a, b);
                        if dist(p, q) < best && dist(a, q) > 0.001f64 && dist(b, q) > 0.001f64 {
                            index = i;
                            best = dist(p, q);
                            at0 = q;
                        }
                    }
                    i += 1;
                }
            }
            if index < 0 {
                return true;
            }
            let vertex: *mut Json = push(pts, point(at0));
            let n: i32 = count(pts) - index - 1;
            memmove(
                (*pts).child.offset(index as isize).offset(1isize) as *mut c_void,
                (*pts).child.offset(index as isize) as *mut c_void,
                ((n as usize) * size_of::<*mut Json>()),
            );
            (*(*pts).child.offset(index as isize)) = vertex;
            if is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
                setstr(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"polyline".as_ptr().cast_mut(),
                );
            }
            unset(o, c"rect".as_ptr().cast_mut());
            unset(o, c"box".as_ptr().cast_mut());
        }
    } else if mode == POINT_MOVE {
        if app.edit_step == 0 {
            app.edit_start = p;
            app.edit_step = 1;
            update_ui();
            return true;
        }
        ok = transform_selection(sub(p, app.edit_start), 0.0f64, v(0.0f64, 0.0f64), false);
    } else {
        if get(o, c"a".as_ptr().cast_mut()).is_null() || get(o, c"b".as_ptr().cast_mut()).is_null()
        {
            o = nearest_wall(
                p,
                24.0f64 / tool_zoom(),
                if mode == PARALLEL_ITEM {
                    app.sel
                } else {
                    null_mut::<Json>()
                },
            );
        }
        if o.is_null() || (mode == PARALLEL_ITEM && o == app.sel) {
            return true;
        }
        let a: V = pt(o, c"a".as_ptr().cast_mut());
        let b: V = pt(o, c"b".as_ptr().cast_mut());
        let axis: V = unit(sub(b, a));
        let center: V = middle(selection_bounds());
        let theta: f64 = atan2(axis.y, axis.x);
        if mode == REFLECT_ITEM {
            ok = transform_selection(v(0.0f64, 0.0f64), theta, a, true);
        } else if mode == PARALLEL_ITEM {
            let u: V = vec(app.sel);
            let r: f64 = if !get(app.sel, c"a".as_ptr().cast_mut()).is_null() {
                atan2(u.y, u.x)
            } else {
                num(app.sel, c"rotation".as_ptr().cast_mut())
            };
            let turn: f64 = (theta - r)
                + floor((r - theta) / (3.141592653589793f64 / 2.0f64) + 0.5f64)
                    * (3.141592653589793f64 / 2.0f64);
            if fabs(turn) < 1e-06f64 {
                edit_mode(0);
                return true;
            }
            ok = transform_selection(v(0.0f64, 0.0f64), turn, center, false);
        } else {
            return false;
        }
    }
    edit_mode(0);
    changed(ok);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn can_rotate_items() -> bool {
    let label: *mut Json = living_label();
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                if o.is_null()
                    || (*o).kind != OBJECT
                    || o == label
                    || o == get(plan(), c"foundation".as_ptr().cast_mut())
                    || !get(o, c"planeId".as_ptr().cast_mut()).is_null()
                    || !get(o, c"scheduleId".as_ptr().cast_mut()).is_null()
                    || (!get(o, c"wallId".as_ptr().cast_mut()).is_null()
                        && get(o, c"n".as_ptr().cast_mut()).is_null()
                        && get(o, c"at".as_ptr().cast_mut()).is_null())
                    || ((*text(o, c"from".as_ptr().cast_mut()) as i32) != 0
                        && (*text(o, c"to".as_ptr().cast_mut()) as i32) != 0)
                    || !solar_source(o).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TransformOptions {
    pub rotate: bool,
    pub copy: bool,
}
unsafe extern "C" fn transform_changes(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let allowed: *mut TransformOptions = context as *mut TransformOptions;
    let mut steps: [*mut i8; 3] = [
        c"_turn90".as_ptr().cast_mut(),
        c"_turn180".as_ptr().cast_mut(),
        c"_turn270".as_ptr().cast_mut(),
    ];
    enable_inspector_field(h, c"angle".as_ptr().cast_mut(), (*allowed).rotate);
    enable_inspector_field(h, c"copies".as_ptr().cast_mut(), (*allowed).copy);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                enable_inspector_field(
                    h,
                    *(&raw mut steps as *mut *mut i8).offset(i as isize),
                    (*allowed).rotate,
                );
                if ((*allowed).rotate as i32) != 0
                    && (flag(
                        changes,
                        *(&raw mut steps as *mut *mut i8).offset(i as isize),
                    ) as i32)
                        != 0
                {
                    setnum(
                        changes,
                        c"angle".as_ptr().cast_mut(),
                        (((i + 1) as f64) * 3.141592653589793f64) / 2.0f64,
                    );
                    refresh_inspector_field(h, c"angle".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
}

unsafe fn transform_dialog() {
    let mut f: [Setting; 8] = [
        Setting {
            page: wide_ptr!("Transform"),
            path: c"dx".as_ptr().cast_mut(),
            label: wide_ptr!("Move horizontally"),
            type_: DISTANCE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"dy".as_ptr().cast_mut(),
            label: wide_ptr!("Move vertically"),
            type_: DISTANCE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"angle".as_ptr().cast_mut(),
            label: wide_ptr!("Clockwise angle (degrees)"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -36000i32 as f64,
            max: 36000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"copies".as_ptr().cast_mut(),
            label: wide_ptr!("Copies (0 moves selection)"),
            type_: INTEGER,
            initial: 0.0f64,
            min: 0.0f64,
            max: 200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"_turn90".as_ptr().cast_mut(),
            label: wide_ptr!("Quarter turn"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"90\xc2\xb0".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"_turn180".as_ptr().cast_mut(),
            label: wide_ptr!("Half turn"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"180\xc2\xb0".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"_turn270".as_ptr().cast_mut(),
            label: wide_ptr!("Three-quarter turn"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"270\xc2\xb0".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"_note".as_ptr().cast_mut(),
            label: wide_ptr!("Each copy starts from"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"The previous copy's position and angle"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
    ];
    let data: *mut Json = node(OBJECT);
    let mut allowed: TransformOptions = TransformOptions {
        rotate: can_rotate_items(),
        copy: can_copy_items(COPY_ITEM),
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Transform and Replicate"),
        target: data,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 8]>() / size_of::<Setting>()) as i32),
        ..zeroed()
    };
    ui.context = &raw mut allowed as *mut c_void;
    ui.on_edit = transform_changes as *mut c_void;
    if inspect_settings(&raw mut ui) {
        let n: i32 = if (allowed.copy as i32) != 0 {
            (num(data, c"copies".as_ptr().cast_mut()) as i32)
        } else {
            0
        };
        let angle: f64 = if (allowed.rotate as i32) != 0 {
            num(data, c"angle".as_ptr().cast_mut())
        } else {
            0.0f64
        };
        let delta: V = v(
            num(data, c"dx".as_ptr().cast_mut()),
            num(data, c"dy".as_ptr().cast_mut()),
        );
        if n != 0 && n * selection_count() > 4096 {
            notice(wide_ptr!(
                "Use fewer copies. The resulting selection can contain up to 4,096 items."
            ));
        } else if n != 0 || angle != 0.0 || delta.x != 0.0 || delta.y != 0.0 {
            changed(apply_transform(delta, angle, n));
        }
    }
    drop(data);
}

#[no_mangle]
pub unsafe extern "C" fn selection_command(cmd: i32) -> bool {
    'cases1: {
        match cmd {
            NEXT_HIT => {
                if selection_count() != 1 {
                    return true;
                }
                let next_hit: *mut Json = pick_next(
                    if (app.have_click as i32) != 0 {
                        app.last_click
                    } else {
                        app.mouse
                    },
                    app.sel,
                );
                if !next_hit.is_null() {
                    select_one(next_hit);
                }
                update_ui();
                redraw();
            }
            ZOOM_REGION | PAN_TOOL | LAYER_PICK => {
                edit_mode(cmd);
            }
            ALIGN_ITEMS => {
                if selection_count() < 2 {
                    notice(wide_ptr!("Select two or more objects."));
                    return true;
                }
                let mut names: [*mut i8; 8] = [
                    c"Align left edges".as_ptr().cast_mut(),
                    c"Align right edges".as_ptr().cast_mut(),
                    c"Align top edges".as_ptr().cast_mut(),
                    c"Align bottom edges".as_ptr().cast_mut(),
                    c"Center horizontally".as_ptr().cast_mut(),
                    c"Center vertically".as_ptr().cast_mut(),
                    c"Distribute horizontally".as_ptr().cast_mut(),
                    c"Distribute vertically".as_ptr().cast_mut(),
                ];
                let rows: *mut Json = node(ARRAY);
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                        list_row(
                            rows,
                            *(&raw mut names as *mut *mut i8).offset(i as isize),
                            c"".as_ptr().cast_mut(),
                        );
                        i += 1;
                    }
                }
                let n: i32 = choose_item(
                    null_mut::<c_void>(),
                    wide_ptr!("Align and Distribute"),
                    rows,
                    0,
                    wide_ptr!("Apply"),
                );
                drop(rows);
                if n >= 0 {
                    changed(align_items(n));
                }
                break 'cases1;
            }
            TRANSFORM => {
                if !app.sel.is_null()
                    && (selection_count() > 1
                        || app.sel != get(plan(), c"foundation".as_ptr().cast_mut()))
                {
                    transform_dialog();
                }
            }
            COPY_IN_PLACE => {
                if (can_copy_items(COPY_IN_PLACE) as i32) != 0
                    && (copy_selection(false) as i32) != 0
                {
                    changed(paste_selection(v(0.0f64, 0.0f64)));
                }
            }
            DUPLICATE_ITEM => {
                if can_copy_items(COPY_ITEM) {
                    changed(apply_transform(v(24.0f64, 24.0f64), 0.0f64, 1));
                }
            }
            PASTE_HOLD => {
                if app.edit_mode == POSITION_PASTE {
                    edit_mode(0);
                }
                if !app.clipboard.is_null() {
                    changed(paste_selection(v(0.0f64, 0.0f64)));
                }
            }
            MULTIPLE_COPY | COPY_POSITION => {
                if !app.sel.is_null() {
                    let next: i32 = if app.copy_mode == cmd { 0 } else { cmd };
                    set_tool(SELECT_TOOL);
                    app.copy_mode = next;
                    update_ui();
                    redraw();
                }
            }
            POSITION_PASTE => {
                if !app.clipboard.is_null() {
                    edit_mode(POSITION_PASTE);
                }
            }
            POINT_MOVE | CENTER_ITEM | PARALLEL_ITEM | REFLECT_ITEM | ADD_BREAK => {
                if !app.sel.is_null() || cmd == ADD_BREAK {
                    edit_mode(cmd);
                }
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn open_edit_path(o: *mut Json) -> bool {
    if !get(o, c"points".as_ptr().cast_mut()).is_null()
        && !get(o, c"speed".as_ptr().cast_mut()).is_null()
    {
        return !flag(o, c"closed".as_ptr().cast_mut());
    }
    if !o.is_null()
        && (is(o, c"kind".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut()) as i32) != 0
    {
        return true;
    }
    if !o.is_null()
        && !get(o, c"pts".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"cadShapes".as_ptr().cast_mut()) == 0
    {
        return !flag(o, c"closed".as_ptr().cast_mut());
    }
    if site_is_open(o) {
        return true;
    }
    return !o.is_null()
        && !flag(o, c"closed".as_ptr().cast_mut())
        && (strcmp(
            entity_group(plan(), o),
            c"moldingPolylines".as_ptr().cast_mut(),
        ) == 0
            || strcmp(entity_group(plan(), o), c"mepRuns".as_ptr().cast_mut()) == 0);
}

#[no_mangle]
pub unsafe extern "C" fn editable_ring(o: *mut Json) -> *mut Json {
    if !get(o, c"baseA".as_ptr().cast_mut()).is_null()
        && get(o, c"dormerId".as_ptr().cast_mut()).is_null()
        && !get(o, c"outline".as_ptr().cast_mut()).is_null()
        && count(get(o, c"outline".as_ptr().cast_mut())) >= 3
        && count(get(o, c"outline".as_ptr().cast_mut())) <= 2048
    {
        return get(o, c"outline".as_ptr().cast_mut());
    }
    if !get(o, c"speed".as_ptr().cast_mut()).is_null()
        && count(get(o, c"points".as_ptr().cast_mut())) >= 2
        && count(get(o, c"points".as_ptr().cast_mut())) <= 4096
    {
        return get(o, c"points".as_ptr().cast_mut());
    }
    let pts: *mut Json = if !o.is_null() && o == get(plan(), c"terrain".as_ptr().cast_mut()) {
        site_perimeter(o)
    } else {
        get(o, c"pts".as_ptr().cast_mut())
    };
    if (count(pts) >= 2
        && count(pts) <= 2048
        && ((is(o, c"kind".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut()) as i32) != 0
            || (is(o, c"kind".as_ptr().cast_mut(), c"cloud".as_ptr().cast_mut()) as i32) != 0))
    {
        return pts;
    }
    if count(pts) >= 2
        && count(pts) <= 2048
        && strcmp(entity_group(plan(), o), c"cadShapes".as_ptr().cast_mut()) == 0
    {
        return pts;
    }
    if (count(pts) >= 2 && count(pts) <= 2048 && (site_is_path(o) as i32) != 0) {
        return pts;
    }
    if count(pts) >= 2
        && count(pts) <= 2048
        && (strcmp(
            entity_group(plan(), o),
            c"moldingPolylines".as_ptr().cast_mut(),
        ) == 0
            || strcmp(entity_group(plan(), o), c"mepRuns".as_ptr().cast_mut()) == 0)
    {
        return pts;
    }
    if count(pts) < 3 || count(pts) > 2048 {
        return null_mut::<Json>();
    }
    let group: *mut i8 = entity_group(plan(), o);
    return (if strcmp(group, c"countertops".as_ptr().cast_mut()) == 0
        || strcmp(group, c"slabs".as_ptr().cast_mut()) == 0
        || (strcmp(group, c"cadShapes".as_ptr().cast_mut()) == 0
            && (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
            && (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"polyline".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        pts
    } else {
        null_mut::<Json>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn ring_grip(pts: *mut Json, q: V) -> i32 {
    if count(pts) == 0 {
        return 0;
    }
    let spacing: i32 = if !run_info(app.sel).is_null() {
        36
    } else {
        (if (site_is_path(app.sel) as i32) != 0 {
            28
        } else {
            22
        })
    };
    let open: bool = open_edit_path(app.sel);
    {
        let mut mid: i32 = 0;
        while mid < 2 {
            {
                let mut i: i32 = 0;
                'cycle2: while i < count(pts) {
                    {
                        let p: V = xy(at(pts, i));
                        let next: V = xy(at(pts, (i + 1) % count(pts)));
                        if mid != 0 && i + 1 == count(pts) && (open as i32) != 0 {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        if mid != 0
                            && ((is(
                                app.sel,
                                c"kind".as_ptr().cast_mut(),
                                c"arc".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                || (is(
                                    app.sel,
                                    c"kind".as_ptr().cast_mut(),
                                    c"line".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                || (is(
                                    app.sel,
                                    c"kind".as_ptr().cast_mut(),
                                    c"spline".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0)
                            && (cad_selected(app.sel) as i32) != 0
                        {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        if (mid != 0 && dist(p, next) * tool_zoom() < (spacing as f64)) {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        let center: V = if mid != 0 {
                            mul(add(p, next), 0.5f64)
                        } else {
                            p
                        };
                        if (dist(q, center) * tool_zoom()
                            < ((handle_radius() + (if mid != 0 { 2 } else { 4 })) as f64))
                        {
                            return 100 + 2 * i + mid;
                        }
                    }
                    i += 1;
                }
            }
            mid += 1;
        }
    }
    return 0;
}

#[no_mangle]
pub unsafe extern "C" fn edit_ring_vertex(o: *mut Json, handle: i32, dest: V) -> bool {
    let pts: *mut Json = editable_ring(o);
    let i: i32 = (handle - 100) / 2;
    let split: bool = (handle % 2) != 0;
    if (handle < 100
        || i >= count(pts)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (dest.x + dest.y) as f64) <= 0))
    {
        return false;
    }
    if !run_info(o).is_null() {
        return edit_run_handle(o, handle, app.start, dest, app.drag_ctrl);
    }
    let edited: *mut Json = copy(pts);
    if split {
        let vertex: *mut Json = push(edited, point(dest));
        memmove(
            (*edited).child.offset(i as isize).offset(2isize) as *mut c_void,
            (*edited).child.offset(i as isize).offset(1isize) as *mut c_void,
            (((count(pts) as usize) - (i as usize) - 1usize) * size_of::<*mut Json>()),
        );
        (*(*edited).child.offset((i + 1) as isize)) = vertex;
    } else {
        setxy(at(edited, i), dest);
    }
    let open: bool = open_edit_path(o);
    if !get(o, c"speed".as_ptr().cast_mut()).is_null()
        && !get(o, c"points".as_ptr().cast_mut()).is_null()
    {
        if ((open as i32) != 0 && (split as i32) != 0 && i + 1 == count(pts))
            || count(edited) > 4096
        {
            drop(edited);
            return false;
        }
        {
            let mut k: i32 = if (open as i32) != 0 { 1 } else { 0 };
            while k < count(edited) {
                if dist(
                    xy(at(edited, k)),
                    xy(at(
                        edited,
                        if k != 0 { (k - 1) } else { (count(edited) - 1) },
                    )),
                ) < 0.5f64
                {
                    drop(edited);
                    return false;
                }
                k += 1;
            }
        }
        put(o, c"points".as_ptr().cast_mut(), edited);
        return true;
    }
    if strcmp(entity_group(plan(), o), c"cadShapes".as_ptr().cast_mut()) == 0 {
        if (split as i32) != 0
            && (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0
        {
            drop(edited);
            return false;
        }
        if is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
            let mut c: V = zeroed::<V>();
            let mut sweep: f64 = 0.0;
            if !arc_geometry(
                xy(at(edited, 0)),
                xy(at(edited, 1)),
                xy(at(edited, 2)),
                &raw mut c,
                &raw mut sweep,
            ) {
                drop(edited);
                return false;
            }
        }
        if (open as i32) != 0 && (split as i32) != 0 && i == count(pts) - 1 {
            drop(edited);
            return false;
        }
        if (is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
            && (split as i32) != 0
        {
            setstr(
                o,
                c"kind".as_ptr().cast_mut(),
                c"polyline".as_ptr().cast_mut(),
            );
        }
        unset(o, c"box".as_ptr().cast_mut());
        unset(o, c"rect".as_ptr().cast_mut());
        put(o, c"pts".as_ptr().cast_mut(), edited);
        return true;
    }
    if open {
        if (split as i32) != 0 && i + 1 == count(pts) {
            drop(edited);
            return false;
        }
        {
            let mut j: i32 = 1;
            while j < count(edited) {
                if dist(xy(at(edited, j)), xy(at(edited, j - 1))) < 0.05f64 {
                    drop(edited);
                    return false;
                }
                j += 1;
            }
        }
    }
    let clockwise: bool = !open && polygon_signed_area(edited) < 0.0f64;
    if !open && !normalize_outline(edited) {
        drop(edited);
        return false;
    }
    if clockwise {
        {
            let mut j: i32 = 0;
            while j < count(edited) / 2 {
                {
                    let k: i32 = count(edited) - 1 - j;
                    let temp: *mut Json = at(edited, j);
                    (*(*edited).child.offset(j as isize)) = at(edited, k);
                    (*(*edited).child.offset(k as isize)) = temp;
                }
                j += 1;
            }
        }
    }
    if split {
        let ends: *mut Json = get(
            o,
            if strcmp(
                entity_group(plan(), o),
                c"moldingPolylines".as_ptr().cast_mut(),
            ) == 0
            {
                c"skip".as_ptr().cast_mut()
            } else {
                c"waterfall".as_ptr().cast_mut()
            },
        );
        let mut duplicate: bool = false;
        {
            let mut j: i32 = 0;
            'cycle4: while j < count(ends) {
                {
                    let value: *mut Json = at(ends, j);
                    if (*value).kind != NUMBER {
                        {
                            j += 1;
                            continue 'cycle4;
                        }
                    }
                    if (*value).number > (i as f64) {
                        update_number(value, (*value).number + 1.0f64);
                    } else if (*value).number == (i as f64) {
                        duplicate = true;
                    }
                }
                j += 1;
            }
        }
        if duplicate {
            push_number(ends, (i + 1) as f64);
        }
    }
    if pts == get(o, c"outline".as_ptr().cast_mut()) {
        mark_plane(plan(), o);
        put(o, c"outline".as_ptr().cast_mut(), edited);
    } else {
        put(
            o,
            if o == get(plan(), c"terrain".as_ptr().cast_mut()) {
                c"perimeter".as_ptr().cast_mut()
            } else {
                c"pts".as_ptr().cast_mut()
            },
            edited,
        );
    }
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Subject {
    pub kind: *mut i8,
    pub exterior: bool,
    pub copy: bool,
    pub move_: bool,
    pub reflect: bool,
}
#[no_mangle]
pub unsafe extern "C" fn roof_edge(w: *mut Json, offset: f64, outside: *mut V) -> bool {
    if w.is_null() || !here(w) {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < app.faces.edges {
            {
                let e: Stretch = *app.faces.edge.offset(i as isize);
                if e.wall != w {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if offset >= 0.0f64 {
                    let q: V = along(w, offset);
                    if dist(q, closest(q, e.a, e.b)) > 0.01f64 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                let left: bool = e.left >= 0
                    && (building_room(plan(), app.faces.room.offset(e.left as isize)) as i32) != 0;
                let right: bool = e.right >= 0
                    && (building_room(plan(), app.faces.room.offset(e.right as isize)) as i32) != 0;
                if (left as i32) != (right as i32) {
                    if !outside.is_null() {
                        (*outside) = mul(
                            perp(unit(sub(e.b, e.a))),
                            (if (left as i32) != 0 { (-1i32) } else { 1 }) as f64,
                        );
                    }
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn describe(o: *mut Json) -> Subject {
    let group: *mut i8 = if o == app.preview_member {
        c"framingMembers".as_ptr().cast_mut()
    } else {
        entity_group(plan(), o)
    };
    let t: *mut i8 = entity_kind(group, o);
    let reflection: bool = strcmp(group, c"annotations".as_ptr().cast_mut()) == 0
        || strcmp(t, c"dimension".as_ptr().cast_mut()) == 0
        || strcmp(t, c"cad".as_ptr().cast_mut()) == 0
        || strcmp(t, c"cad-import".as_ptr().cast_mut()) == 0
        || strcmp(t, c"cad-block".as_ptr().cast_mut()) == 0
        || strcmp(t, c"countertop".as_ptr().cast_mut()) == 0
        || strcmp(t, c"molding-polyline".as_ptr().cast_mut()) == 0
        || strcmp(t, c"corner-trim".as_ptr().cast_mut()) == 0
        || strcmp(t, c"framing-line".as_ptr().cast_mut()) == 0
        || strcmp(t, c"framing-member".as_ptr().cast_mut()) == 0;
    let move_: bool = !(strcmp(t, c"wire".as_ptr().cast_mut()) == 0)
        && !(strcmp(t, c"foundation".as_ptr().cast_mut()) == 0);
    let duplicate: bool = (move_ as i32) != 0
        && !(strcmp(t, c"wall-region".as_ptr().cast_mut()) == 0)
        && !(strcmp(t, c"living-area".as_ptr().cast_mut()) == 0)
        && !(strcmp(t, c"terrain".as_ptr().cast_mut()) == 0);
    let exterior: bool = ((if strcmp(t, c"wall".as_ptr().cast_mut()) == 0 {
        (roof_edge(o, -1i32 as f64, null_mut::<V>()) as i32)
    } else {
        (if strcmp(t, c"opening".as_ptr().cast_mut()) == 0 {
            (((roof_edge(
                host(plan(), o),
                num(o, c"offset".as_ptr().cast_mut()),
                null_mut::<V>(),
            ) as i32)
                != 0
                && !flag(
                    get(host(plan(), o), c"roof".as_ptr().cast_mut()),
                    c"gable".as_ptr().cast_mut(),
                )) as i32)
        } else {
            0
        })
    }) != 0);
    return Subject {
        kind: t,
        exterior: exterior,
        copy: duplicate,
        move_: move_,
        reflect: reflection,
    };
}

unsafe fn compatible(types: *mut Json, kind: *mut i8) -> bool {
    if types.is_null() {
        return true;
    }
    {
        let mut i: i32 = 0;
        while i < count(types) {
            if strcmp(str(at(types, i)), kind) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn paint_action(a: *mut EditAction) -> bool {
    let cmd: i32 = (*a).cmd;
    if app.tool != PAINT_TOOL || app.variant == PAINT_PICK {
        return false;
    }
    let opts: *mut Json = get(app.prefs, c"materials".as_ptr().cast_mut());
    let adjust: bool = app.variant == PAINT_EDIT;
    if cmd >= MAT_COMPONENT && cmd <= MAT_WHOLE {
        static mut scopes: [*mut i8; 5] = unsafe {
            [
                c"component".as_ptr().cast_mut(),
                c"object".as_ptr().cast_mut(),
                c"room".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
                c"plan".as_ptr().cast_mut(),
            ]
        };
        let mut scope: *mut i8 = text(
            opts,
            if (adjust as i32) != 0 {
                c"adjustScope".as_ptr().cast_mut()
            } else {
                c"scope".as_ptr().cast_mut()
            },
        );
        if (*scope) == 0 {
            scope = if (adjust as i32) != 0 {
                c"plan".as_ptr().cast_mut()
            } else {
                c"component".as_ptr().cast_mut()
            };
        }
        (*a).checked = strcmp(
            *(&raw mut scopes as *mut *mut i8).offset((cmd - MAT_COMPONENT) as isize),
            scope,
        ) == 0;
        return true;
    }
    if cmd == MAT_MATCH {
        (*a).checked = option(opts, c"match".as_ptr().cast_mut(), true);
        return true;
    }
    if adjust {
        return false;
    }
    let pick: *mut Json = get(opts, c"material".as_ptr().cast_mut());
    if cmd == MAT_DUPLICATE {
        (*a).enabled = pick.is_null() || (*pick).kind != NIL;
    }
    if cmd == MAT_RESTORE {
        (*a).checked = !pick.is_null() && (*pick).kind == NIL;
    }
    if cmd == MAT_BLEND {
        (*a).checked = flag(opts, c"blend".as_ptr().cast_mut());
    }
    return true;
}

unsafe fn edit_visible(a: *mut EditAction, subjects: *mut Subject, n: i32) -> bool {
    let cmd: i32 = (*a).cmd;
    let p: *mut Json = plan();
    let first: *mut Json = app.sel;
    let types: *mut Json = get((*a).definition, c"types".as_ptr().cast_mut());
    if flag((*a).definition, c"empty".as_ptr().cast_mut()) {
        return paint_action(a);
    }
    if n == 0 || (n > 1 && (flag((*a).definition, c"single".as_ptr().cast_mut()) as i32) != 0) {
        return false;
    }
    if !types.is_null() {
        {
            let mut i: i32 = 0;
            while i < n {
                if !compatible(types, (*subjects.offset(i as isize)).kind) {
                    return false;
                }
                i += 1;
            }
        }
    }
    (*a).checked = app.edit_mode == cmd || app.variant == cmd || app.copy_mode == cmd;
    'cases2: {
        match cmd {
            PASTE_HOLD => {
                (*a).enabled = (app.clipboard != (null_mut::<c_void>() as *mut Json));
                return true;
            }
            ADD_BREAK | PARALLEL_ITEM | POINT_MOVE | CENTER_ITEM | COPY_POSITION
            | MULTIPLE_COPY | TRANSFORM | REFLECT_ITEM | ALIGN_ITEMS => {
                let mut movable: i32 = 0;
                let mut copies: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            if cmd == REFLECT_ITEM && !(*subjects.offset(i as isize)).reflect {
                                (*a).enabled = false;
                            }
                            movable += (*subjects.offset(i as isize)).move_ as i32;
                            copies += (*subjects.offset(i as isize)).copy as i32;
                        }
                        i += 1;
                    }
                }
                if cmd == ALIGN_ITEMS {
                    return movable > 1;
                }
                if cmd == MULTIPLE_COPY || cmd == COPY_POSITION {
                    return copies > 0;
                }
                return cmd == REFLECT_ITEM || movable > 0;
            }
            HINGE | SWING => {
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if is(
                            selected_at(i),
                            c"kind".as_ptr().cast_mut(),
                            c"door".as_ptr().cast_mut(),
                        ) {
                            return true;
                        }
                        i += 1;
                    }
                }
                return false;
            }
            DIM_EXTENSIONS | DIM_TEXT | DIM_MARK => {
                return !is(
                    first,
                    c"kind".as_ptr().cast_mut(),
                    c"angular".as_ptr().cast_mut(),
                );
            }
            SUN_CLEAR => {
                (*a).enabled = false;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if !get(
                            get(p, c"sunShadows".as_ptr().cast_mut()),
                            id(selected_at(i)),
                        )
                        .is_null()
                        {
                            (*a).enabled = true;
                        }
                        i += 1;
                    }
                }
                return true;
            }
            MAKE_WELL => {
                (*a).enabled = needs_stairwell(
                    p,
                    first,
                    stair_layout(p, first, null_mut::<c_void>(), null_mut::<c_void>()),
                );
                return true;
            }
            ADD_STAIR_BREAK | REMOVE_STAIR_BREAK => {
                let mut show: bool = false;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let o: *mut Json = selected_at(i);
                            if (is(
                                o,
                                c"type".as_ptr().cast_mut(),
                                c"landing".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                || (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut())
                                    as i32)
                                    != 0
                            {
                                return false;
                            }
                            if (option(o, c"breakline".as_ptr().cast_mut(), true) as i32)
                                == ((cmd == REMOVE_STAIR_BREAK) as i32)
                            {
                                show = true;
                            }
                        }
                        i += 1;
                    }
                }
                return show;
            }
            OPEN_2D | CLOSE_2D | OPEN_3D | CLOSE_3D => {
                let three: bool = cmd >= OPEN_3D;
                let open: bool = cmd == OPEN_2D || cmd == OPEN_3D;
                let mut show: bool = false;
                (*a).enabled = false;
                {
                    let mut i: i32 = 0;
                    'cycle7: while i < n {
                        {
                            let o: *mut Json = selected_at(i);
                            if !operable(o, three) {
                                {
                                    i += 1;
                                    continue 'cycle7;
                                }
                            }
                            show = true;
                            let k: *mut i8 = if (three as i32) != 0 {
                                c"showOpen3d".as_ptr().cast_mut()
                            } else {
                                c"showOpen2d".as_ptr().cast_mut()
                            };
                            let r: *mut Json = opening_details(o);
                            let on: bool = flag(r, k);
                            drop(r);
                            if (on as i32) != (open as i32) {
                                (*a).enabled = true;
                            }
                        }
                        i += 1;
                    }
                }
                return show;
            }
            MAKE_UNIT => {
                if n < 2 {
                    return false;
                }
                (*a).enabled = can_mull();
                return true;
            }
            EXPLODE_UNIT => {
                return (get(first, c"mulled".as_ptr().cast_mut())
                    != (null_mut::<c_void>() as *mut Json));
            }
            MOLD_ROOM_PATH => {
                return !(strcmp(
                    room_kind(app.lib, p, first),
                    c"exterior".as_ptr().cast_mut(),
                ) == 0);
            }
            EL_TO_GFCI | EL_TO_110 => {
                let mut change: bool = false;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let o: *mut Json = selected_at(i);
                            let m: *mut Json = device_meta(o);
                            if !is(
                                m,
                                c"kind".as_ptr().cast_mut(),
                                c"outlet".as_ptr().cast_mut(),
                            ) || !is(
                                m,
                                c"mount".as_ptr().cast_mut(),
                                c"wall".as_ptr().cast_mut(),
                            ) || !get(m, c"circuit".as_ptr().cast_mut()).is_null()
                            {
                                return false;
                            }
                            if convertible_outlet(o, cmd == EL_TO_GFCI) {
                                change = true;
                            }
                        }
                        i += 1;
                    }
                }
                return change;
            }
            EL_RESET_BOW => {
                (*a).enabled = false;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if !get(selected_at(i), c"bow".as_ptr().cast_mut()).is_null() {
                            (*a).enabled = true;
                        }
                        i += 1;
                    }
                }
                return true;
            }
            EL_ON | EL_OFF | EL_BRIGHTNESS | EL_LIGHT_SET => {
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let o: *mut Json = selected_at(i);
                            if ((has_lights(o) as i32) != 0
                                && (cmd == EL_BRIGHTNESS
                                    || cmd == EL_LIGHT_SET
                                    || (light_state(p, o, null_mut::<f64>()) as i32)
                                        == ((cmd == EL_OFF) as i32)))
                            {
                                return true;
                            }
                        }
                        i += 1;
                    }
                }
                return false;
            }
            EL_SET_DEFAULT => {
                return (n == 1
                    && (strcmp((*subjects.offset(0isize)).kind, c"wire".as_ptr().cast_mut())
                        == 0
                        || device_slot(first, false) != (null_mut::<c_void>() as *mut i8)));
            }
            CAB_OPEN_DOORS | CAB_CLOSE_DOORS | CAB_OPEN_DRAWERS | CAB_CLOSE_DRAWERS
            | CAB_GENERATE => {
                let opening: bool = cmd == CAB_OPEN_DOORS || cmd == CAB_OPEN_DRAWERS;
                let field_name: *mut i8 = if cmd <= CAB_CLOSE_DOORS {
                    c"openDoors".as_ptr().cast_mut()
                } else {
                    c"openDrawers".as_ptr().cast_mut()
                };
                (*a).enabled = cmd == CAB_GENERATE;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let o: *mut Json = selected_at(i);
                            let k: *mut Json = cabinet_type(o);
                            if k.is_null() || (item_locked(o) as i32) != 0 {
                                return false;
                            }
                            if (if cmd == CAB_GENERATE {
                                (!cabinet(p, o).top as i32)
                            } else {
                                (!cabinet_has_fronts(o) as i32)
                            }) != 0
                            {
                                return false;
                            }
                            if (flag(get(o, c"props".as_ptr().cast_mut()), field_name) as i32)
                                != (opening as i32)
                            {
                                (*a).enabled = true;
                            }
                        }
                        i += 1;
                    }
                }
                return true;
            }
            CAB_SET_DEFAULT => {
                return flag(cabinet_type(first), c"standard".as_ptr().cast_mut());
            }
            CAD_BREAK => {
                return (is(
                    first,
                    c"kind".as_ptr().cast_mut(),
                    c"line".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (is(
                        first,
                        c"kind".as_ptr().cast_mut(),
                        c"polyline".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        first,
                        c"kind".as_ptr().cast_mut(),
                        c"arc".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        first,
                        c"kind".as_ptr().cast_mut(),
                        c"circle".as_ptr().cast_mut(),
                    ) as i32)
                        != 0;
            }
            CAD_JOIN | CAD_FILLET | CAD_CHAMFER | CAD_SET_RADIUS => {
                return is(
                    first,
                    c"kind".as_ptr().cast_mut(),
                    c"line".as_ptr().cast_mut(),
                );
            }
            CAD_MAKE_BLOCK => {
                return n >= 2;
            }
            CAD_CLOSE | CAD_LINE_ARC | CAD_SIMPLIFY | CAD_OFFSET | CAD_JOIN_CHAINS => {
                if cmd == CAD_JOIN_CHAINS && n < 2 {
                    return false;
                }
                (*a).checked = cmd == CAD_CLOSE;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let o: *mut Json = selected_at(i);
                            let line: bool =
                                is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut());
                            let poly: bool = is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"polyline".as_ptr().cast_mut(),
                            );
                            let arc: bool =
                                is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
                            if cmd == CAD_CLOSE {
                                if (!poly
                                    && !is(
                                        o,
                                        c"kind".as_ptr().cast_mut(),
                                        c"spline".as_ptr().cast_mut(),
                                    ))
                                    || count(get(o, c"pts".as_ptr().cast_mut())) < 3
                                {
                                    return false;
                                }
                                if !flag(o, c"closed".as_ptr().cast_mut()) {
                                    (*a).checked = false;
                                }
                            }
                            if cmd == CAD_LINE_ARC && !line && !arc {
                                return false;
                            }
                            if cmd == CAD_SIMPLIFY && !poly {
                                return false;
                            }
                            if cmd == CAD_OFFSET
                                && !line
                                && !poly
                                && !arc
                                && !is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"circle".as_ptr().cast_mut(),
                                )
                                && !is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"ellipse".as_ptr().cast_mut(),
                                )
                            {
                                return false;
                            }
                            if cmd == CAD_JOIN_CHAINS
                                && !line
                                && (!poly || (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0)
                            {
                                return false;
                            }
                        }
                        i += 1;
                    }
                }
                return true;
            }
            CAM_PATH => {
                return is(
                    first,
                    c"kind".as_ptr().cast_mut(),
                    c"perspective".as_ptr().cast_mut(),
                );
            }
            WALK_PREVIEW => {
                (*a).checked = walk_panel_path() == first;
                return true;
            }
            WALK_KEY_ADD => {
                (*a).enabled = !item_locked(first);
                (*a).checked = app.variant == cmd
                    && (is(app.tool_options, c"id".as_ptr().cast_mut(), id(first)) as i32) != 0;
                return true;
            }
            WALK_KEY_DELETE => {
                (*a).enabled = !item_locked(first)
                    && count(get(
                        at(get(first, c"points".as_ptr().cast_mut()), app.picked_frame),
                        c"key".as_ptr().cast_mut(),
                    )) > 0;
                return true;
            }
            SITE_DEL_REF => {
                (*a).enabled = (get(first, c"refPoint".as_ptr().cast_mut())
                    != (null_mut::<c_void>() as *mut Json));
                return true;
            }
            GABLE_WINDOW => {
                if layer_locked(c"roof-gable-lines".as_ptr().cast_mut()) {
                    return false;
                }
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if (*subjects.offset(i as isize)).exterior {
                            return true;
                        }
                        i += 1;
                    }
                }
                return false;
            }
            GABLE_WALLS | HIP_WALLS => {
                let mut show: bool = false;
                (*a).checked = cmd == GABLE_WALLS;
                {
                    let mut i: i32 = 0;
                    'cycle14: while i < n {
                        {
                            if !(*subjects.offset(i as isize)).exterior {
                                {
                                    i += 1;
                                    continue 'cycle14;
                                }
                            }
                            let roof: *mut Json = get(selected_at(i), c"roof".as_ptr().cast_mut());
                            if !flag(roof, c"gable".as_ptr().cast_mut()) {
                                (*a).checked = false;
                            }
                            if cmd != HIP_WALLS
                                || (flag(roof, c"gable".as_ptr().cast_mut()) as i32) != 0
                                || (flag(roof, c"dutch".as_ptr().cast_mut()) as i32) != 0
                                || (flag(roof, c"shedHigh".as_ptr().cast_mut()) as i32) != 0
                            {
                                show = true;
                            }
                        }
                        i += 1;
                    }
                }
                return show;
            }
            REVERSE_WALL => {
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if (has_wall_layers(p, selected_at(i)) as i32) != 0
                            && !item_locked(selected_at(i))
                        {
                            return true;
                        }
                        i += 1;
                    }
                }
                return false;
            }
            REMOVE_GABLE => {
                let lines: *mut Json = get(p, c"gableLines".as_ptr().cast_mut());
                {
                    let mut i: i32 = 0;
                    while i < count(lines) {
                        {
                            let mut j: i32 = 0;
                            while j < n {
                                if !item_locked(at(lines, i))
                                    && (gable_covers(at(lines, i), id(selected_at(j))) as i32) != 0
                                {
                                    return true;
                                }
                                j += 1;
                            }
                        }
                        i += 1;
                    }
                }
                return false;
            }
            FRAME_SELECTED => {
                (*a).enabled = false;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let o: *mut Json = selected_at(i);
                            if strcmp(
                                (*subjects.offset(i as isize)).kind,
                                c"room".as_ptr().cast_mut(),
                            ) == 0
                            {
                                let l: *mut Json = find_id(
                                    get(p, c"levels".as_ptr().cast_mut()),
                                    text(o, c"levelId".as_ptr().cast_mut()),
                                );
                                if !l.is_null()
                                    && (!frame_retained(p, FRAME_FLOOR, l)
                                        || !frame_retained(p, FRAME_CEILING, l))
                                {
                                    (*a).enabled = true;
                                }
                            } else if !frame_retained(
                                p,
                                if strcmp(
                                    (*subjects.offset(i as isize)).kind,
                                    c"wall".as_ptr().cast_mut(),
                                ) == 0
                                {
                                    FRAME_WALL
                                } else {
                                    FRAME_ROOF
                                },
                                o,
                            ) {
                                (*a).enabled = true;
                            }
                        }
                        i += 1;
                    }
                }
                return true;
            }
            FRAME_PARENT => {
                (*a).enabled = false;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if rebuildable_parent(p, selected_at(i)) {
                            (*a).enabled = true;
                        }
                        i += 1;
                    }
                }
                return true;
            }
            REPLACE_LIBRARY => {
                {
                    let mut i: i32 = 1;
                    while i < n {
                        if !(strcmp(
                            (*subjects.offset(0isize)).kind,
                            (*subjects.offset(i as isize)).kind,
                        ) == 0)
                        {
                            return false;
                        }
                        i += 1;
                    }
                }
                return true;
            }
            _ => {
                return true;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn edit_actions(out: *mut EditAction, capacity: i32) -> i32 {
    if (out.is_null()
        || capacity <= 0
        || !workspace_active().is_null()
        || (walker_view() as i32) != 0)
    {
        return 0;
    }
    let mut total: i32 = 0;
    let n: i32 = selection_count();
    if n == 0 && app.tool != PAINT_TOOL {
        return 0;
    }
    let subjects: *mut Subject = ((if n != 0 {
        resize(null_mut::<c_void>(), ((n as usize) * size_of::<Subject>()))
    } else {
        null_mut::<c_void>()
    }) as *mut Subject);
    {
        let mut i: i32 = 0;
        while i < n {
            (*subjects.offset(i as isize)) = describe(selected_at(i));
            i += 1;
        }
    }
    let view: *mut i8 = if app.view == PLAN_VIEW {
        c"plan".as_ptr().cast_mut()
    } else {
        c"3d".as_ptr().cast_mut()
    };
    let defs: *mut Json = get(app.lib.data, c"editBar".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(defs) {
            {
                let t: *mut Json = at(defs, i);
                if !get(t, c"view".as_ptr().cast_mut()).is_null()
                    && !is(t, c"view".as_ptr().cast_mut(), view)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut item: EditAction = EditAction {
                    definition: t,
                    cmd: command_id(id(t)),
                    band: num(t, c"band".as_ptr().cast_mut()) as i32,
                    enabled: true,
                    checked: false,
                };
                if item.cmd != 0 && (edit_visible(&raw mut item, subjects, n) as i32) != 0 {
                    if item.cmd == EL_ON || item.cmd == EL_OFF {
                        item.cmd = if item.cmd == EL_ON {
                            EL_SELECTION_ON
                        } else {
                            EL_SELECTION_OFF
                        };
                    }
                    (*out.offset({
                        let place = &raw mut total;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = item;
                    if total >= capacity {
                        break 'cycle2;
                    }
                }
            }
            i += 1;
        }
    }
    free(subjects as *mut c_void);
    return total;
}

/* Add in order of priority so a small symbol never hides its move or rotation grip. */

unsafe fn add_grip(g: *mut PlanGrips, code: i32, q: V) {
    if ((*g).n >= ((size_of::<[i32; 12]>() / size_of::<i32>()) as i32)) {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*g).n {
            if ((*(&raw mut (*g).code as *mut i32).offset(i as isize)) != GRIP_ROTATE
                && dist(*(&raw mut (*g).at as *mut V).offset(i as isize), q) * tool_zoom()
                    < ((handle_radius() * 2 + 1) as f64))
            {
                return;
            }
            i += 1;
        }
    }
    (*(&raw mut (*g).at as *mut V).offset((*g).n as isize)) = q;
    (*(&raw mut (*g).code as *mut i32).offset({
        let place = &raw mut (*g).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = code;
}

unsafe fn rotate_grip(w: *mut Json, mid: V) -> V {
    let u: V = unit(vec(w));
    let normal: V = perp(u);
    let zoom: f64 = fmax(0.01f64, tool_zoom());
    let reach: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 18.0f64 / zoom;
    let home: V = sub(mid, mul(normal, reach));
    let mut pick0: V = home;
    if !option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) {
        return home;
    }
    let mut dims: [Clearance; 8] = [zeroed::<Clearance>(); 8];
    let n: i32 = clearances(plan(), w, tool_zoom(), &raw mut dims as *mut Clearance);
    let tolerance: f64 = (handle_radius() + 5) as f64;
    let mut best: f64 = f64::INFINITY;
    {
        let mut k: i32 = -3i32;
        'cycle1: while k <= 3 {
            {
                let x: f64 = ((18 * k) as f64) / zoom;
                if fabs(x) >= length(vec(w)) * 0.5f64 {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < 2 + n * 2 {
                        {
                            let mut off: f64 = if j != 0 {
                                (reach + (12.0f64 + tolerance) / zoom)
                            } else {
                                (-reach)
                            };
                            if j >= 2 {
                                let mut d: Clearance = *(&raw mut dims as *mut Clearance)
                                    .offset(((j - 2) / 2) as isize);
                                let a: V = add(d.a, d.shift);
                                let b: V = add(d.b, d.shift);
                                let mut out: f64 = dot(sub(mul(add(a, b), 0.5f64), mid), normal);
                                if (j % 2) != 0 {
                                    out = dot(sub(a, mid), normal);
                                }
                                off = copysign(
                                    fabs(out)
                                        + (tolerance
                                            + 10.0f64
                                            + (strlen(&raw mut d.label as *mut i8) as f64)
                                                * 3.6f64
                                                * fabs(normal.x))
                                            / zoom,
                                    out,
                                );
                            }
                            let q: V = add(add(mid, mul(u, x)), mul(normal, off));
                            let distance: f64 = dist(home, q);
                            if distance >= best {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut clear: bool = true;
                            {
                                let mut i: i32 = 0;
                                while (i < n && (clear as i32) != 0) {
                                    {
                                        let mut d: Clearance =
                                            *(&raw mut dims as *mut Clearance).offset(i as isize);
                                        let a: V = add(d.a, d.shift);
                                        let b: V = add(d.b, d.shift);
                                        let diff: V = mul(sub(q, mul(add(a, b), 0.5f64)), zoom);
                                        if ((fabs(diff.x)
                                            < (strlen(&raw mut d.label as *mut i8) as f64)
                                                * 3.6f64
                                                + 4.0f64
                                                + tolerance
                                            && fabs(diff.y) < 8.0f64 + tolerance)
                                            || dist(q, closest(q, a, b)) * zoom
                                                < 4.0f64 + tolerance)
                                        {
                                            clear = false;
                                        }
                                    }
                                    i += 1;
                                }
                            }
                            if clear {
                                pick0 = q;
                                best = distance;
                            }
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
    return pick0;
}

unsafe fn stair_grips(g: *mut PlanGrips, o: *mut Json) {
    let mut h: StairLayout = stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>());
    let angle: f64 = num(o, c"rotation".as_ptr().cast_mut());
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let mut sign: f64 =
        (if (is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0 {
            (-1i32)
        } else {
            1
        }) as f64;
    let center: V = middle(h.local);
    let origin: V = xy(o);
    (*g).center = add(origin, rotate(center, angle));
    add_grip(
        g,
        GRIP_ROTATE,
        add(origin, rotate(v(center.x, h.local.hi.y + 24.0f64), angle)),
    );
    let mut handle: V = (*g).center;
    if (is(o, c"type".as_ptr().cast_mut(), c"l".as_ptr().cast_mut()) as i32) != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"winder".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        handle = add(
            origin,
            rotate(
                v(
                    0.0f64,
                    -(if (*(&raw mut h.flights as *mut i32).offset(0isize)) != 0 {
                        ((*(&raw mut h.flights as *mut i32).offset(0isize) as f64)
                            * h.tread
                            * 0.5f64)
                    } else {
                        (width * 0.5f64)
                    }),
                ),
                angle,
            ),
        );
    }
    add_grip(g, GRIP_MOVE, handle);
    if is(
        o,
        c"type".as_ptr().cast_mut(),
        c"landing".as_ptr().cast_mut(),
    ) {
        add_grip(
            g,
            GRIP_CORNER,
            add(
                origin,
                rotate(v(width / 2.0f64, (-h.tread) / 2.0f64), angle),
            ),
        );
        return;
    }
    if (is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"curved".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        add_grip(
            g,
            GRIP_EDGE + 1,
            (*(&raw mut h.bottom as *mut V).offset((if sign < 0.0f64 { 1 } else { 0 }) as isize)),
        );
        return;
    }
    if (is(
        o,
        c"type".as_ptr().cast_mut(),
        c"straight".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0
    {
        sign = 1.0f64;
        add_grip(
            g,
            GRIP_EDGE,
            mul(
                add(
                    *(&raw mut h.top as *mut V).offset(0isize),
                    *(&raw mut h.top as *mut V).offset(1isize),
                ),
                0.5f64,
            ),
        );
    } else if is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut()) {
        if (*(&raw mut h.flights as *mut i32).offset(0isize)) != 0 {
            add_grip(
                g,
                GRIP_EDGE,
                add(origin, rotate(v(0.0f64, h.local.lo.y), angle)),
            );
        }
    } else if (*(&raw mut h.flights as *mut i32).offset(1isize)) != 0 {
        add_grip(
            g,
            GRIP_EDGE,
            mul(
                add(
                    *(&raw mut h.top as *mut V).offset(0isize),
                    *(&raw mut h.top as *mut V).offset(1isize),
                ),
                0.5f64,
            ),
        );
    }
    let offset: f64 = if (*(&raw mut h.flights as *mut i32).offset(0isize)) != 0 {
        (((*(&raw mut h.flights as *mut i32).offset(0isize) as f64) * h.tread) / 4.0f64)
    } else {
        12.0f64
    };
    add_grip(
        g,
        GRIP_EDGE + 1,
        add(origin, rotate(v(sign * width * 0.5f64, -offset), angle)),
    );
}

unsafe fn drag_stair(o: *mut Json, grip: i32, dest: V, ctrl: bool, shift: bool) -> bool {
    let mut h: StairLayout = stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>());
    let angle: f64 = num(o, c"rotation".as_ptr().cast_mut());
    let w: f64 = num(o, c"width".as_ptr().cast_mut());
    let origin: V = xy(o);
    let local: V = rotate(sub(dest, origin), -angle);
    if grip == GRIP_ROTATE {
        let center: V = add(origin, rotate(middle(h.local), angle));
        let delta: f64 = grip_angle(
            center,
            app.start,
            dest,
            (ctrl as i32) != 0 || (shift as i32) != 0,
            false,
        );
        if fabs(delta) < 1e-08f64 {
            return false;
        }
        setxy(o, add(center, rotate(sub(origin, center), delta)));
        setnum(
            o,
            c"rotation".as_ptr().cast_mut(),
            remainder(angle + delta, 2.0f64 * 3.141592653589793f64),
        );
    } else if grip == GRIP_CORNER
        && (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let fixed: V = v((-w) * 0.5f64, h.tread * 0.5f64);
        let width: f64 = clamp(round(local.x - fixed.x), 12.0f64, 240.0f64);
        let len: f64 = clamp(round(fixed.y - local.y), 12.0f64, 1200.0f64);
        setnum(o, c"width".as_ptr().cast_mut(), width);
        setnum(o, c"length".as_ptr().cast_mut(), len);
        setxy(
            o,
            add(
                origin,
                rotate(add(fixed, v(width * 0.5f64, (-len) * 0.5f64)), angle),
            ),
        );
    } else if grip == GRIP_EDGE + 1 {
        if (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"spiral".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"curved".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            let inner: f64 = number(
                o,
                c"innerRadius".as_ptr().cast_mut(),
                if (is(
                    o,
                    c"type".as_ptr().cast_mut(),
                    c"spiral".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    2.25f64
                } else {
                    48.0f64
                },
            );
            setnum(
                o,
                c"width".as_ptr().cast_mut(),
                clamp(round(length(local) - inner), 12.0f64, 240.0f64),
            );
        } else {
            let sign: f64 =
                (if (is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0
                    && !is(
                        o,
                        c"type".as_ptr().cast_mut(),
                        c"straight".as_ptr().cast_mut(),
                    )
                    && !is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut())
                {
                    (-1i32)
                } else {
                    1
                }) as f64;
            let width: f64 = clamp(round(sign * local.x + w / 2.0f64), 18.0f64, 240.0f64);
            setnum(o, c"width".as_ptr().cast_mut(), width);
            setxy(
                o,
                add(
                    origin,
                    rotate(v((sign * (width - w)) / 2.0f64, 0.0f64), angle),
                ),
            );
        }
    } else if grip == GRIP_EDGE {
        let run: f64 = fmax(12.0f64, round(-local.y));
        if is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) {
            setnum(o, c"length".as_ptr().cast_mut(), fmin(run, 1200.0f64));
        } else if is(
            o,
            c"type".as_ptr().cast_mut(),
            c"straight".as_ptr().cast_mut(),
        ) {
            fit_stair_run(plan(), o, run, false);
        } else {
            let u: bool = is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut());
            let m: i32 = *(&raw mut h.flights as *mut i32)
                .offset((if (u as i32) != 0 { 0 } else { 1 }) as isize);
            if m < 1 {
                return false;
            }
            let t: f64 = (if (u as i32) != 0 {
                ((-local.y) - w)
            } else {
                (fabs(local.x) - w / 2.0f64)
            }) / (m as f64);
            setnum(
                o,
                c"tread".as_ptr().cast_mut(),
                round(clamp(t, 6.0f64, 20.0f64) * 16.0f64) / 16.0f64,
            );
        }
    } else {
        return false;
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn plan_grips() -> PlanGrips {
    let mut g: PlanGrips = zeroed::<PlanGrips>();
    let o: *mut Json = app.sel;
    if o.is_null()
        || (app.printing as i32) != 0
        || app.tool != SELECT_TOOL
        || app.edit_mode != 0
        || (selection_count() == 1 && o == get(plan(), c"foundation".as_ptr().cast_mut()))
    {
        return g;
    }
    let n: i32 = selection_count();
    if n > 1 {
        g.box_ = selection_bounds();
        if !g.box_.valid {
            return g;
        }
        g.center = middle(g.box_);
        {
            let mut i: i32 = 0;
            'cycle1: while i < n {
                {
                    let a: *mut Json = selected_at(i);
                    if get(a, c"wallId".as_ptr().cast_mut()).is_null()
                        && !(strcmp(entity_group(plan(), a), c"wires".as_ptr().cast_mut()) == 0)
                    {
                        add_grip(
                            &raw mut g,
                            GRIP_ROTATE,
                            v(
                                g.center.x,
                                g.box_.lo.y - 18.0f64 / fmax(0.002f64, tool_zoom()),
                            ),
                        );
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        if !get(o, c"curve".as_ptr().cast_mut()).is_null() {
            let mut curve: CurveChain = zeroed::<CurveChain>();
            if (curve_chain(plan(), o, &raw mut curve) as i32) != 0 && curve.count == n {
                let mut whole: bool = true;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if !selected(*(&raw mut curve.parts as *mut *mut Json).offset(i as isize)) {
                            whole = false;
                        }
                        i += 1;
                    }
                }
                if whole {
                    add_grip(
                        &raw mut g,
                        GRIP_CURVE_A,
                        *(&raw mut curve.points as *mut V).offset(0isize),
                    );
                    add_grip(
                        &raw mut g,
                        GRIP_CURVE_B,
                        *(&raw mut curve.points as *mut V).offset(n as isize),
                    );
                }
            }
        }
    } else if solar_source(o) == o {
        g.center = pt(o, c"at".as_ptr().cast_mut());
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        add_grip(&raw mut g, 1, solar_head(o));
    } else if !get(o, c"position".as_ptr().cast_mut()).is_null()
        && !get(o, c"target".as_ptr().cast_mut()).is_null()
    {
        let s: *mut Json = get(o, c"section".as_ptr().cast_mut());
        if !s.is_null() {
            g.center = mul(
                add(
                    pt(s, c"a".as_ptr().cast_mut()),
                    pt(s, c"b".as_ptr().cast_mut()),
                ),
                0.5f64,
            );
            add_grip(&raw mut g, GRIP_MOVE, g.center);
            if is(
                o,
                c"view".as_ptr().cast_mut(),
                c"section".as_ptr().cast_mut(),
            ) {
                add_grip(&raw mut g, 1, pt(s, c"a".as_ptr().cast_mut()));
                add_grip(&raw mut g, 2, pt(s, c"b".as_ptr().cast_mut()));
            }
        } else if is(
            o,
            c"view".as_ptr().cast_mut(),
            c"camera".as_ptr().cast_mut(),
        ) {
            let a: V = camera_xz(o, c"position".as_ptr().cast_mut());
            let b: V = camera_xz(o, c"target".as_ptr().cast_mut());
            let u: V = unit(sub(b, a));
            g.center = a;
            let mut reach: f64 = 30.0f64 * camera_scale();
            if (fabs(reach - dist(a, b)) * tool_zoom() < ((2 * handle_radius() + 8) as f64)) {
                reach += 18.0f64 / fmax(0.01f64, tool_zoom());
            }
            add_grip(&raw mut g, GRIP_ROTATE, add(a, mul(u, reach)));
            add_grip(&raw mut g, 2, b);
            add_grip(&raw mut g, GRIP_MOVE, a);
        }
    } else if movable_note(o) {
        g.center = pt(o, c"at".as_ptr().cast_mut());
        if is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut()) {
            let pointer: V = rotate(
                v(
                    0.0f64,
                    (-0.66f64) * number(o, c"size".as_ptr().cast_mut(), 48.0f64),
                ),
                (num(settings(plan()), c"northAngle".as_ptr().cast_mut()) * 3.141592653589793f64)
                    / 180.0f64,
            );
            add_grip(&raw mut g, GRIP_ROTATE, add(g.center, pointer));
        } else if (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"callout".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(o, c"kind".as_ptr().cast_mut(), c"note".as_ptr().cast_mut()) as i32) != 0
        {
            add_grip(&raw mut g, GRIP_NOTE_TIP, pt(o, c"tip".as_ptr().cast_mut()));
        } else if is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) {
            g.leaders = get(o, c"leaders".as_ptr().cast_mut());
            if (flag(o, c"rich".as_ptr().cast_mut()) as i32) != 0
                && !get(o, c"width".as_ptr().cast_mut()).is_null()
            {
                let mut b: NoteBox = note_box(plan(), o);
                add_grip(
                    &raw mut g,
                    GRIP_NOTE_WIDTH,
                    note_location(&raw mut b, b.left + b.width, b.height * 0.5f64),
                );
                free_note_box(&raw mut b);
            }
        }
    } else if ((is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"point".as_ptr().cast_mut()) as i32) != 0)
        && (cad_selected(o) as i32) != 0
    {
        g.center = xy(at(get(o, c"pts".as_ptr().cast_mut()), 0));
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        if is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) {
            add_grip(
                &raw mut g,
                GRIP_EDGE,
                add(g.center, v(num(o, c"r".as_ptr().cast_mut()), 0.0f64)),
            );
        } else if is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) {
            let angle: f64 = num(o, c"rot".as_ptr().cast_mut());
            add_grip(
                &raw mut g,
                GRIP_EDGE,
                add(
                    g.center,
                    rotate(v(num(o, c"rx".as_ptr().cast_mut()), 0.0f64), angle),
                ),
            );
            add_grip(
                &raw mut g,
                GRIP_EDGE + 1,
                add(
                    g.center,
                    rotate(v(0.0f64, num(o, c"ry".as_ptr().cast_mut())), angle),
                ),
            );
            add_grip(
                &raw mut g,
                GRIP_ROTATE,
                add(
                    g.center,
                    rotate(
                        v(
                            0.0f64,
                            (-num(o, c"ry".as_ptr().cast_mut()))
                                - 18.0f64 / fmax(0.002f64, tool_zoom()),
                        ),
                        angle,
                    ),
                ),
            );
        }
    } else if !get(o, c"src".as_ptr().cast_mut()).is_null() && !cad_source_data(plan(), o).is_null()
    {
        let mut q: [V; 4] = [zeroed::<V>(); 4];
        if import_outline(plan(), o, &raw mut q as *mut V) {
            g.center = mul(
                add(
                    *(&raw mut q as *mut V).offset(0isize),
                    *(&raw mut q as *mut V).offset(2isize),
                ),
                0.5f64,
            );
            add_grip(&raw mut g, GRIP_MOVE, g.center);
            let edge: V = mul(
                add(
                    *(&raw mut q as *mut V).offset(0isize),
                    *(&raw mut q as *mut V).offset(1isize),
                ),
                0.5f64,
            );
            let out: V = rotate(
                v(
                    0.0f64,
                    ((if (flag(o, c"mirrorY".as_ptr().cast_mut()) as i32) != 0 {
                        26
                    } else {
                        (-26i32)
                    }) as f64)
                        / fmax(0.02f64, tool_zoom()),
                ),
                num(o, c"rotation".as_ptr().cast_mut()),
            );
            add_grip(&raw mut g, GRIP_ROTATE, add(edge, out));
            if dist(
                *(&raw mut q as *mut V).offset(2isize),
                *(&raw mut q as *mut V).offset(0isize),
            ) > 0.001f64
            {
                add_grip(
                    &raw mut g,
                    GRIP_EDGE,
                    *(&raw mut q as *mut V).offset(2isize),
                );
            }
        }
    } else if !get(o, c"def".as_ptr().cast_mut()).is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"cadBlocks".as_ptr().cast_mut()) == 0
    {
        g.center = pt(o, c"at".as_ptr().cast_mut());
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        let mut q: [V; 4] = [zeroed::<V>(); 4];
        if cad_block_outline(o, &raw mut q as *mut V) {
            let edge: V = mul(
                add(
                    *(&raw mut q as *mut V).offset(0isize),
                    *(&raw mut q as *mut V).offset(1isize),
                ),
                0.5f64,
            );
            let outward: V = rotate(
                v(
                    0.0f64,
                    copysign(
                        (-18i32 as f64) / fmax(0.002f64, tool_zoom()),
                        -number(o, c"sy".as_ptr().cast_mut(), 1.0f64),
                    ),
                ),
                num(o, c"angle".as_ptr().cast_mut()),
            );
            add_grip(&raw mut g, GRIP_ROTATE, add(edge, outward));
        }
    } else if count(get(o, c"gates".as_ptr().cast_mut())) != 0
        && !get(o, c"pts".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"fences".as_ptr().cast_mut()) == 0
    {
        g.fence = o;
    } else if o == get(plan(), c"terrain".as_ptr().cast_mut()) {
        if !get(o, c"refPoint".as_ptr().cast_mut()).is_null()
            && !flag(o, c"cleared".as_ptr().cast_mut())
        {
            add_grip(
                &raw mut g,
                GRIP_SITE_REFERENCE,
                pt(o, c"refPoint".as_ptr().cast_mut()),
            );
        }
    } else if !get(o, c"c".as_ptr().cast_mut()).is_null()
        && !get(o, c"r".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"modifiers".as_ptr().cast_mut()) == 0
    {
        g.center = pt(o, c"c".as_ptr().cast_mut());
        add_grip(
            &raw mut g,
            GRIP_SITE_RADIUS,
            add(g.center, v(num(o, c"r".as_ptr().cast_mut()), 0.0f64)),
        );
    } else if !get(o, c"from".as_ptr().cast_mut()).is_null()
        && !get(o, c"to".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"wires".as_ptr().cast_mut()) == 0
    {
        let mut q: [V; 25] = [zeroed::<V>(); 25];
        if !item_locked(o) && wire_curve(plan(), o, &raw mut q as *mut V, false) == 25 {
            g.center = *(&raw mut q as *mut V).offset(12isize);
            add_grip(&raw mut g, GRIP_MOVE, g.center);
        }
    } else if !get(o, c"type".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(o)) == o
    {
        stair_grips(&raw mut g, o);
    } else if !get(o, c"catalogId".as_ptr().cast_mut()).is_null()
        && !get(o, c"x".as_ptr().cast_mut()).is_null()
    {
        let mut corners: [V; 4] = [zeroed::<V>(); 4];
        let u: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
        let d: V = perp(u);
        let w: f64 = num(o, c"width".as_ptr().cast_mut());
        let depth: f64 = num(o, c"depth".as_ptr().cast_mut());
        g.center = xy(o);
        footprint(
            g.center,
            num(o, c"rotation".as_ptr().cast_mut()),
            w,
            depth,
            &raw mut corners as *mut V,
        );
        let electrical: bool = (device_meta(o) != (null_mut::<c_void>() as *mut Json));
        let connect: bool = device_connectable(o);
        let wall: bool = (electrical as i32) != 0
            && (is(
                device_meta(o),
                c"mount".as_ptr().cast_mut(),
                c"wall".as_ptr().cast_mut(),
            ) as i32)
                != 0;
        if (connect as i32) != 0 && !layer_locked(c"electrical-wiring".as_ptr().cast_mut()) {
            let pad: f64 = 14.0f64 / fmax(0.05f64, tool_zoom());
            let pos: V = if (wall as i32) != 0 {
                add(device_anchor(o), mul(d, 5.0f64 + pad))
            } else {
                add(g.center, mul(d, fmax(w, depth) * 0.5f64 + 4.0f64 + pad))
            };
            add_grip(&raw mut g, GRIP_CONNECT, pos);
        }
        if wall {
            return g;
        }
        add_grip(
            &raw mut g,
            GRIP_ROTATE,
            add(
                g.center,
                mul(
                    d,
                    ((if (connect as i32) != 0 { (-1i32) } else { 1 }) as f64)
                        * (depth / 2.0f64 + 6.0f64 + 18.0f64 / fmax(0.05f64, tool_zoom())),
                ),
            ),
        );
        if ((electrical as i32) != 0 && fmax(w, depth) < 20.0f64) {
            return g;
        }
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        {
            let mut i: i32 = 0;
            while i < 4 {
                add_grip(
                    &raw mut g,
                    GRIP_CORNER + i,
                    *(&raw mut corners as *mut V).offset(i as isize),
                );
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < 4 {
                add_grip(
                    &raw mut g,
                    GRIP_EDGE + i,
                    mul(
                        add(
                            *(&raw mut corners as *mut V).offset(i as isize),
                            *(&raw mut corners as *mut V).offset(((i + 1) % 4) as isize),
                        ),
                        0.5f64,
                    ),
                );
                i += 1;
            }
        }
    } else if !get(o, c"wallId".as_ptr().cast_mut()).is_null()
        && !get(o, c"width".as_ptr().cast_mut()).is_null()
        && !get(o, c"offset".as_ptr().cast_mut()).is_null()
        && get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        let w: *mut Json = host(plan(), o);
        if w.is_null() {
            return g;
        }
        let u: V = unit(vec(w));
        let mut swing: V = zeroed::<V>();
        let width: f64 = num(o, c"width".as_ptr().cast_mut());
        g.center = along(w, num(o, c"offset".as_ptr().cast_mut()));
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        if swing_grip(o, w, &raw mut swing) {
            add_grip(&raw mut g, GRIP_SWING, swing);
        }
        if get(o, c"mulled".as_ptr().cast_mut()).is_null() {
            add_grip(
                &raw mut g,
                GRIP_JAMB_A,
                sub(g.center, mul(u, 0.5f64 * width)),
            );
            add_grip(
                &raw mut g,
                GRIP_JAMB_B,
                add(g.center, mul(u, 0.5f64 * width)),
            );
        }
    } else if !get(o, c"a".as_ptr().cast_mut()).is_null()
        && !get(o, c"b".as_ptr().cast_mut()).is_null()
        && get(o, c"offset".as_ptr().cast_mut()).is_null()
    {
        g.center = mul(
            add(
                pt(o, c"a".as_ptr().cast_mut()),
                pt(o, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        );
        if !get(o, c"thickness".as_ptr().cast_mut()).is_null()
            && find_id(get(plan(), c"walls".as_ptr().cast_mut()), id(o)) == o
        {
            add_grip(&raw mut g, GRIP_ROTATE, rotate_grip(o, g.center));
        }
        add_grip(&raw mut g, GRIP_MOVE, g.center);
    }
    return g;
}

#[no_mangle]
pub unsafe extern "C" fn grip_hit(g: *mut PlanGrips, q: V) -> i32 {
    let mut point_index: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count((*g).leaders) {
            {
                let pts: *mut Json = get(at((*g).leaders, i), c"pts".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(pts) {
                        {
                            if (dist(q, xy(at(pts, j))) * tool_zoom()
                                <= (handle_radius() as f64) + 3.5f64)
                            {
                                return LEADER_GRIP + point_index;
                            }
                            point_index += 1;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !(*g).fence.is_null() && gate_hit((*g).fence, q) >= 0 {
        return GRIP_SITE_GATE;
    }
    let mut best: f64 = (handle_radius() as f64) + 3.5f64;
    let mut code: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*g).n {
            {
                let diff: V = sub(*(&raw mut (*g).at as *mut V).offset(i as isize), q);
                let distance: f64 = fmax(fabs(diff.x), fabs(diff.y)) * tool_zoom();
                if distance <= best {
                    best = distance;
                    code = *(&raw mut (*g).code as *mut i32).offset(i as isize);
                }
            }
            i += 1;
        }
    }
    return code;
}

#[no_mangle]
pub unsafe extern "C" fn grip_cursor(g: *mut PlanGrips, code: i32) -> *mut u16 {
    if code == 1 || code == 2 {
        return (32515u16 as u64) as *mut u16;
    }
    if code >= DIM_GRIP && code <= DIM_ADD_GRIP {
        if code < DIM_LABEL_GRIP || code == DIM_ADD_GRIP {
            return (32515u16 as u64) as *mut u16;
        }
        if code < DIM_ROTATE_GRIP {
            return (32646u16 as u64) as *mut u16;
        }
        if code < DIM_GAP_GRIP {
            return (32649u16 as u64) as *mut u16;
        }
        let mut axis: V = dim_axis(app.sel);
        if code < DIM_EXTEND_LOW {
            axis = perp(axis);
        }
        let sector: i32 =
            (floor((atan2(axis.y, axis.x) * 4.0f64) / 3.141592653589793f64 + 0.5f64 + 4.0f64)
                as i32)
                & 3;
        return if sector == 0 {
            ((32644u16 as u64) as *mut u16)
        } else {
            (if sector == 1 {
                ((32642u16 as u64) as *mut u16)
            } else {
                (if sector == 2 {
                    ((32645u16 as u64) as *mut u16)
                } else {
                    ((32643u16 as u64) as *mut u16)
                })
            })
        };
    }
    if code == GRIP_NOTE_WIDTH {
        return (32644u16 as u64) as *mut u16;
    }
    if code == GRIP_NOTE_TIP || code >= LEADER_GRIP {
        return (32515u16 as u64) as *mut u16;
    }
    if code == GRIP_CONNECT || code == GRIP_CURVE_A || code == GRIP_CURVE_B {
        return (32515u16 as u64) as *mut u16;
    }
    if code == GRIP_MOVE || code == GRIP_SITE_REFERENCE || code == GRIP_SITE_GATE {
        return (32646u16 as u64) as *mut u16;
    }
    if code == GRIP_SWING || code == GRIP_ROTATE {
        return (32649u16 as u64) as *mut u16;
    }
    {
        let mut i: i32 = 0;
        while i < (*g).n {
            if (*(&raw mut (*g).code as *mut i32).offset(i as isize)) == code {
                let d: V = sub(
                    *(&raw mut (*g).at as *mut V).offset(i as isize),
                    (*g).center,
                );
                let sector: i32 =
                    (floor((atan2(d.y, d.x) * 4.0f64) / 3.141592653589793f64 + 0.5f64 + 4.0f64)
                        as i32)
                        & 3;
                return if sector == 0 {
                    ((32644u16 as u64) as *mut u16)
                } else {
                    (if sector == 1 {
                        ((32642u16 as u64) as *mut u16)
                    } else {
                        (if sector == 2 {
                            ((32645u16 as u64) as *mut u16)
                        } else {
                            ((32643u16 as u64) as *mut u16)
                        })
                    })
                };
            }
            i += 1;
        }
    }
    return (32512u16 as u64) as *mut u16;
}

#[no_mangle]
pub unsafe extern "C" fn snap_rotation(angle: f64, ctrl: bool, shift: bool) -> f64 {
    if (ctrl as i32) != 0 || (!shift && !option(app.prefs, c"angleSnaps".as_ptr().cast_mut(), true))
    {
        return remainder(angle, 2.0f64 * 3.141592653589793f64);
    }
    let step: f64 = ((if (shift as i32) != 0 {
        45.0f64
    } else {
        clamp(
            number(app.prefs, c"angleStep".as_ptr().cast_mut(), 15.0f64),
            0.01f64,
            180.0f64,
        )
    }) * 3.141592653589793f64)
        / 180.0f64;
    return remainder(
        floor(angle / step + 0.5f64) * step,
        2.0f64 * 3.141592653589793f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn grip_angle(center: V, start: V, dest: V, ctrl: bool, shift: bool) -> f64 {
    let a: V = sub(start, center);
    let b: V = sub(dest, center);
    if length(a) < 1e-08f64 || length(b) < 1e-08f64 {
        return 0.0f64;
    }
    return snap_rotation(atan2(cross(a, b), dot(a, b)), ctrl, shift);
}

unsafe fn resize_jamb(o: *mut Json, w: *mut Json, grip: i32, dest: V) -> bool {
    if !get(o, c"mulled".as_ptr().cast_mut()).is_null() {
        return false;
    }
    let pos: f64 = num(o, c"offset".as_ptr().cast_mut());
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let mut first: f64 = 0.0;
    let mut last: f64 = 0.0;
    wall_stretch(plan(), w, pos, &raw mut first, &raw mut last);
    let margin: f64 = fmin(
        num(w, c"thickness".as_ptr().cast_mut()) / 2.0f64 + 1.0f64,
        (last - first) / 4.0f64,
    );
    let mut lo: f64 = first + margin;
    let mut hi: f64 = last - margin;
    let h: f64 = num(w, c"height".as_ptr().cast_mut());
    let rise: f64 = number(w, c"heightB".as_ptr().cast_mut(), h) - h;
    if fabs(rise) > 1e-06f64 {
        let limit: f64 =
            (((num(o, c"sill".as_ptr().cast_mut()) + num(o, c"height".as_ptr().cast_mut())) - h)
                * length(vec(w)))
                / rise;
        if rise > 0.0f64 {
            lo = fmax(lo, limit);
        } else {
            hi = fmin(hi, limit);
        }
    }
    let ops: *mut Json = get(plan(), c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let other: *mut Json = at(ops, i);
                if !is(other, c"wallId".as_ptr().cast_mut(), id(w)) || strcmp(id(other), id(o)) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: f64 = num(other, c"offset".as_ptr().cast_mut());
                let r: f64 = num(other, c"width".as_ptr().cast_mut()) * 0.5f64 + 2.0f64;
                if x < pos {
                    lo = fmax(lo, x + r);
                } else {
                    hi = fmin(hi, x - r);
                }
            }
            i += 1;
        }
    }
    let fixed: f64 = pos
        + (if grip == GRIP_JAMB_A {
            0.5f64
        } else {
            (-0.5f64)
        }) * width;
    if hi <= lo || fixed < lo - 1e-05f64 || fixed > hi + 1e-05f64 {
        return false;
    }
    let x: f64 = dot(sub(dest, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w)));
    let mut end: f64 = first + floor((x - first) + 0.5f64);
    if x >= fixed {
        end = clamp(end, fmin(fixed + 12.0f64, hi), hi);
    } else {
        end = clamp(end, lo, fmax(lo, fixed - 12.0f64));
    }
    if fabs(end - fixed) < 1.0f64 {
        return false;
    }
    setnum(o, c"offset".as_ptr().cast_mut(), (end + fixed) * 0.5f64);
    setnum(o, c"width".as_ptr().cast_mut(), fabs(end - fixed));
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn drag_shape(
    o: *mut Json,
    grip: i32,
    dest: V,
    ctrl: bool,
    shift: bool,
) -> bool {
    if (o.is_null() || !(fpclassify(2, 1, -1i32, -2i32, 0, (dest.x + dest.y) as f64) <= 0)) {
        return false;
    }
    if !get(o, c"src".as_ptr().cast_mut()).is_null() && !cad_source_data(plan(), o).is_null() {
        return resize_import(o, grip, app.start, dest, shift);
    }
    if grip == GRIP_ROTATE
        && !get(o, c"def".as_ptr().cast_mut()).is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        let angle: f64 = grip_angle(
            pt(o, c"at".as_ptr().cast_mut()),
            app.start,
            dest,
            ctrl,
            shift,
        );
        setnum(
            o,
            c"angle".as_ptr().cast_mut(),
            remainder(
                num(o, c"angle".as_ptr().cast_mut()) + angle,
                2.0f64 * 3.141592653589793f64,
            ),
        );
        return true;
    }
    if grip == GRIP_SITE_REFERENCE && !get(o, c"refPoint".as_ptr().cast_mut()).is_null() {
        setpt(o, c"refPoint".as_ptr().cast_mut(), dest);
        return true;
    }
    if grip == GRIP_SITE_GATE {
        return drag_gate(o, app.start, dest);
    }
    if grip == GRIP_SITE_RADIUS
        && !get(o, c"c".as_ptr().cast_mut()).is_null()
        && !get(o, c"r".as_ptr().cast_mut()).is_null()
    {
        setnum(
            o,
            c"r".as_ptr().cast_mut(),
            clamp(
                round(dist(dest, pt(o, c"c".as_ptr().cast_mut()))),
                6.0f64,
                1000000.0f64,
            ),
        );
        return true;
    }
    if !get(o, c"type".as_ptr().cast_mut()).is_null()
        && !find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(o)).is_null()
    {
        return drag_stair(o, grip, dest, ctrl, shift);
    }
    if grip == GRIP_SWING || grip == GRIP_JAMB_A || grip == GRIP_JAMB_B {
        let w: *mut Json = host(plan(), o);
        if w.is_null() {
            return false;
        }
        if grip != GRIP_SWING {
            return resize_jamb(o, w, grip, dest);
        }
        return swing_drag(o, w, dest);
    }
    if get(o, c"catalogId".as_ptr().cast_mut()).is_null()
        || get(o, c"x".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    if grip == GRIP_ROTATE {
        let dir: V = sub(dest, xy(o));
        if length(dir) < 1e-08f64 {
            return false;
        }
        let angle: f64 = atan2(dir.y, dir.x)
            + (if (device_connectable(o) as i32) != 0 {
                (3.141592653589793f64 / 2.0f64)
            } else {
                ((-3.141592653589793f64) / 2.0f64)
            });
        setnum(
            o,
            c"rotation".as_ptr().cast_mut(),
            snap_rotation(angle, ctrl, shift),
        );
        return true;
    }
    if grip < GRIP_CORNER || grip >= GRIP_END {
        return false;
    }
    let mut signs: [[i32; 2]; 8] = [
        [-1i32, -1i32],
        [1, -1i32],
        [1, 1],
        [-1i32, 1],
        [0, -1i32],
        [1, 0],
        [0, 1],
        [-1i32, 0],
    ];
    let sx: i32 = *((&raw mut signs as *mut [i32; 2]).offset((grip - GRIP_CORNER) as isize)
        as *mut i32)
        .offset(0isize);
    let sy: i32 = *((&raw mut signs as *mut [i32; 2]).offset((grip - GRIP_CORNER) as isize)
        as *mut i32)
        .offset(1isize);
    let u: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
    let d: V = perp(u);
    let mut w: f64 = num(o, c"width".as_ptr().cast_mut());
    let mut h: f64 = num(o, c"depth".as_ptr().cast_mut());
    let fixed: V = sub(
        xy(o),
        add(
            mul(u, (sx as f64) * w * 0.5f64),
            mul(d, (sy as f64) * h * 0.5f64),
        ),
    );
    let delta: V = sub(dest, fixed);
    let options: *mut Json = get(settings(plan()), c"cabinets".as_ptr().cast_mut());
    let stepped: bool = grip >= GRIP_EDGE
        && !cabinet_type(o).is_null()
        && (flag(options, c"useResizeIncrement".as_ptr().cast_mut()) as i32) != 0;
    let step: f64 = if (stepped as i32) != 0 {
        clamp(
            number(options, c"resizeIncrement".as_ptr().cast_mut(), 3.0f64),
            0.0625f64,
            120.0f64,
        )
    } else {
        1.0f64
    };
    let min_width: f64 = if (stepped as i32) != 0 {
        fmax(
            step,
            clamp(
                number(options, c"minWidth".as_ptr().cast_mut(), 9.0f64),
                0.0625f64,
                120.0f64,
            ),
        )
    } else {
        1.0f64
    };
    if sx != 0 {
        w = clamp(
            floor(((sx as f64) * dot(delta, u)) / step + 0.5f64) * step,
            min_width,
            100000.0f64,
        );
    }
    if sy != 0 {
        h = clamp(
            floor(((sy as f64) * dot(delta, d)) / step + 0.5f64) * step,
            step,
            100000.0f64,
        );
    }
    setnum(o, c"width".as_ptr().cast_mut(), w);
    setnum(o, c"depth".as_ptr().cast_mut(), h);
    setxy(
        o,
        add(
            fixed,
            add(
                mul(u, (sx as f64) * w * 0.5f64),
                mul(d, (sy as f64) * h * 0.5f64),
            ),
        ),
    );
    return true;
}
