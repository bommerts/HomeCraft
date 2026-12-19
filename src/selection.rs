use crate::*;
use std::ffi::CStr;
const POINTS: [*mut i8; 14] = [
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
];
const PATHS: [*mut i8; 9] = [
    c"pts".as_ptr().cast_mut(),
    c"mid".as_ptr().cast_mut(),
    c"outline".as_ptr().cast_mut(),
    c"points".as_ptr().cast_mut(),
    c"polygon".as_ptr().cast_mut(),
    c"vertices".as_ptr().cast_mut(),
    c"path".as_ptr().cast_mut(),
    c"breaks".as_ptr().cast_mut(),
    c"perimeter".as_ptr().cast_mut(),
];
#[no_mangle]
pub unsafe extern "C" fn item_bounds(o: *mut Json) -> Bounds {
    let mut b: Bounds = Bounds::default();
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
        let mut q: [V; 32] = [V::default(); 32];
        let n: i32 = pier_outline(o, &raw mut q as *mut V);
        {
            let mut k: i32 = 0;
            while k < n {
                include(&raw mut b, q[k as usize]);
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
        return stair_layout(plan(), o, None, null_mut::<c_void>()).box_;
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
            let mut q: [V; 24] = [V::default(); 24];
            let n: i32 = sky_outline(o, r, &raw mut q as *mut V);
            {
                let mut i: i32 = 0;
                while i < n {
                    include(&raw mut b, q[i as usize]);
                    i += 1;
                }
            }
            return b;
        }
    }
    if o == living_label() {
        let mut at0: V = V::default();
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
    let mut a0: V = V::default();
    let mut b0: V = V::default();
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
        let wall = PlanRef::from_raw(w);
        let region = PlanRef::from_raw(o);
        let off = mul(
            perp(unit(wall.direction())),
            region_side(region) as f64 * wall.num(c"thickness") * 0.5,
        );
        for span in region_on_wall(PlanRef::from_raw(plan()).field(c"walls"), wall, region) {
            include(&raw mut b, add(wall.along(span.lo), off));
            include(&raw mut b, add(wall.along(span.hi), off));
        }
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
        let mut q: [V; 4] = [V::default(); 4];
        ceiling_corners(o, &raw mut q as *mut V);
        {
            let mut k: i32 = 0;
            while k < 4 {
                include(&raw mut b, q[k as usize]);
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
            'cycle10: while i < app().faces.get().n {
                if (*app().faces.get().room.offset(i as isize)).tag == o {
                    pos = (*app().faces.get().room.offset(i as isize)).label;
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
        let mut corners: [V; 4] = [V::default(); 4];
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
                include(&raw mut b, corners[k as usize]);
                k += 1;
            }
        }
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 14]>() / size_of::<*mut i8>()) as i32)) {
            {
                let value: *mut Json = get(o, POINTS[j as usize]);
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
                let a: *mut Json = get(o, PATHS[j as usize]);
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
    let mut b: Bounds = Bounds::default();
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

fn middle(b: Bounds) -> V {
    return mul(add(b.lo, b.hi), 0.5f64);
}

fn direction(mut p: V, t: Transform) -> V {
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
pub extern "C" fn mapped(p: V, t: Transform) -> V {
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
    let mut start: V = V::default();
    let mut end: V = V::default();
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
            transform_point(get(o, POINTS[j as usize]), t);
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
                let a: *mut Json = get(o, PATHS[j as usize]);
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
                let holes: *mut Json = get(o, cut[j as usize]);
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
            ..Default::default()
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
                let list: *mut Json = get(p, sets[k as usize]);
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
    if (app().sel.get().is_null()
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
    let mut living: V = V::default();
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
    if ((with_walls as i32) != 0 && !shift_walls(t, None, null_mut::<c_void>())) {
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
    let clip: *mut Json = app().clipboard.get();
    app().clipboard.set(selection_clip(false));
    if app().clipboard.get().is_null() {
        app().clipboard.set(clip);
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
            unset(app().clipboard.get(), resources[i as usize]);
            i += 1;
        }
    }
    let mut total: i32 = 0;
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while !object_group_name(i).is_null() {
            n += count(get(app().clipboard.get(), object_group_name(i)));
            i += 1;
        }
    }
    let mut ok: bool = (n > 0
        && n * copies <= ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1);
    let payload: *mut i8 = encode(app().clipboard.get());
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
                                    let old = total;
                                    total += 1;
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
    drop(app().clipboard.get());
    app().clipboard.set(clip);
    if (ok as i32) != 0 && total > 0 {
        select_one(*created.offset(0isize));
        {
            let mut i: i32 = 1;
            while i < total {
                app().add_secondary(*created.offset(i as isize));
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
fn align_coordinate(bounds: Bounds, how: usize) -> f64 {
    let c = middle(bounds);
    [
        bounds.lo.x,
        bounds.hi.x,
        bounds.lo.y,
        bounds.hi.y,
        c.x,
        c.y,
        c.x,
        c.y,
    ][how]
}

fn align_positions(
    positions: &mut [Position],
    bounds: Bounds,
    how: usize,
    mut move_item: impl FnMut(*mut Json, V) -> bool,
) -> bool {
    if positions.len() < 2 || how > 7 {
        return false;
    }
    if how >= 6 {
        crt_sort(positions, |a, b| {
            compare_measure(a.coordinate, b.coordinate)
        });
    }
    let first = positions[0].coordinate;
    let last = positions.len() - 1;
    let span = positions[last].coordinate - first;
    let target = align_coordinate(bounds, how);
    for (i, item) in positions.iter().enumerate() {
        let goal = if how < 6 {
            target
        } else {
            first + span * i as f64 / last as f64
        };
        let d = goal - item.coordinate;
        let delta = if matches!(how, 0 | 1 | 4 | 6) {
            v(d, 0.0)
        } else {
            v(0.0, d)
        };
        if d.abs() > 1e-7 && !move_item(item.o, delta) {
            return false;
        }
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn align_items(how: i32) -> bool {
    let n = selection_count();
    if n < 2 || !(0..=7).contains(&how) {
        return false;
    }
    let bounds = selection_bounds();
    let mut positions = Vec::with_capacity(n as usize);
    for i in 0..n {
        let o = selected_at(i);
        let r = item_bounds(o);
        if !r.valid {
            return false;
        }
        positions.push(Position {
            o,
            coordinate: align_coordinate(r, how as usize),
        });
    }
    align_positions(&mut positions, bounds, how as usize, |o, d| {
        translate(o, d, 0, v(0., 0.))
    })
}

#[no_mangle]
pub unsafe extern "C" fn edit_hint() -> *mut u16 {
    'cases1: {
        match app().edit_mode.get() {
            LAYER_PICK => {
                return wide_ptr!("Pick the source layer from an object");
            }
            LAYER_PAINT => {
                // The native status bar reads this until the next hint on its UI thread.
                thread_local! {static BUFFER: std::cell::Cell<[u16;384]>=const {std::cell::Cell::new([0;384])};}
                let mut hint = [0u16; 384];
                let mut name: [u16; 256] = [0; 256];
                wide_source(
                    &mut name,
                    if (*(app().picked_layer.as_ptr().cast::<i8>()) as i32) != 0 {
                        layer_display_name(app().picked_layer.as_ptr().cast::<i8>())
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
                return BUFFER.with(|buffer| {
                    buffer.set(hint);
                    buffer.as_ptr().cast()
                });
            }
            ADD_BREAK => {
                return wide_ptr!("Click the point to insert a break");
            }
            POSITION_PASTE => {
                return wide_ptr!("Click the new center for the copy. Esc finishes");
            }
            POINT_MOVE => {
                return if app().edit_step.get() != 0 {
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
    let mut delta: V = sub(snapped, middle(app().paste.get().box_));
    if !ctrl && (option(app().prefs.get(), c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0 {
        let grid: f64 = clamp(
            number(
                app().prefs.get(),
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
    {
        let value = delta;
        app().paste.update(|mut state| {
            state.delta = value;
            state
        });
    };
    {
        let value = true;
        app().paste.update(|mut state| {
            state.placed = value;
            state
        });
    };
}

unsafe fn center_on_wall(w: *mut Json, p: V) {
    let axis: V = unit(vec(w));
    let along0: f64 = dot(sub(p, pt(w, c"a".as_ptr().cast_mut())), axis);
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    wall_stretch(plan(), w, along0 + 1e-06f64, &raw mut lo, &raw mut hi);
    let target: f64 = (lo + hi) / 2.0f64;
    // Opening placement and the group transform temporarily use different
    // selections. Save the original order before changing the active group.
    let saved: Vec<_> = (0..selection_count()).map(|i| selected_at(i)).collect();
    let Some((&first, rest)) = saved.split_first() else {
        return;
    };
    let mut others = 0;
    let mut ok = true;
    let mut edited = false;
    for &o in &saved {
        if item_locked(o) {
            continue;
        }
        let item = PlanRef::from_raw(o);
        let opening = [c"wallId", c"offset", c"width"]
            .into_iter()
            .all(|key| !item.field(key).is_null());
        if opening {
            let offset = item.num(c"offset");
            if host(plan(), o) == w && (lo..=hi).contains(&offset) {
                ok = place_opening(plan(), w, o, target);
                if !ok {
                    break;
                }
                edited = true;
            }
        } else {
            if others == 0 {
                app().sel.set(o);
            } else {
                app().others.as_array_of_cells()[others - 1].set(o);
            }
            others += 1;
        }
    }
    if ok && others > 0 {
        app().others_count.set((others - 1) as i32);
        let b = selection_bounds();
        if b.valid {
            let shift = target - dot(sub(middle(b), pt(w, c"a".as_ptr().cast_mut())), axis);
            ok = transform_selection(mul(axis, shift), 0.0, middle(b), false);
            edited = true;
        }
    }
    app().sel.set(first);
    app().others_count.set(rest.len() as i32);
    for (cell, &item) in app().others.as_array_of_cells().iter().zip(rest) {
        cell.set(item);
    }
    edit_mode(0);
    if (edited as i32) != 0 || !ok {
        changed(ok);
    }
}

#[no_mangle]
pub unsafe extern "C" fn edit_click(p: V) -> bool {
    let mode: i32 = app().edit_mode.get();
    if mode == 0 || mode == PAN_TOOL || mode == ZOOM_REGION {
        return false;
    }
    if mode == POSITION_PASTE {
        hover_paste(
            p,
            (app().press_keys.get() & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
        );
        let shift: V = app().paste.get().delta;
        edit_mode(0);
        if !app().clipboard.get().is_null() {
            snprintf(
                app().action.as_ptr().cast::<i8>(),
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
                app().picked_layer.as_ptr().cast::<i8>(),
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
            let dest: *mut i8 = if (*(app().picked_layer.as_ptr().cast::<i8>()) as i32) != 0 {
                (app().picked_layer.as_ptr().cast::<i8>())
            } else {
                default_layer(o)
            };
            if strcmp(object_layer(plan(), o, default_layer(o)), dest) == 0 {
                return true;
            }
            assign_layer(o, app().picked_layer.as_ptr().cast::<i8>());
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
            o = app().sel.get();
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
            if !split_path_at(PlanEdit::from_raw(o), p) {
                return true;
            }
        }
    } else if mode == POINT_MOVE {
        if app().edit_step.get() == 0 {
            app().edit_start.set(p);
            app().edit_step.set(1);
            update_ui();
            return true;
        }
        ok = transform_selection(
            sub(p, app().edit_start.get()),
            0.0f64,
            v(0.0f64, 0.0f64),
            false,
        );
    } else {
        if get(o, c"a".as_ptr().cast_mut()).is_null() || get(o, c"b".as_ptr().cast_mut()).is_null()
        {
            o = nearest_wall(
                p,
                24.0f64 / tool_zoom(),
                if mode == PARALLEL_ITEM {
                    app().sel.get()
                } else {
                    null_mut::<Json>()
                },
            );
        }
        if o.is_null() || (mode == PARALLEL_ITEM && o == app().sel.get()) {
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
            let u: V = vec(app().sel.get());
            let r: f64 = if !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null() {
                atan2(u.y, u.x)
            } else {
                num(app().sel.get(), c"rotation".as_ptr().cast_mut())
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
                enable_inspector_field(h, steps[i as usize], (*allowed).rotate);
                if ((*allowed).rotate as i32) != 0 && (flag(changes, steps[i as usize]) as i32) != 0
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
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"dy".as_ptr().cast_mut(),
            label: wide_ptr!("Move vertically"),
            type_: DISTANCE,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"angle".as_ptr().cast_mut(),
            label: wide_ptr!("Clockwise angle (degrees)"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -36000i32 as f64,
            max: 36000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"copies".as_ptr().cast_mut(),
            label: wide_ptr!("Copies (0 moves selection)"),
            type_: INTEGER,
            initial: 0.0f64,
            min: 0.0f64,
            max: 200.0f64,
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
        ..Default::default()
    };
    ui.context = &raw mut allowed as *mut c_void;
    ui.on_edit = Some(transform_changes);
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
                    if (app().have_click.get() as i32) != 0 {
                        app().last_click.get()
                    } else {
                        app().mouse.get()
                    },
                    app().sel.get(),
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
                        list_row(rows, names[i as usize], c"".as_ptr().cast_mut());
                        i += 1;
                    }
                }
                let n: i32 = ChoicePrompt::read(
                    wide_str!("Align and Distribute"),
                    PlanRef::from_raw(rows),
                    0,
                    wide_str!("Apply"),
                )
                .show(null_mut::<c_void>());
                drop(rows);
                if n >= 0 {
                    changed(align_items(n));
                }
                break 'cases1;
            }
            TRANSFORM => {
                if !app().sel.get().is_null()
                    && (selection_count() > 1
                        || app().sel.get() != get(plan(), c"foundation".as_ptr().cast_mut()))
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
                if app().edit_mode.get() == POSITION_PASTE {
                    edit_mode(0);
                }
                if !app().clipboard.get().is_null() {
                    changed(paste_selection(v(0.0f64, 0.0f64)));
                }
            }
            MULTIPLE_COPY | COPY_POSITION => {
                if !app().sel.get().is_null() {
                    let next: i32 = if app().copy_mode.get() == cmd { 0 } else { cmd };
                    set_tool(SELECT_TOOL);
                    app().copy_mode.set(next);
                    update_ui();
                    redraw();
                }
            }
            POSITION_PASTE => {
                if !app().clipboard.get().is_null() {
                    edit_mode(POSITION_PASTE);
                }
            }
            POINT_MOVE | CENTER_ITEM | PARALLEL_ITEM | REFLECT_ITEM | ADD_BREAK => {
                if !app().sel.get().is_null() || cmd == ADD_BREAK {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum PathKind {
    Walk,
    Cad,
    Roof,
    Terrain,
    Molding,
    Shape,
}

#[derive(Clone, Copy)]
struct PathSpec {
    kind: PathKind,
    open: bool,
    run: bool,
    site: bool,
    cad_midpoints: bool,
    available: bool,
}

impl PathSpec {
    fn describe(o: PlanRef<'_>, group: &std::ffi::CStr, run: bool) -> Self {
        let mut kind = PathKind::Shape;
        let mut available = false;
        let walk = !o.field(c"points").is_null() && !o.field(c"speed").is_null();
        let site = site_path_group(group);
        let closed = o.flag(c"closed");
        let name = o.text(c"kind").to_bytes();
        let open = if walk {
            !closed
        } else if name == b"arrow" {
            true
        } else if group == c"cadShapes" && !o.field(c"pts").is_null() {
            !closed
        } else {
            site_open_path(o, group)
                || (!closed && matches!(group.to_bytes(), b"moldingPolylines" | b"mepRuns"))
        };
        if !o.field(c"baseA").is_null()
            && o.field(c"dormerId").is_null()
            && (3..=2048).contains(&o.field(c"outline").count())
        {
            kind = PathKind::Roof;
            available = true;
        } else if walk && (2..=4096).contains(&o.field(c"points").count()) {
            kind = PathKind::Walk;
            available = true;
        } else if group == c"terrain" {
            kind = PathKind::Terrain;
            available = true;
        } else {
            let n = o.field(c"pts").count();
            if (2..=2048).contains(&n) {
                kind = match group.to_bytes() {
                    b"cadShapes" => PathKind::Cad,
                    b"moldingPolylines" => PathKind::Molding,
                    _ => PathKind::Shape,
                };
                available = site
                    || matches!(name, b"arrow" | b"cloud")
                    || matches!(
                        group.to_bytes(),
                        b"cadShapes" | b"moldingPolylines" | b"mepRuns"
                    )
                    || (n >= 3 && matches!(group.to_bytes(), b"countertops" | b"slabs"));
            }
        }
        Self {
            kind,
            open,
            run,
            site,
            available,
            cad_midpoints: !matches!(name, b"arc" | b"line" | b"spline"),
        }
    }

    fn key(self) -> &'static std::ffi::CStr {
        match self.kind {
            PathKind::Walk => c"points",
            PathKind::Roof => c"outline",
            PathKind::Terrain => c"perimeter",
            _ => c"pts",
        }
    }

    fn grip(self, points: PlanRef<'_>, q: V, zoom: f64, radius: i32, cad: bool) -> i32 {
        let n = points.count();
        let spacing = if self.run {
            36.0
        } else if self.site {
            28.0
        } else {
            22.0
        };
        for mid in [false, true] {
            if mid && cad && !self.cad_midpoints {
                break;
            }
            for i in 0..n {
                let a = points.at(i).xy();
                let center = if mid {
                    if self.open && i + 1 == n {
                        break;
                    }
                    let b = points.at((i + 1) % n).xy();
                    if dist(a, b) * zoom < spacing {
                        continue;
                    }
                    mul(add(a, b), 0.5)
                } else {
                    a
                };
                if dist(q, center) * zoom < f64::from(radius) + if mid { 2.0 } else { 4.0 } {
                    return i
                        .checked_mul(2)
                        .and_then(|base| base.checked_add(100 + i32::from(mid)))
                        .unwrap_or(0);
                }
            }
        }
        0
    }
}

pub(crate) struct PathHandles {
    pub(crate) points: Vec<V>,
    pub(crate) open: bool,
    pub(crate) run: bool,
    pub(crate) site: bool,
}

impl Default for PathHandles {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            open: false,
            run: false,
            site: false,
        }
    }
}

/// # Safety
/// Called by the editor with a live object. Only site_perimeter may
/// manufacture a temporary boundary. Complete that operation before taking
/// the short read borrow passed to the consumer.
unsafe fn read_path<T>(o: *mut Json, read: impl FnOnce(PathSpec, PlanRef<'_>) -> T) -> T {
    let info = unsafe {
        let object = PlanRef::from_raw(o);
        let group = entity_location(PlanRef::from_raw(plan()), object).map_or(c"", |(key, _)| key);
        let run = !object.is_null()
            && !run_definition(PlanRef::from_raw(scene_library().data), object).is_null();
        PathSpec::describe(object, group, run)
    };
    let points = if !info.available {
        PlanRef::empty()
    } else if info.kind == PathKind::Terrain {
        let shape = unsafe { PlanRef::from_raw(site_perimeter(o)) };
        if (2..=2048).contains(&shape.count()) {
            shape
        } else {
            PlanRef::empty()
        }
    } else {
        unsafe { PlanRef::from_raw(o) }.field(info.key())
    };
    read(info, points)
}

/// # Safety
/// The selection must be readable for this short copy on the editor thread.
pub(crate) unsafe fn selected_handles(o: *mut Json) -> PathHandles {
    unsafe {
        read_path(o, |info, list| PathHandles {
            points: list.children().map(PlanRef::xy).collect(),
            open: info.open,
            run: info.run,
            site: info.site,
        })
    }
}

/// # Safety
/// The object and current plan must be live on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn open_edit_path(o: *mut Json) -> bool {
    // SAFETY: no mutation occurs during classification.
    let object = unsafe { PlanRef::from_raw(o) };
    let group = entity_location(unsafe { PlanRef::from_raw(plan()) }, object)
        .map_or(c"", |(group, _)| group);
    PathSpec::describe(object, group, false).open
}

/// # Safety
/// The returned array is borrowed from the object or the terrain cache.
/// The caller must finish reading it before further editor operations.
#[no_mangle]
pub unsafe extern "C" fn editable_ring(o: *mut Json) -> *mut Json {
    unsafe { read_path(o, |_, list| list.as_ptr().cast_mut()) }
}

/// # Safety
/// Called on the UI thread with the current live selection.
pub(crate) unsafe fn selected_grip(o: *mut Json, q: V) -> i32 {
    let cad = unsafe { cad_selected(o) };
    let radius = unsafe { handle_radius() };
    let zoom = tool_zoom();
    unsafe { read_path(o, |info, points| info.grip(points, q, zoom, radius, cad)) }
}

/// # Safety
/// The selection and point list must be live on the UI thread.
#[no_mangle]
pub unsafe extern "C" fn ring_grip(pts: *mut Json, q: V) -> i32 {
    if pts.is_null() || !on_editor_thread() {
        return 0;
    }
    let o = app().sel.get();
    // SAFETY: classify without touching the automatic terrain boundary, since
    // the input may already point to the cache produced by editable_ring.
    let object = unsafe { PlanRef::from_raw(o) };
    let group = entity_location(unsafe { PlanRef::from_raw(plan()) }, object)
        .map_or(c"", |(group, _)| group);
    let info = PathSpec::describe(object, group, !unsafe { run_info(o) }.is_null());
    unsafe {
        info.grip(
            PlanRef::from_raw(pts),
            q,
            tool_zoom(),
            handle_radius(),
            cad_selected(o),
        )
    }
}

#[derive(Clone, Copy)]
struct VertexEdit {
    index: i32,
    split: bool,
    dest: V,
}

impl VertexEdit {
    fn decode(handle: i32, dest: V, count: i32) -> Option<Self> {
        let code = handle.checked_sub(100).filter(|&n| n >= 0)?;
        let index = code / 2;
        (index < count && (dest.x + dest.y).is_finite()).then_some(Self {
            index,
            split: code % 2 == 1,
            dest,
        })
    }

    fn draft(self, info: PathSpec, points: PlanRef<'_>, arc: bool) -> Option<json::Owned> {
        let i = self.index;
        if points.kind() != ARRAY
            || !(0..points.count()).contains(&i)
            || (self.split && info.open && i + 1 == points.count())
        {
            return None;
        }
        let mut edited = points.duplicate()?;
        if self.split {
            if !edited.edit().insert_owned(i + 1, owned_point(self.dest)) {
                return None;
            }
        } else {
            edited.edit().at(i).set_xy(self.dest);
        }
        let list = edited.view();
        let n = list.count();
        let point = |k| list.at(k).xy();
        match info.kind {
            PathKind::Walk => {
                if n > 4096 {
                    return None;
                }
                for j in i32::from(info.open)..n {
                    if dist(point(j), point(if j == 0 { n - 1 } else { j - 1 })) < 0.5 {
                        return None;
                    }
                }
            }
            PathKind::Cad if arc => {
                if self.split || n < 3 {
                    return None;
                }
                arc_through(point(0), point(1), point(2))?;
            }
            PathKind::Cad => (),
            _ if info.open => {
                if (1..n).any(|j| dist(point(j), point(j - 1)) < 0.05) {
                    return None;
                }
            }
            _ => {
                // Validate a coordinate copy so clockwise rings keep their
                // original order and their per-edge flags remain aligned.
                if !(3..=2048).contains(&n) {
                    return None;
                }
                let mut vertices: Vec<_> = list.children().map(PlanRef::xy).collect();
                if outline_area(&vertices) < 0.0 {
                    vertices.reverse();
                }
                if !simple_outline(&vertices) {
                    return None;
                }
            }
        }
        Some(edited)
    }

    fn apply(self, mut object: PlanEdit<'_>, info: PathSpec, draft: json::Owned) {
        if info.kind == PathKind::Cad {
            if self.split && object.view().is(c"kind", c"line") {
                object.set_text(c"kind", c"polyline");
            }
            object.unset(c"box");
            object.unset(c"rect");
        } else if info.kind != PathKind::Walk && self.split {
            let key = if info.kind == PathKind::Molding {
                c"skip"
            } else {
                c"waterfall"
            };
            let mut ends = object.field(key);
            let mut duplicate = false;
            let index = f64::from(self.index);
            for j in 0..ends.view().count() {
                let point = ends.view().at(j);
                if point.kind() != NUMBER {
                    continue;
                }
                let value = point.scalar_number();
                if value > index {
                    ends.at(j).update_scalar(value + 1.0);
                } else if value == index {
                    duplicate = true;
                }
            }
            if duplicate {
                ends.append_owned(json::Owned::number(index + 1.0));
            }
        }
        object.replace(info.key(), draft);
    }
}

/// # Safety
/// Supply the current editable object on the editor thread or a detached
/// copy used to draw a preview. The geometry is never borrowed across edits.
#[no_mangle]
pub unsafe extern "C" fn edit_ring_vertex(o: *mut Json, handle: i32, dest: V) -> bool {
    if handle < 100 || o.is_null() || !on_editor_thread() {
        return false;
    }
    // SAFETY: the current editor owns the document, library and optional
    // terrain cache. Only a detached copy leaves this read pass.
    let arc = unsafe { PlanRef::from_raw(o) }.is(c"kind", c"arc");
    let change = unsafe {
        read_path(o, |info, points| {
            let edit = VertexEdit::decode(handle, dest, points.count())?;
            let draft = if info.run {
                None
            } else {
                Some(edit.draft(info, points, arc)?)
            };
            Some((info, edit, draft))
        })
    };
    let Some((info, edit, draft)) = change else {
        return false;
    };
    let Some(draft) = draft else {
        // SAFETY: run handles belong to the active utility editor.
        return unsafe {
            edit_run_handle(o, handle, app().start.get(), dest, app().drag_ctrl.get())
        };
    };
    if info.kind == PathKind::Roof {
        unsafe { mark_plane(plan(), o) };
    }
    edit.apply(unsafe { PlanEdit::from_raw(o) }, info, draft);
    true
}

fn split_path_at(mut object: PlanEdit<'_>, p: V) -> bool {
    let pts = object.view().field(c"pts");
    let n = pts.count();
    if n < 2 || object.view().is(c"kind", c"arc") {
        return false;
    }
    let mut best = 1e12;
    let mut found = None;
    for i in 1..n + i32::from(object.view().flag(c"closed")) {
        let a = pts.at(i - 1).xy();
        let b = pts.at(i % n).xy();
        let q = closest(p, a, b);
        let distance = dist(p, q);
        if distance < best && dist(a, q) > 0.001 && dist(b, q) > 0.001 {
            best = distance;
            found = Some((i, q));
        }
    }
    let Some((index, q)) = found else {
        return false;
    };
    if !object.field(c"pts").insert_owned(index, owned_point(q)) {
        return false;
    }
    if object.view().is(c"kind", c"line") {
        object.set_text(c"kind", c"polyline");
    }
    object.unset(c"rect");
    object.unset(c"box");
    true
}

#[derive(Clone, Copy)]
struct Subject<'a> {
    object: PlanRef<'a>,
    kind: &'a CStr,
    exterior: bool,
    copy: bool,
    movable: bool,
    reflect: bool,
}

impl<'a> Subject<'a> {
    fn new(group: &'a CStr, object: PlanRef<'a>, exterior: bool) -> Self {
        let kind = kind_for_object(group, object);
        let reflect = group == c"annotations"
            || matches!(
                kind.to_bytes(),
                b"dimension"
                    | b"cad"
                    | b"cad-import"
                    | b"cad-block"
                    | b"countertop"
                    | b"molding-polyline"
                    | b"corner-trim"
                    | b"framing-line"
                    | b"framing-member"
            );
        let movable = !matches!(kind.to_bytes(), b"wire" | b"foundation");
        let copy = movable
            && !matches!(
                kind.to_bytes(),
                b"wall-region" | b"living-area" | b"terrain"
            );
        Self {
            object,
            kind,
            exterior,
            copy,
            movable,
            reflect,
        }
    }

    fn native(self) -> *mut Json {
        self.object.as_ptr().cast_mut()
    }
}

fn roof_normal(
    faces: FaceView<'_>,
    wall: PlanRef<'_>,
    offset: f64,
    building: impl Fn(&Room) -> bool,
) -> Option<V> {
    if wall.is_null() {
        return None;
    }
    let position = (offset >= 0.).then(|| wall.along(offset));
    for edge in faces.edges() {
        if edge.wall != wall.as_ptr().cast_mut() {
            continue;
        }
        if position.is_some_and(|q| dist(q, closest(q, edge.a, edge.b)) > 0.01) {
            continue;
        }
        let [left, right] =
            [edge.left, edge.right].map(|index| faces.room(index).is_some_and(&building));
        if left != right {
            return Some(mul(
                perp(unit(sub(edge.b, edge.a))),
                if left { -1. } else { 1. },
            ));
        }
    }
    None
}

/// # Safety
/// The active face graph and all its room tags must remain valid on this
/// thread. The calculation never sends messages or changes the selection.
unsafe fn current_roof_normal(wall: PlanRef<'_>, offset: f64) -> Option<V> {
    if wall.is_null() || !here(wall.as_ptr().cast_mut()) {
        return None;
    }
    let faces = app().faces.get();
    let library = PlanRef::from_raw(scene_library().data);
    let profiles = RoomProfiles::new(library, library, PlanRef::from_raw(plan()));
    roof_normal(FaceView::from_raw(&faces), wall, offset, |room| {
        // SAFETY: room tags belong to this live graph.
        building_kind(profiles.kind(unsafe { PlanRef::from_raw(room.tag) }))
    })
}

/// # Safety
/// Supply a live editor wall (or null) and, if requested, space for a
/// single direction. The active face graph must remain unchanged.
#[no_mangle]
pub unsafe extern "C" fn roof_edge(w: *mut Json, offset: f64, outside: *mut V) -> bool {
    if !editor_available() {
        return false;
    }
    let Some(normal) = (unsafe { current_roof_normal(PlanRef::from_raw(w), offset) }) else {
        return false;
    };
    if !outside.is_null() {
        unsafe { outside.write(normal) }
    }
    true
}

unsafe fn describe<'a>(drawing: PlanRef<'a>, object: PlanRef<'a>) -> Subject<'a> {
    let raw = object.as_ptr().cast_mut();
    let group = if raw == app().preview_member.get() {
        c"framingMembers"
    } else if let Some((group, _)) = entity_location(drawing, object) {
        group
    } else if !raw.is_null() && on_editor_thread() && automatic_room(raw) {
        c"roomTags"
    } else {
        c""
    };
    let exterior = match kind_for_object(group, object).to_bytes() {
        b"wall" => current_roof_normal(object, -1.).is_some(),
        b"opening" => {
            let wall = drawing.field(c"walls").find_id(object.text(c"wallId"));
            current_roof_normal(wall, object.num(c"offset")).is_some()
                && !wall.field(c"roof").flag(c"gable")
        }
        _ => false,
    };
    Subject::new(group, object, exterior)
}

#[derive(Clone, Copy)]
pub(crate) struct SelectionAction<'a> {
    pub definition: PlanRef<'a>,
    pub cmd: i32,
    pub band: i32,
    pub enabled: bool,
    pub checked: bool,
}

impl SelectionAction<'_> {
    fn native(self) -> EditAction {
        EditAction {
            definition: self.definition.as_ptr().cast_mut(),
            cmd: self.cmd,
            band: self.band,
            enabled: self.enabled,
            checked: self.checked,
        }
    }
}

fn paint_action(a: &mut SelectionAction<'_>, opts: PlanRef<'_>, tool: i32, variant: i32) -> bool {
    if tool != PAINT_TOOL || variant == PAINT_PICK {
        return false;
    }
    let adjust = variant == PAINT_EDIT;
    match a.cmd {
        MAT_COMPONENT..=MAT_WHOLE => {
            let mut scope = opts.text(if adjust { c"adjustScope" } else { c"scope" });
            if scope.is_empty() {
                scope = if adjust { c"plan" } else { c"component" };
            }
            let scopes = [c"component", c"object", c"room", c"floor", c"plan"];
            a.checked = scopes[(a.cmd - MAT_COMPONENT) as usize] == scope;
        }
        MAT_MATCH => a.checked = opts.option(c"match", true),
        _ if adjust => return false,
        MAT_DUPLICATE | MAT_RESTORE => {
            let pick = opts.field(c"material");
            let cleared = !pick.is_null() && pick.kind() == NIL;
            if a.cmd == MAT_DUPLICATE {
                a.enabled = !cleared
            } else {
                a.checked = cleared
            }
        }
        MAT_BLEND => a.checked = opts.flag(c"blend"),
        _ => {}
    }
    true
}

fn matching_types(def: PlanRef<'_>, subjects: &[Subject<'_>]) -> bool {
    let types = def.field(c"types");
    !subjects.is_empty()
        && (subjects.len() == 1 || !def.flag(c"single"))
        && (types.is_null()
            || subjects
                .iter()
                .all(|s| types.children().any(|t| t.as_text() == s.kind)))
}

fn cad_action(a: &mut SelectionAction<'_>, subjects: &[Subject<'_>]) -> bool {
    if a.cmd == CAD_JOIN_CHAINS && subjects.len() < 2 {
        return false;
    }
    a.checked = a.cmd == CAD_CLOSE;
    subjects.iter().all(|s| {
        let item = s.object;
        let kind = item.text(c"kind").to_bytes();
        match a.cmd {
            CAD_CLOSE => {
                a.checked &= item.flag(c"closed");
                matches!(kind, b"polyline" | b"spline") && item.field(c"pts").count() >= 3
            }
            CAD_LINE_ARC => matches!(kind, b"line" | b"arc"),
            CAD_SIMPLIFY => kind == b"polyline",
            CAD_OFFSET => matches!(
                kind,
                b"line" | b"polyline" | b"arc" | b"circle" | b"ellipse"
            ),
            CAD_JOIN_CHAINS => kind == b"line" || (kind == b"polyline" && !item.flag(c"closed")),
            _ => false,
        }
    })
}

fn drawing_action(
    a: &mut SelectionAction<'_>,
    subjects: &[Subject<'_>],
    drawing: PlanRef<'_>,
    profiles: RoomProfiles<'_>,
) -> Option<bool> {
    let first = subjects.first()?.object;
    let n = subjects.len();
    let cmd = a.cmd;
    Some(match cmd {
        ADD_BREAK | PARALLEL_ITEM | POINT_MOVE | CENTER_ITEM | COPY_POSITION | MULTIPLE_COPY
        | TRANSFORM | REFLECT_ITEM | ALIGN_ITEMS => {
            if cmd == REFLECT_ITEM {
                a.enabled = subjects.iter().all(|s| s.reflect);
                true
            } else if cmd == COPY_POSITION || cmd == MULTIPLE_COPY {
                subjects.iter().any(|s| s.copy)
            } else {
                subjects.iter().filter(|s| s.movable).take(2).count()
                    > usize::from(cmd == ALIGN_ITEMS)
            }
        }
        HINGE | SWING => subjects.iter().any(|s| s.object.is(c"kind", c"door")),
        DIM_EXTENSIONS | DIM_TEXT | DIM_MARK => !first.is(c"kind", c"angular"),
        SUN_CLEAR => {
            let shadows = drawing.field(c"sunShadows");
            a.enabled = subjects
                .iter()
                .any(|s| !shadows.field(s.object.id()).is_null());
            true
        }
        ADD_STAIR_BREAK | REMOVE_STAIR_BREAK => {
            !subjects
                .iter()
                .any(|s| matches!(s.object.text(c"type").to_bytes(), b"landing" | b"ramp"))
                && subjects
                    .iter()
                    .any(|s| s.object.option(c"breakline", true) == (cmd == REMOVE_STAIR_BREAK))
        }
        EXPLODE_UNIT => !first.field(c"mulled").is_null(),
        MOLD_ROOM_PATH => profiles.kind(first) != c"exterior",
        EL_RESET_BOW => {
            a.enabled = subjects.iter().any(|s| !s.object.field(c"bow").is_null());
            true
        }
        CAD_BREAK => matches!(
            first.text(c"kind").to_bytes(),
            b"line" | b"polyline" | b"arc" | b"circle"
        ),
        CAD_JOIN | CAD_FILLET | CAD_CHAMFER | CAD_SET_RADIUS => first.is(c"kind", c"line"),
        CAD_MAKE_BLOCK => n >= 2,
        CAD_CLOSE | CAD_LINE_ARC | CAD_SIMPLIFY | CAD_OFFSET | CAD_JOIN_CHAINS => {
            cad_action(a, subjects)
        }
        CAM_PATH => first.is(c"kind", c"perspective"),
        SITE_DEL_REF => {
            a.enabled = !first.field(c"refPoint").is_null();
            true
        }
        GABLE_WINDOW => {
            !drawing.field(c"layerLocks").flag(c"roof-gable-lines")
                && subjects.iter().any(|s| s.exterior)
        }
        GABLE_WALLS | HIP_WALLS => {
            let mut show = false;
            a.checked = cmd == GABLE_WALLS;
            for s in subjects.iter().filter(|s| s.exterior) {
                let roof = s.object.field(c"roof");
                a.checked &= roof.flag(c"gable");
                show |= cmd != HIP_WALLS
                    || roof.flag(c"gable")
                    || roof.flag(c"dutch")
                    || roof.flag(c"shedHigh");
            }
            show
        }
        REPLACE_LIBRARY => subjects.iter().all(|s| s.kind == subjects[0].kind),
        _ => return None,
    })
}

/// # Safety
/// The drawing and each subject must be live in the current editor.
/// The legacy geometry and layer queries here do not dispatch messages,
/// transfer the input, or replace anything in the borrowed trees.
unsafe fn editor_action(
    a: &mut SelectionAction<'_>,
    subjects: &[Subject<'_>],
    drawing: PlanRef<'_>,
) -> bool {
    let Some(&first) = subjects.first() else {
        return false;
    };
    let cmd = a.cmd;
    let p = drawing.as_ptr().cast_mut();
    let item = first.native();
    match cmd {
        PASTE_HOLD => a.enabled = !app().clipboard.get().is_null(),
        MAKE_WELL => a.enabled = needs_stairwell(p, item, stair_layout(p, item, None, null_mut())),
        OPEN_2D | CLOSE_2D | OPEN_3D | CLOSE_3D => {
            let three = cmd >= OPEN_3D;
            let open = matches!(cmd, OPEN_2D | OPEN_3D);
            let key = if three { c"showOpen3d" } else { c"showOpen2d" };
            let mut show = false;
            a.enabled = false;
            for subject in subjects {
                if !operable(subject.native(), three) {
                    continue;
                }
                show = true;
                // SAFETY: the resolver returns a new detail tree, not the opening.
                let details = json::Owned::take_root(opening_details(subject.native()));
                let on = details.as_ref().is_some_and(|row| row.view().flag(key));
                a.enabled |= on != open;
            }
            return show;
        }
        MAKE_UNIT => {
            if subjects.len() < 2 {
                return false;
            }
            a.enabled = can_mull();
        }
        EL_TO_GFCI | EL_TO_110 => {
            let mut change = false;
            for s in subjects {
                let device = PlanRef::from_raw(device_meta(s.native()));
                if !device.is(c"kind", c"outlet")
                    || !device.is(c"mount", c"wall")
                    || !device.field(c"circuit").is_null()
                {
                    return false;
                }
                change |= convertible_outlet(s.native(), cmd == EL_TO_GFCI);
            }
            return change;
        }
        EL_ON | EL_OFF | EL_BRIGHTNESS | EL_LIGHT_SET => {
            return subjects.iter().any(|s| {
                has_lights(s.native())
                    && (matches!(cmd, EL_BRIGHTNESS | EL_LIGHT_SET)
                        || light_state(p, s.native(), null_mut()) == (cmd == EL_OFF))
            })
        }
        EL_SET_DEFAULT => {
            return subjects.len() == 1
                && (first.kind == c"wire" || !device_slot(item, false).is_null())
        }
        CAB_OPEN_DOORS | CAB_CLOSE_DOORS | CAB_OPEN_DRAWERS | CAB_CLOSE_DRAWERS | CAB_GENERATE => {
            let opening = matches!(cmd, CAB_OPEN_DOORS | CAB_OPEN_DRAWERS);
            let field = if cmd <= CAB_CLOSE_DOORS {
                c"openDoors"
            } else {
                c"openDrawers"
            };
            a.enabled = cmd == CAB_GENERATE;
            for s in subjects {
                let o = s.native();
                if cabinet_type(o).is_null() || item_locked(o) {
                    return false;
                }
                if cmd == CAB_GENERATE {
                    if !cabinet(p, o).top {
                        return false;
                    }
                } else if !cabinet_has_fronts(o) {
                    return false;
                }
                a.enabled |= s.object.field(c"props").flag(field) != opening;
            }
        }
        CAB_SET_DEFAULT => return PlanRef::from_raw(cabinet_type(item)).flag(c"standard"),
        WALK_PREVIEW => a.checked = walk_panel_path() == item,
        WALK_KEY_ADD => {
            a.enabled = !item_locked(item);
            a.checked = app().variant.get() == cmd
                && PlanRef::from_raw(app().tool_options.get()).is(c"id", first.object.id());
        }
        WALK_KEY_DELETE => {
            a.enabled = !item_locked(item)
                && first
                    .object
                    .field(c"points")
                    .at(app().picked_frame.get())
                    .field(c"key")
                    .count()
                    > 0;
        }
        REVERSE_WALL => {
            return subjects
                .iter()
                .any(|s| wall_has_layers(drawing, s.object) && !item_locked(s.native()))
        }
        REMOVE_GABLE => {
            return drawing.field(c"gableLines").children().any(|line| {
                !item_locked(line.as_ptr().cast_mut())
                    && subjects.iter().any(|s| covers_opening(line, s.object.id()))
            })
        }
        FRAME_SELECTED => {
            a.enabled = subjects.iter().any(|s| {
                if s.kind == c"room" {
                    let level = drawing
                        .field(c"levels")
                        .find_id(s.object.text(c"levelId"))
                        .as_ptr()
                        .cast_mut();
                    !level.is_null()
                        && (!frame_retained(p, FRAME_FLOOR, level)
                            || !frame_retained(p, FRAME_CEILING, level))
                } else {
                    !frame_retained(
                        p,
                        if s.kind == c"wall" {
                            FRAME_WALL
                        } else {
                            FRAME_ROOF
                        },
                        s.native(),
                    )
                }
            });
        }
        FRAME_PARENT => a.enabled = subjects.iter().any(|s| rebuildable_parent(p, s.native())),
        _ => {}
    }
    true
}

/// # Safety
/// The editor thread must keep its selection, face graph and plan fixed for
/// this query. Results borrow only the supplied command catalog.
pub(crate) unsafe fn selection_actions(
    library: PlanRef<'_>,
    capacity: usize,
) -> Vec<SelectionAction<'_>> {
    if capacity == 0 || !editor_available() || !workspace_active().is_null() || walker_view() {
        return Vec::new();
    }
    let count = selection_count();
    if count == 0 && app().tool.get() != PAINT_TOOL {
        return Vec::new();
    }
    let drawing = PlanRef::from_raw(plan());
    let profiles = RoomProfiles::new(library, library, drawing);
    let subjects: Vec<_> = (0..count)
        .map(|i| describe(drawing, PlanRef::from_raw(selected_at(i))))
        .collect();
    let view = if app().view.get() == PLAN_VIEW {
        c"plan"
    } else {
        c"3d"
    };
    let mut result = Vec::new();
    for definition in library.field(c"editBar").children() {
        if !definition.field(c"view").is_null() && !definition.is(c"view", view) {
            continue;
        }
        let cmd = command_for(library, definition.id().to_bytes());
        if cmd == 0 {
            continue;
        }
        let mut item = SelectionAction {
            definition,
            cmd,
            band: definition.num(c"band") as i32,
            enabled: true,
            checked: false,
        };
        let show = if definition.flag(c"empty") {
            paint_action(
                &mut item,
                PlanRef::from_raw(app().prefs.get()).field(c"materials"),
                app().tool.get(),
                app().variant.get(),
            )
        } else if matching_types(definition, &subjects) {
            item.checked = app().edit_mode.get() == cmd
                || app().variant.get() == cmd
                || app().copy_mode.get() == cmd;
            drawing_action(&mut item, &subjects, drawing, profiles)
                .unwrap_or_else(|| editor_action(&mut item, &subjects, drawing))
        } else {
            false
        };
        if show {
            item.cmd = match cmd {
                EL_ON => EL_SELECTION_ON,
                EL_OFF => EL_SELECTION_OFF,
                other => other,
            };
            result.push(item);
            if result.len() == capacity {
                break;
            }
        }
    }
    result
}

/// # Safety
/// Supply space for capacity native actions on the editor thread. The
/// returned definitions are borrowed until the command catalog is released.
#[no_mangle]
pub unsafe extern "C" fn edit_actions(out: *mut EditAction, capacity: i32) -> i32 {
    if out.is_null() || capacity <= 0 || !editor_available() {
        return 0;
    }
    let actions =
        unsafe { selection_actions(PlanRef::from_raw(scene_library().data), capacity as usize) };
    for (i, action) in actions.iter().enumerate() {
        // SAFETY: the query stops at capacity. Do not read the caller's
        // potentially uninitialized buffer or touch any unused tail.
        unsafe { out.add(i).write(action.native()) };
    }
    actions.len() as i32
}

/* Add in order of priority so a small symbol never hides its move or rotation grip. */

unsafe fn add_grip(g: *mut PlanGrips, code: i32, q: V) {
    if ((*g).n >= ((size_of::<[i32; 12]>() / size_of::<i32>()) as i32)) {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*g).n {
            if ((*g).code[i as usize] != GRIP_ROTATE
                && dist((*g).at[i as usize], q) * tool_zoom() < ((handle_radius() * 2 + 1) as f64))
            {
                return;
            }
            i += 1;
        }
    }
    (*g).at[(*g).n as usize] = q;
    (*g).code[{
        let old = (*g).n;
        (*g).n += 1;
        old
    } as usize] = code;
}

unsafe fn rotate_grip(w: *mut Json, mid: V) -> V {
    let u: V = unit(vec(w));
    let normal: V = perp(u);
    let zoom: f64 = fmax(0.01f64, tool_zoom());
    let reach: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 18.0f64 / zoom;
    let home: V = sub(mid, mul(normal, reach));
    let mut pick0: V = home;
    if !option(
        app().prefs.get(),
        c"temporaryDimensions".as_ptr().cast_mut(),
        true,
    ) {
        return home;
    }
    let mut dims: [Clearance; 8] = [Clearance::default(); 8];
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
                                let mut d: Clearance = dims[((j - 2) / 2) as usize];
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
                                        let mut d: Clearance = dims[i as usize];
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
    let mut h: StairLayout = stair_layout(plan(), o, None, null_mut::<c_void>());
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
                    -(if h.flights[0] != 0 {
                        ((h.flights[0] as f64) * h.tread * 0.5f64)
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
            h.bottom[(if sign < 0.0f64 { 1 } else { 0 }) as usize],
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
        add_grip(g, GRIP_EDGE, mul(add(h.top[0], h.top[1]), 0.5f64));
    } else if is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut()) {
        if h.flights[0] != 0 {
            add_grip(
                g,
                GRIP_EDGE,
                add(origin, rotate(v(0.0f64, h.local.lo.y), angle)),
            );
        }
    } else if h.flights[1] != 0 {
        add_grip(g, GRIP_EDGE, mul(add(h.top[0], h.top[1]), 0.5f64));
    }
    let offset: f64 = if h.flights[0] != 0 {
        (((h.flights[0] as f64) * h.tread) / 4.0f64)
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
    let mut h: StairLayout = stair_layout(plan(), o, None, null_mut::<c_void>());
    let angle: f64 = num(o, c"rotation".as_ptr().cast_mut());
    let w: f64 = num(o, c"width".as_ptr().cast_mut());
    let origin: V = xy(o);
    let local: V = rotate(sub(dest, origin), -angle);
    if grip == GRIP_ROTATE {
        let center: V = add(origin, rotate(middle(h.local), angle));
        let delta: f64 = grip_angle(
            center,
            app().start.get(),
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
            let m: i32 = h.flights[(if (u as i32) != 0 { 0 } else { 1 }) as usize];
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
    let mut g: PlanGrips = PlanGrips::default();
    let o: *mut Json = app().sel.get();
    if o.is_null()
        || (app().printing.get() as i32) != 0
        || app().tool.get() != SELECT_TOOL
        || app().edit_mode.get() != 0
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
            let mut curve: CurveChain = CurveChain::default();
            if (curve_chain(plan(), o, &raw mut curve) as i32) != 0 && curve.count == n {
                let mut whole: bool = true;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if !selected(curve.parts[i as usize]) {
                            whole = false;
                        }
                        i += 1;
                    }
                }
                if whole {
                    add_grip(&raw mut g, GRIP_CURVE_A, curve.points[0]);
                    add_grip(&raw mut g, GRIP_CURVE_B, curve.points[n as usize]);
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
        let mut q: [V; 4] = [V::default(); 4];
        if import_outline(plan(), o, &raw mut q as *mut V) {
            g.center = mul(add(q[0], q[2]), 0.5f64);
            add_grip(&raw mut g, GRIP_MOVE, g.center);
            let edge: V = mul(add(q[0], q[1]), 0.5f64);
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
            if dist(q[2], q[0]) > 0.001f64 {
                add_grip(&raw mut g, GRIP_EDGE, q[2]);
            }
        }
    } else if !get(o, c"def".as_ptr().cast_mut()).is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"cadBlocks".as_ptr().cast_mut()) == 0
    {
        g.center = pt(o, c"at".as_ptr().cast_mut());
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        let mut q: [V; 4] = [V::default(); 4];
        if cad_block_outline(o, &raw mut q as *mut V) {
            let edge: V = mul(add(q[0], q[1]), 0.5f64);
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
        if !item_locked(o) {
            if let Some(shape) = WireShape::read(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(o),
            ) {
                g.center = shape.midpoint();
                add_grip(&mut g, GRIP_MOVE, g.center);
            }
        }
    } else if !get(o, c"type".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(o)) == o
    {
        stair_grips(&raw mut g, o);
    } else if !get(o, c"catalogId".as_ptr().cast_mut()).is_null()
        && !get(o, c"x".as_ptr().cast_mut()).is_null()
    {
        let mut corners: [V; 4] = [V::default(); 4];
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
                add_grip(&raw mut g, GRIP_CORNER + i, corners[i as usize]);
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
                        add(corners[i as usize], corners[((i + 1) % 4) as usize]),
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
        let mut swing: V = V::default();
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
                let diff: V = sub((*g).at[i as usize], q);
                let distance: f64 = fmax(fabs(diff.x), fabs(diff.y)) * tool_zoom();
                if distance <= best {
                    best = distance;
                    code = (*g).code[i as usize];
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
        let mut axis: V = dim_axis(app().sel.get());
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
            if (*g).code[i as usize] == code {
                let d: V = sub((*g).at[i as usize], (*g).center);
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
    if (ctrl as i32) != 0
        || (!shift && !option(app().prefs.get(), c"angleSnaps".as_ptr().cast_mut(), true))
    {
        return remainder(angle, 2.0f64 * 3.141592653589793f64);
    }
    let step: f64 = ((if (shift as i32) != 0 {
        45.0f64
    } else {
        clamp(
            number(app().prefs.get(), c"angleStep".as_ptr().cast_mut(), 15.0f64),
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
        return resize_import(o, grip, app().start.get(), dest, shift);
    }
    if grip == GRIP_ROTATE
        && !get(o, c"def".as_ptr().cast_mut()).is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        let angle: f64 = grip_angle(
            pt(o, c"at".as_ptr().cast_mut()),
            app().start.get(),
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
        return drag_gate(o, app().start.get(), dest);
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

#[cfg(test)]
mod vertex_tests {
    use super::*;
    #[test]
    fn invalid_handles_and_nonfinite_input_are_rejected_before_editing() {
        for handle in [i32::MIN, -1, 0, 99, 108, i32::MAX] {
            assert!(VertexEdit::decode(handle, v(1.0, 2.0), 4).is_none());
        }
        assert!(VertexEdit::decode(100, v(1.0, f64::NAN), 3).is_none());
        assert!(VertexEdit::decode(101, v(f64::INFINITY, 2.0), 3).is_none());
    }

    #[test]
    fn closed_outline_preserves_winding_and_remaps_split_edge_labels() {
        let mut shape = json::Owned::from_bytes(br#"{"pts":[{"x":0,"y":0},{"x":0,"y":50},{"x":50,"y":50},{"x":50,"y":0}],"waterfall":[0,2]}"#).unwrap();
        let info = PathSpec::describe(shape.view(), c"countertops", false);
        let points = shape.view().field(c"pts");
        let edit = VertexEdit::decode(101, v(0.0, 25.0), 4).unwrap();
        let draft = edit.draft(info, points, false).unwrap();
        assert_eq!(points.count(), 4);
        edit.apply(shape.edit(), info, draft);
        let list = shape.view().field(c"pts");
        assert_eq!(list.at(1).num(c"y"), 25.0);
        assert!(outline_area(&list.children().map(PlanRef::xy).collect::<Vec<_>>()) < 0.0);
        assert_eq!(
            shape
                .view()
                .field(c"waterfall")
                .children()
                .map(PlanRef::scalar_number)
                .collect::<Vec<_>>(),
            [0.0, 3.0, 1.0]
        );
        let before = shape.view().stamp(0);
        assert!(VertexEdit::decode(100, v(50., 50.), 5)
            .unwrap()
            .draft(info, list, false)
            .is_none());
        assert_eq!(shape.view().stamp(0), before);
    }

    #[test]
    fn open_paths_ignore_the_closing_edge_and_nearby_repeated_points() {
        let path =
            json::Owned::from_bytes(br#"{"points":[{"x":0},{"x":50},{"x":100,"y":50}],"speed":1}"#)
                .unwrap();
        let info = PathSpec::describe(path.view(), c"walks", false);
        let points = path.view().field(info.key());
        assert!(info.open && info.available);
        assert_eq!(info.grip(points, v(25., 0.), 1., 4, false), 101);
        assert_eq!(info.grip(points, v(50., 25.), 1., 4, false), 0);
        assert!(VertexEdit::decode(105, v(20., 20.), 3)
            .unwrap()
            .draft(info, points, false)
            .is_none());
        assert!(VertexEdit::decode(101, v(0.1, 0.), 3)
            .unwrap()
            .draft(info, points, false)
            .is_none());
    }

    #[test]
    fn cad_breaks_preserve_metadata_and_reject_degenerate_arcs() {
        let mut line = json::Owned::from_bytes(
            br#"{"kind":"line","rect":true,"pts":[{"x":10,"i":1},{"x":50,"i":2}]}"#,
        )
        .unwrap();
        assert!(!split_path_at(line.edit(), v(10., 0.)));
        assert!(split_path_at(line.edit(), v(25., 15.)));
        assert!(line.view().is(c"kind", c"polyline"));
        assert!(line.view().field(c"rect").is_null());
        let points = line.view().field(c"pts");
        assert_eq!(points.at(2).num(c"i"), 2.0);
        assert_eq!(points.at(1).num(c"x"), 25.0);
        let info = PathSpec::describe(line.view(), c"cadShapes", false);
        for handle in [101, 102] {
            let edit = VertexEdit::decode(handle, v(30., 0.), 3).unwrap();
            assert!(edit.draft(info, points, true).is_none());
        }
    }
}

#[cfg(test)]
mod alignment_tests {
    use super::*;
    #[test]
    fn distribution_moves_only_the_middle_item_and_honors_failure() {
        let mut positions = [20., 0., 3.].map(|coordinate| Position {
            o: null_mut(),
            coordinate,
        });
        let mut shifts = Vec::new();
        assert!(align_positions(
            &mut positions,
            Bounds::default(),
            6,
            |_, d| {
                shifts.push((d.x, d.y));
                true
            }
        ));
        assert_eq!(shifts, [(7., 0.)]);
        assert!(!align_positions(
            &mut positions,
            Bounds::default(),
            7,
            |_, _| false
        ));
    }
}

#[cfg(test)]
mod selection_action_tests {
    use super::*;

    fn action(cmd: i32) -> SelectionAction<'static> {
        SelectionAction {
            definition: PlanRef::empty(),
            cmd,
            band: 0,
            enabled: true,
            checked: false,
        }
    }

    #[test]
    fn paint_default_differs_from_a_cleared_material() {
        let mut prefs = json::Owned::empty_object();
        let mut a = action(MAT_DUPLICATE);
        assert!(paint_action(&mut a, prefs.view(), PAINT_TOOL, 0));
        assert!(a.enabled);
        prefs.edit().set_null(c"material");
        assert!(paint_action(&mut a, prefs.view(), PAINT_TOOL, 0));
        assert!(!a.enabled);
        a.cmd = MAT_RESTORE;
        assert!(paint_action(&mut a, prefs.view(), PAINT_TOOL, 0));
        assert!(a.checked);
        assert!(!paint_action(&mut a, prefs.view(), PAINT_TOOL, PAINT_EDIT));
        a.cmd = MAT_WHOLE;
        assert!(paint_action(&mut a, prefs.view(), PAINT_TOOL, PAINT_EDIT));
        assert!(a.checked);
        assert!(!paint_action(&mut a, prefs.view(), PAINT_TOOL, PAINT_PICK));
    }

    #[test]
    fn selection_requires_all_types_and_tracks_closed_and_open_shapes() {
        let selection=json::Owned::from_bytes(br#"[{"kind":"polyline","pts":[1,2,3],"closed":true},{"kind":"spline","pts":[4,5,6]},{"kind":"cloud"}]"#).unwrap();
        let rows = selection.view();
        let one = Subject::new(c"cadShapes", rows.at(0), false);
        let two = Subject::new(c"cadShapes", rows.at(1), false);
        let cloud = Subject::new(c"annotations", rows.at(2), false);
        assert_eq!(cloud.kind, c"revision-cloud");
        assert!(cloud.reflect);
        let def = json::Owned::from_bytes(br#"{"types":["cad"]}"#).unwrap();
        assert!(!matching_types(def.view(), &[]));
        assert!(matching_types(def.view(), &[one, two]));
        assert!(!matching_types(def.view(), &[one, two, cloud]));
        let mut a = action(CAD_CLOSE);
        assert!(cad_action(&mut a, &[one]));
        assert!(a.checked);
        assert!(cad_action(&mut a, &[one, two]));
        assert!(!a.checked);
        a.cmd = CAD_JOIN_CHAINS;
        assert!(!cad_action(&mut a, &[one, two]));
    }

    #[test]
    fn invalid_room_indexes_never_escape_the_face_graph() {
        let wall = json::Owned::from_bytes(br#"{"a":{"x":0,"y":0},"b":{"x":20,"y":0}}"#).unwrap();
        let mut ring = [v(0., 0.), v(10., 0.), v(10., 10.)];
        let mut sides = [0, 0, 0];
        let mut room = Room {
            p: ring.as_mut_ptr(),
            n: 3,
            label: v(5., 3.),
            area: 50.,
            tag: null_mut(),
            edges: sides.as_mut_ptr(),
            standard_area: 50.,
            bounds: ring_bounds(&ring),
        };
        let mut edge = Stretch {
            a: ring[0],
            b: ring[1],
            wall: wall.as_ptr().cast_mut(),
            left: i32::MAX,
            right: i32::MIN,
        };
        let graph = Faces {
            room: &mut room,
            n: 1,
            edge: &raw mut edge,
            edges: 1,
            ..Default::default()
        };
        let normal = |graph: &Faces, offset| {
            // SAFETY: these stack-backed room and edge slices are only read during this call.
            roof_normal(
                unsafe { FaceView::from_raw(graph) },
                wall.view(),
                offset,
                |_| true,
            )
        };
        assert!(normal(&graph, -1.).is_none());
        edge.left = 0;
        assert!(normal(&graph, 15.).is_none());
        assert!(dist(normal(&graph, 5.).unwrap(), v(0., -1.)) < 1e-9);
        edge.right = 0;
        assert!(normal(&graph, 5.).is_none());
        edge.left = -1;
        assert!(dist(normal(&graph, 5.).unwrap(), v(0., 1.)) < 1e-9);
    }
}
