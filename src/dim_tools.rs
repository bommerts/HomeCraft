use crate::*;
#[no_mangle]
pub extern "C" fn dim_tool(cmd: i32) -> bool {
    return cmd == DIMENSION || (cmd >= DIM_END && cmd <= DIM_TAPE);
}

fn tool_key(cmd: i32) -> *mut i8 {
    'cases1: {
        match cmd {
            DIM_END => {
                return c"end".as_ptr().cast_mut();
            }
            DIM_POINTS => {
                return c"p2p".as_ptr().cast_mut();
            }
            DIM_INTERIOR => {
                return c"interior".as_ptr().cast_mut();
            }
            DIM_RUNNING => {
                return c"running".as_ptr().cast_mut();
            }
            DIM_BASELINE => {
                return c"baseline".as_ptr().cast_mut();
            }
            DIM_CENTERLINE => {
                return c"centerline".as_ptr().cast_mut();
            }
            DIM_ANGLE => {
                return c"angular".as_ptr().cast_mut();
            }
            _ => {
                return c"manual".as_ptr().cast_mut();
            }
        }
    }
}

unsafe fn snap_anchor(q: V, x: *mut V) -> *mut Json {
    (*x) = q;
    if (keydown(17) as i32) != 0
        || (keydown(83) as i32) != 0
        || !option(app().prefs.get(), c"objectSnaps".as_ptr().cast_mut(), true)
    {
        return null_mut::<Json>();
    }
    let radius: f64 = clamp(
        number(
            app().prefs.get(),
            c"snapRadius".as_ptr().cast_mut(),
            12.0f64,
        ),
        1.0f64,
        80.0f64,
    ) / fmax(0.02f64, tool_zoom());
    return dim_snap(plan(), level_id(), q, radius, x);
}

/* A pick includes both the physical point and the reference that was active
at that moment. Moving to a third point or releasing Ctrl must not re-snap it. */

unsafe fn picked(q: V, stored: *mut i8, x: *mut V) -> *mut Json {
    let p: *mut Json = get(app().tool_options.get(), stored);
    if !p.is_null() && dist(xy(p), q) < 0.001f64 {
        (*x) = q;
        return copy(get(p, c"anchor".as_ptr().cast_mut()));
    }
    return snap_anchor(q, x);
}

unsafe fn keep_pick(opts: *mut Json, dest: *mut i8, source: *mut i8, q: V) {
    let mut p: *mut Json = get(opts, source);
    if !p.is_null() && dist(xy(p), q) < 0.001f64 {
        put(opts, dest, copy(p));
    } else {
        let mut x: V = V::default();
        let ref_: *mut Json = snap_anchor(q, &raw mut x);
        p = put(opts, dest, point(x));
        if !ref_.is_null() {
            put(p, c"anchor".as_ptr().cast_mut(), ref_);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_motion(raw: V, keys: u64) -> V {
    let opts: *mut Json = app().tool_options.get();
    let ctrl: bool = (keys & 8u64) != 0 || (keydown(17) as i32) != 0;
    let shift: bool = (keys & 4u64) != 0 || (keydown(16) as i32) != 0;
    let suspend: bool = keydown(83);
    if app().variant.get() == DIM_POINTS && !get(opts, c"b".as_ptr().cast_mut()).is_null() {
        app().snap_active.set(false);
        return raw;
    }
    let mut origin: *mut Json = get(
        opts,
        if app().variant.get() == DIM_ANGLE {
            c"c".as_ptr().cast_mut()
        } else {
            c"a".as_ptr().cast_mut()
        },
    );
    if origin.is_null() && app().drag.get() == 1 {
        origin = get(opts, c"press".as_ptr().cast_mut());
    }
    let save: V = app().start.get();
    if !origin.is_null() {
        app().start.set(xy(origin));
    }
    let mut q: V = snap_position(
        raw,
        (origin != (null_mut::<c_void>() as *mut Json)),
        ctrl,
        suspend,
        shift,
    );
    app().start.set(save);
    let mut ref_: *mut Json = null_mut::<Json>();
    if !ctrl
        && !suspend
        && (option(app().prefs.get(), c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0
    {
        let mut aim: V = V::default();
        let radius: f64 = clamp(
            number(
                app().prefs.get(),
                c"snapRadius".as_ptr().cast_mut(),
                12.0f64,
            ),
            1.0f64,
            80.0f64,
        ) / fmax(0.02f64, tool_zoom());
        ref_ = dim_snap(plan(), level_id(), raw, radius, &raw mut aim);
        let special: bool = !ref_.is_null()
            && !is(ref_, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut())
            && ((is(ref_, c"k".as_ptr().cast_mut(), c"open".as_ptr().cast_mut()) as i32) != 0
                || (is(ref_, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut()) as i32) != 0
                || (is(ref_, c"k".as_ptr().cast_mut(), c"obj".as_ptr().cast_mut()) as i32) != 0
                || (is(ref_, c"k".as_ptr().cast_mut(), c"cad".as_ptr().cast_mut()) as i32) != 0);
        if ((special as i32) != 0
            && (option(app().prefs.get(), c"ends".as_ptr().cast_mut(), true) as i32) != 0
            && (dist(aim, raw) <= dist(q, raw) + 2.5f64 / fmax(0.02f64, tool_zoom())
                || app().snap_kind.get() == SNAP_NEAR
                || app().snap_kind.get() == SNAP_PERP))
        {
            q = aim;
            app().snapped.set(q);
            app().snap_kind.set(SNAP_END);
            app().snap_active.set(option(
                app().prefs.get(),
                c"showSnap".as_ptr().cast_mut(),
                true,
            ));
        } else {
            drop(ref_);
            ref_ = dim_snap(plan(), level_id(), q, 0.01f64, &raw mut aim);
        }
    }
    let cursor: *mut Json = put(opts, c"cursor".as_ptr().cast_mut(), point(q));
    if !ref_.is_null() {
        put(cursor, c"anchor".as_ptr().cast_mut(), ref_);
    }
    return q;
}

unsafe fn accept_rows(rows: *mut Json) {
    if count(rows) == 0 {
        drop(rows);
        return;
    }
    select_one(null_mut::<Json>());
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let row: *mut Json = create(plan(), c"dimensions".as_ptr().cast_mut(), level_id());
                merge_fields(row, at(rows, i));
                if (i < ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1) {
                    toggle_selection(row);
                }
            }
            i += 1;
        }
    }
    drop(rows);
    changed(true);
}

unsafe fn make_pair(a: V, b: V, c: V, anchor_a: *mut Json, anchor_b: *mut Json) -> *mut Json {
    let x: V = sub(b, a);
    let mut kind: *mut i8 = text(
        get(settings(plan()), c"dimStyle".as_ptr().cast_mut()),
        c"p2pOrientation".as_ptr().cast_mut(),
    );
    if (*kind) == 0 || strcmp(kind, c"auto".as_ptr().cast_mut()) == 0 {
        let between_x: bool = c.x > fmin(a.x, b.x) && c.x < fmax(a.x, b.x);
        let between_y: bool = c.y > fmin(a.y, b.y) && c.y < fmax(a.y, b.y);
        kind = (if fabs(x.y) < 0.5f64 {
            c"horizontal".as_ptr().cast_mut()
        } else {
            (if fabs(x.x) < 0.5f64 {
                c"vertical".as_ptr().cast_mut()
            } else {
                (if (between_x as i32) != 0 && !between_y {
                    c"horizontal".as_ptr().cast_mut()
                } else {
                    (if (between_y as i32) != 0 && !between_x {
                        c"vertical".as_ptr().cast_mut()
                    } else {
                        c"aligned".as_ptr().cast_mut()
                    })
                })
            })
        });
    }
    let u: V = if strcmp(kind, c"horizontal".as_ptr().cast_mut()) == 0 {
        v(1.0f64, 0.0f64)
    } else {
        (if strcmp(kind, c"vertical".as_ptr().cast_mut()) == 0 {
            v(0.0f64, 1.0f64)
        } else {
            unit(x)
        })
    };
    if fabs(dot(u, x)) < 0.01f64 {
        return null_mut::<Json>();
    }
    let mut hits: [DimHit; 2] = [
        DimHit {
            p: a,
            anchor: anchor_a,
            ..Default::default()
        },
        DimHit {
            p: b,
            anchor: anchor_b,
            ..Default::default()
        },
    ];
    let d: *mut Json = dim_from_hits(
        level_id(),
        &raw mut hits as *mut DimHit,
        2,
        u,
        c,
        c"p2p".as_ptr().cast_mut(),
        false,
        true,
    );
    setstr(d, c"kind".as_ptr().cast_mut(), kind);
    unset(d, c"dir".as_ptr().cast_mut());
    setnum(
        d,
        c"offset".as_ptr().cast_mut(),
        floor(dot(sub(c, a), perp(u)) + 0.5f64),
    );
    return d;
}

unsafe fn make_angle(c: V, a: V, b: V, ac: *mut Json, aa: *mut Json, ab: *mut Json) -> *mut Json {
    if dist(c, a) < 0.5f64 || dist(c, b) < 0.5f64 {
        return null_mut::<Json>();
    }
    let d: *mut Json = node(OBJECT);
    setstr(d, c"levelId".as_ptr().cast_mut(), level_id());
    setstr(
        d,
        c"kind".as_ptr().cast_mut(),
        c"angular".as_ptr().cast_mut(),
    );
    setstr(
        d,
        c"tool".as_ptr().cast_mut(),
        c"angular".as_ptr().cast_mut(),
    );
    setpt(d, c"a".as_ptr().cast_mut(), a);
    setpt(d, c"b".as_ptr().cast_mut(), b);
    setpt(d, c"c".as_ptr().cast_mut(), c);
    setnum(d, c"offset".as_ptr().cast_mut(), dist(b, c));
    if !aa.is_null() {
        set_dimension_option(
            &mut PlanEdit::from_raw(d),
            c"anchors",
            0,
            PlanRef::from_raw(aa).duplicate(),
        );
    }
    if !ab.is_null() {
        set_dimension_option(
            &mut PlanEdit::from_raw(d),
            c"anchors",
            1,
            PlanRef::from_raw(ab).duplicate(),
        );
    }
    if !ac.is_null() {
        set_dimension_option(
            &mut PlanEdit::from_raw(d),
            c"anchors",
            2,
            PlanRef::from_raw(ac).duplicate(),
        );
    }
    return d;
}

unsafe fn test_edge(a: V, b: V, q: V, best: *mut f64, base: *mut V, axis: *mut V) {
    if dist(a, b) < 0.1f64 {
        return;
    }
    let m: V = closest(q, a, b);
    if dist(m, q) < (*best) {
        (*best) = dist(m, q);
        (*base) = m;
        (*axis) = unit(sub(b, a));
    }
}

unsafe fn edge_near(q: V, base: *mut V, axis: *mut V) -> bool {
    let radius: f64 = 12.0f64 / fmax(0.02f64, tool_zoom());
    let mut best: f64 = radius;
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let cad: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !here(w)
                    || !object_visible(plan(), w, c"walls".as_ptr().cast_mut(), false)
                    || !get(w, c"curve".as_ptr().cast_mut()).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut c: [V; 4] = [V::default(); 4];
                outline(walls, w, &raw mut c as *mut V);
                test_edge(c[0], c[1], q, &raw mut best, base, axis);
                test_edge(c[2], c[3], q, &raw mut best, base, axis);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(cad) {
            {
                let o: *mut Json = at(cad, i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if !here(o)
                    || !object_visible(plan(), o, c"cad".as_ptr().cast_mut(), false)
                    || (!is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut())
                        && !is(
                            o,
                            c"kind".as_ptr().cast_mut(),
                            c"polyline".as_ptr().cast_mut(),
                        ))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut j: i32 = if (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0 {
                        0
                    } else {
                        1
                    };
                    while j < count(pts) {
                        test_edge(
                            xy(at(pts, ((j + count(pts)) - 1) % count(pts))),
                            xy(at(pts, j)),
                            q,
                            &raw mut best,
                            base,
                            axis,
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return best < radius;
}

unsafe fn edge_angle(from: V, to: V) -> *mut Json {
    let mut a: V = V::default();
    let mut b: V = V::default();
    let mut u: V = V::default();
    let mut z: V = V::default();
    if !edge_near(from, &raw mut a, &raw mut u) || !edge_near(to, &raw mut b, &raw mut z) {
        return null_mut::<Json>();
    }
    let det: f64 = cross(u, z);
    if fabs(det) < 1e-07f64 {
        return null_mut::<Json>();
    }
    let center: V = add(a, mul(u, cross(sub(b, a), z) / det));
    return make_angle(
        center,
        a,
        b,
        null_mut::<Json>(),
        null_mut::<Json>(),
        null_mut::<Json>(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn drawn_dimensions(cmd: i32, from: V, to: V) -> *mut Json {
    let mut a: V = V::default();
    let mut b: V = V::default();
    let aa: *mut Json = picked(
        from,
        if !get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null() {
            c"a".as_ptr().cast_mut()
        } else {
            c"press".as_ptr().cast_mut()
        },
        &raw mut a,
    );
    let ab: *mut Json = picked(to, c"cursor".as_ptr().cast_mut(), &raw mut b);
    let rows: *mut Json = node(ARRAY);
    if dist(a, b) < 0.5f64 {
        drop(aa);
        drop(ab);
        return rows;
    }
    let u: V = unit(sub(b, a));
    let normal: V = perp(u);
    let s: *mut Json = dim_defaults(plan());
    let loc: *mut Json = get(
        get(s, c"locate".as_ptr().cast_mut()),
        if cmd == DIM_END {
            c"end".as_ptr().cast_mut()
        } else {
            (if cmd == DIM_CENTERLINE {
                c"centerline".as_ptr().cast_mut()
            } else {
                (if cmd == DIM_INTERIOR {
                    c"interior".as_ptr().cast_mut()
                } else {
                    c"manual".as_ptr().cast_mut()
                })
            })
        },
    );
    let mut located: DimHits = locate_dims(
        plan(),
        level_id(),
        app().faces.as_ptr(),
        a,
        b,
        loc,
        number(s, c"reach".as_ptr().cast_mut(), 24.0f64),
    );
    let mut found: DimHits = DimHits {
        limited: located.limited,
        ..Default::default()
    };
    if !aa.is_null() {
        dim_hit(&raw mut found, a, copy(aa), false);
    }
    if !ab.is_null() {
        dim_hit(&raw mut found, b, copy(ab), false);
    }
    {
        let mut i: i32 = 0;
        while i < located.n {
            {
                let h: *mut DimHit = located.hits.offset(i as isize);
                dim_hit(&raw mut found, (*h).p, (*h).anchor, (*h).center);
                (*h).anchor = null_mut::<Json>();
            }
            i += 1;
        }
    }
    free_dim_hits(&raw mut located);
    dim_sort_auto(&raw mut found, a, u);
    if found.n < 2 && !found.limited {
        free_dim_hits(&raw mut found);
        dim_hit(&raw mut found, a, copy(aa), false);
        dim_hit(&raw mut found, b, copy(ab), false);
    }
    let widths: bool = option(loc, c"wallWidths".as_ptr().cast_mut(), true);
    if !found.limited && found.n >= 2 {
        if cmd == DIM_BASELINE {
            let mut side: f64 = 0.0f64;
            {
                let mut i: i32 = 0;
                while i < found.n {
                    side += dot(sub((*found.hits.offset(i as isize)).p, a), normal);
                    i += 1;
                }
            }
            {
                let mut i: i32 = 1;
                while i < found.n {
                    {
                        let mut pair: [DimHit; 2] =
                            [*found.hits.offset(0isize), *found.hits.offset(i as isize)];
                        let line: V = add(
                            a,
                            mul(
                                normal,
                                (((if side > 0.0f64 { (-1i32) } else { 1 }) * (i - 1)) as f64)
                                    * number(s, c"baselineSep".as_ptr().cast_mut(), 16.0f64),
                            ),
                        );
                        push(
                            rows,
                            dim_from_hits(
                                level_id(),
                                &raw mut pair as *mut DimHit,
                                2,
                                u,
                                line,
                                c"baseline".as_ptr().cast_mut(),
                                false,
                                widths,
                            ),
                        );
                    }
                    i += 1;
                }
            }
        } else if cmd == DIM_END {
            let mut pair: [DimHit; 2] = [
                *found.hits.offset(0isize),
                *found.hits.offset((found.n - 1) as isize),
            ];
            push(
                rows,
                dim_from_hits(
                    level_id(),
                    &raw mut pair as *mut DimHit,
                    2,
                    u,
                    a,
                    c"end".as_ptr().cast_mut(),
                    false,
                    widths,
                ),
            );
        } else {
            push(
                rows,
                dim_from_hits(
                    level_id(),
                    found.hits,
                    found.n,
                    u,
                    a,
                    tool_key(cmd),
                    cmd == DIM_CENTERLINE
                        && (option(s, c"autoCenter".as_ptr().cast_mut(), true) as i32) != 0,
                    widths,
                ),
            );
        }
    }
    free_dim_hits(&raw mut found);
    drop(aa);
    drop(ab);
    drop(s);
    return rows;
}

unsafe fn clear_dimension() {
    let o: *mut Json = app().tool_options.get();
    unset(o, c"a".as_ptr().cast_mut());
    unset(o, c"b".as_ptr().cast_mut());
    unset(o, c"c".as_ptr().cast_mut());
    unset(o, c"start".as_ptr().cast_mut());
    unset(o, c"cursor".as_ptr().cast_mut());
    unset(o, c"press".as_ptr().cast_mut());
    app().snap_active.set(false);
    redraw();
    status();
}

unsafe fn tape_text(a: V, b: V, out: *mut i8) {
    let d: V = sub(b, a);
    let fmt: *mut Json = property(settings(plan()), c"dimStyle.fmt".as_ptr().cast_mut());
    let mut all: [i8; 64] = [0; 64];
    let mut x: [i8; 64] = [0; 64];
    let mut y: [i8; 64] = [0; 64];
    dim_number(plan(), fmt, length(d), &raw mut all as *mut i8);
    dim_number(plan(), fmt, fabs(d.x), &raw mut x as *mut i8);
    dim_number(plan(), fmt, fabs(d.y), &raw mut y as *mut i8);
    snprintf(
        out,
        320usize,
        c"Distance %s   \xce\x94X %s   \xce\x94Y %s   Angle %.1f\xc2\xb0"
            .as_ptr()
            .cast_mut(),
        &raw mut all as *mut i8,
        &raw mut x as *mut i8,
        &raw mut y as *mut i8,
        fmod(
            360.0f64 + (atan2(-d.y, d.x) * 180.0f64) / 3.141592653589793f64,
            360.0f64,
        ),
    );
}

#[no_mangle]
pub unsafe extern "C" fn dim_hint() -> *mut u16 {
    // The native status bar reads this until the next hint on its UI thread.
    thread_local! {static BUFFER: std::cell::Cell<[u16;384]>=const {std::cell::Cell::new([0;384])};}
    let mut msg = [0u16; 384];
    let o: *mut Json = app().tool_options.get();
    let first: bool = (get(o, c"a".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    if app().variant.get() == DIM_POINTS {
        return if !get(o, c"b".as_ptr().cast_mut()).is_null() {
            wide_ptr!("Click to place the dimension line. Esc goes back.")
        } else {
            (if (first as i32) != 0 {
                wide_ptr!("Click the second point. Esc goes back.")
            } else {
                wide_ptr!("Pick two points, then click to position the line.")
            })
        };
    }
    if app().variant.get() == DIM_ANGLE {
        return if !get(o, c"c".as_ptr().cast_mut()).is_null() {
            (if (first as i32) != 0 {
                wide_ptr!("Pick the second side of the angle.")
            } else {
                wide_ptr!("Pick the first side of the angle.")
            })
        } else {
            wide_ptr!("Drag between straight edges or click the vertex and then both sides.")
        };
    }
    if app().variant.get() == DIM_TAPE {
        if (first as i32) != 0 || app().drag.get() == 1 {
            let mut buf: [i8; 320] = [0; 320];
            tape_text(
                if (first as i32) != 0 {
                    pt(o, c"a".as_ptr().cast_mut())
                } else {
                    app().start.get()
                },
                if app().drag.get() == 1 {
                    app().end.get()
                } else {
                    (if !get(o, c"cursor".as_ptr().cast_mut()).is_null() {
                        pt(o, c"cursor".as_ptr().cast_mut())
                    } else {
                        app().mouse.get()
                    })
                },
                &raw mut buf as *mut i8,
            );
            write_wide(&mut msg, fixed_cstr(&buf));
            return BUFFER.with(|buffer| {
                buffer.set(msg);
                buffer.as_ptr().cast()
            });
        }
        if (*text(o, c"last".as_ptr().cast_mut())) != 0 {
            write_wide(&mut msg, PlanRef::from_raw(o).text(c"last"));
            return BUFFER.with(|buffer| {
                buffer.set(msg);
                buffer.as_ptr().cast()
            });
        }
        return wide_ptr!("Drag or click two points to measure without placing a dimension.");
    }
    if first {
        return wide_ptr!("Click the end of the measurement. Esc cancels.");
    }
    if app().variant.get() == DIM_END {
        return wide_ptr!(
            "Click a wall to measure its run or draw across the features to measure."
        );
    }
    if app().variant.get() == DIM_INTERIOR {
        return wide_ptr!("Click inside a room to measure both spans or draw across walls.");
    }
    return null_mut::<u16>();
}

unsafe fn pair_row(o: *mut Json, c: V) -> *mut Json {
    let mut a: V = V::default();
    let mut b: V = V::default();
    let aa: *mut Json = picked(
        pt(o, c"a".as_ptr().cast_mut()),
        c"a".as_ptr().cast_mut(),
        &raw mut a,
    );
    let ab: *mut Json = picked(
        pt(o, c"b".as_ptr().cast_mut()),
        c"b".as_ptr().cast_mut(),
        &raw mut b,
    );
    let row: *mut Json = make_pair(a, b, c, aa, ab);
    drop(aa);
    drop(ab);
    return row;
}

unsafe fn angle_row(o: *mut Json, end: V) -> *mut Json {
    let mut a: V = V::default();
    let mut b: V = V::default();
    let mut c: V = V::default();
    let ac: *mut Json = picked(
        pt(o, c"c".as_ptr().cast_mut()),
        c"c".as_ptr().cast_mut(),
        &raw mut c,
    );
    let aa: *mut Json = picked(
        pt(o, c"a".as_ptr().cast_mut()),
        c"a".as_ptr().cast_mut(),
        &raw mut a,
    );
    let ab: *mut Json = picked(end, c"cursor".as_ptr().cast_mut(), &raw mut b);
    let row: *mut Json = make_angle(c, a, b, ac, aa, ab);
    drop(aa);
    drop(ab);
    drop(ac);
    return row;
}

unsafe fn one_dim(d: *mut Json) {
    if d.is_null() {
        return;
    }
    let rows: *mut Json = node(ARRAY);
    push(rows, d);
    clear_dimension();
    accept_rows(rows);
}

#[no_mangle]
pub unsafe extern "C" fn dim_click(q: V) -> bool {
    let cmd: i32 = app().variant.get();
    let o: *mut Json = app().tool_options.get();
    if !dim_tool(cmd) {
        return false;
    }
    if cmd == DIM_POINTS && !get(o, c"b".as_ptr().cast_mut()).is_null() {
        one_dim(pair_row(o, q));
        return true;
    }
    let b: V = dim_motion(
        q,
        if app().press_button.get() == 1u32 {
            app().press_keys.get()
        } else {
            0u64
        },
    );
    if cmd == DIM_ANGLE && !get(o, c"c".as_ptr().cast_mut()).is_null() {
        if dist(pt(o, c"c".as_ptr().cast_mut()), b) < 0.5f64 {
            return true;
        }
        if get(o, c"a".as_ptr().cast_mut()).is_null() {
            keep_pick(
                o,
                c"a".as_ptr().cast_mut(),
                c"cursor".as_ptr().cast_mut(),
                b,
            );
            redraw();
            status();
        } else {
            one_dim(angle_row(o, b));
        }
        return true;
    }
    if !get(o, c"a".as_ptr().cast_mut()).is_null() {
        let a: V = pt(o, c"a".as_ptr().cast_mut());
        if dist(a, b) >= 0.5f64 {
            dim_draw(a, b);
        }
        return true;
    }
    setpt(o, c"start".as_ptr().cast_mut(), q);
    keep_pick(
        o,
        c"press".as_ptr().cast_mut(),
        c"cursor".as_ptr().cast_mut(),
        b,
    );
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn dim_draw(a: V, b: V) -> bool {
    let cmd: i32 = app().variant.get();
    let o: *mut Json = app().tool_options.get();
    if !dim_tool(cmd) {
        return false;
    }
    let raw: V = if !get(o, c"start".as_ptr().cast_mut()).is_null() {
        pt(o, c"start".as_ptr().cast_mut())
    } else {
        a
    };
    let click: bool = ((if !get(o, c"start".as_ptr().cast_mut()).is_null() {
        dist(raw, app().mouse.get())
    } else {
        dist(a, b)
    }) * fmax(0.02f64, tool_zoom())
        <= 6.0f64
        && get(o, c"a".as_ptr().cast_mut()).is_null()
        && (app().typed.get()[0]) == 0);
    unset(o, c"start".as_ptr().cast_mut());
    if cmd == DIM_ANGLE {
        let row: *mut Json = (if (click as i32) != 0 {
            null_mut::<Json>()
        } else {
            edge_angle(raw, b)
        });
        if !row.is_null() {
            one_dim(row);
        } else {
            keep_pick(o, c"c".as_ptr().cast_mut(), c"press".as_ptr().cast_mut(), a);
            if !click {
                keep_pick(
                    o,
                    c"a".as_ptr().cast_mut(),
                    c"cursor".as_ptr().cast_mut(),
                    b,
                );
            }
            unset(o, c"press".as_ptr().cast_mut());
            redraw();
            status();
        }
        return true;
    }
    if (click as i32) != 0 && (cmd == DIM_END || cmd == DIM_INTERIOR) {
        if cmd == DIM_END {
            let w: *mut Json = nearest_wall(
                raw,
                12.0f64 / fmax(tool_zoom(), 0.02f64),
                null_mut::<Json>(),
            );
            let row: *mut Json = dim_end_to_end(plan(), app().faces.as_ptr(), w, raw);
            if !row.is_null() {
                one_dim(row);
                return true;
            }
        } else {
            let i: i32 = room_at(app().faces.as_ptr(), raw);
            if i >= 0 {
                let rows: *mut Json = node(ARRAY);
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        push(
                            rows,
                            room_span_dim(
                                level_id(),
                                app().faces.as_ptr(),
                                i,
                                raw,
                                if k != 0 {
                                    v(0.0f64, 1.0f64)
                                } else {
                                    v(1.0f64, 0.0f64)
                                },
                            ),
                        );
                        k += 1;
                    }
                }
                clear_dimension();
                accept_rows(rows);
                return true;
            }
        }
    }
    if (click as i32) != 0 || cmd == DIM_POINTS {
        if get(o, c"a".as_ptr().cast_mut()).is_null() {
            keep_pick(o, c"a".as_ptr().cast_mut(), c"press".as_ptr().cast_mut(), a);
        }
        if !click && dist(a, b) >= 0.5f64 {
            keep_pick(
                o,
                c"b".as_ptr().cast_mut(),
                c"cursor".as_ptr().cast_mut(),
                b,
            );
        }
        unset(o, c"press".as_ptr().cast_mut());
        status();
        redraw();
        return true;
    }
    if cmd == DIM_TAPE {
        let mut buf: [i8; 320] = [0; 320];
        tape_text(a, b, &raw mut buf as *mut i8);
        setstr(o, c"last".as_ptr().cast_mut(), &raw mut buf as *mut i8);
        clear_dimension();
        return true;
    }
    let rows: *mut Json = drawn_dimensions(cmd, a, b);
    clear_dimension();
    accept_rows(rows);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn dim_key(key: i32) -> bool {
    if !dim_tool(app().variant.get()) || app().drag.get() != 0 || (key != 27 && key != 8) {
        return false;
    }
    let o: *mut Json = app().tool_options.get();
    let k: *mut i8 = if !get(o, c"b".as_ptr().cast_mut()).is_null() {
        c"b".as_ptr().cast_mut()
    } else {
        (if !get(o, c"a".as_ptr().cast_mut()).is_null() {
            c"a".as_ptr().cast_mut()
        } else {
            (if !get(o, c"c".as_ptr().cast_mut()).is_null() {
                c"c".as_ptr().cast_mut()
            } else {
                null_mut::<i8>()
            })
        })
    };
    if k.is_null() {
        return false;
    }
    unset(o, k);
    unset(o, c"cursor".as_ptr().cast_mut());
    unset(o, c"press".as_ptr().cast_mut());
    app().snap_active.set(false);
    redraw();
    status();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn dim_preview(q: V) -> *mut Json {
    let o: *mut Json = app().tool_options.get();
    let cmd: i32 = app().variant.get();
    if !dim_tool(cmd) {
        return null_mut::<Json>();
    }
    let rows: *mut Json = node(ARRAY);
    if cmd == DIM_POINTS && !get(o, c"b".as_ptr().cast_mut()).is_null() {
        push(rows, pair_row(o, q));
    } else if cmd == DIM_ANGLE && !get(o, c"a".as_ptr().cast_mut()).is_null() {
        push(rows, angle_row(o, q));
    } else if cmd == DIM_ANGLE && app().drag.get() == 1 {
        push(rows, edge_angle(app().start.get(), q));
    } else if app().drag.get() == 1
        || !get(o, c"a".as_ptr().cast_mut()).is_null()
        || !get(o, c"c".as_ptr().cast_mut()).is_null()
    {
        let a: V = if !get(o, c"a".as_ptr().cast_mut()).is_null() {
            pt(o, c"a".as_ptr().cast_mut())
        } else {
            (if !get(o, c"c".as_ptr().cast_mut()).is_null() {
                pt(o, c"c".as_ptr().cast_mut())
            } else {
                app().start.get()
            })
        };
        if dist(a, q) > 0.5f64 {
            if cmd != DIM_TAPE && cmd != DIM_POINTS && cmd != DIM_ANGLE {
                drop(rows);
                return drawn_dimensions(cmd, a, q);
            }
            let d: *mut Json = push(rows, node(OBJECT));
            setpt(d, c"a".as_ptr().cast_mut(), a);
            setpt(d, c"b".as_ptr().cast_mut(), q);
            setstr(
                d,
                c"kind".as_ptr().cast_mut(),
                c"aligned".as_ptr().cast_mut(),
            );
            setnum(d, c"offset".as_ptr().cast_mut(), 0.0f64);
        }
    }
    return rows;
}

unsafe fn removable_dimension(p: *mut Json, o: *mut Json, level: *mut i8, automatic: bool) -> bool {
    if !is(o, c"levelId".as_ptr().cast_mut(), level)
        || ((automatic as i32) != 0 && !flag(o, c"auto".as_ptr().cast_mut()))
    {
        return false;
    }
    let layer: *mut i8 = object_layer(p, o, dim_layer(p, o));
    return !flag(get(p, c"layerLocks".as_ptr().cast_mut()), layer)
        && ((automatic as i32) != 0 || (visible(p, layer, false) as i32) != 0);
}

#[no_mangle]
pub unsafe extern "C" fn can_remove_dimensions(automatic: bool) -> bool {
    let p: *mut Json = plan();
    let list: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(list) {
            if removable_dimension(p, at(list, i), level_id(), automatic) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn remove_dimensions(p: *mut Json, level: *mut i8, automatic: bool) -> i32 {
    let list: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    let mut n: i32 = 0;
    {
        let mut i: i32 = count(list) - 1;
        'cycle1: while i >= 0 {
            {
                let o: *mut Json = at(list, i);
                if !removable_dimension(p, o, level, automatic) {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                clear_layer(p, o);
                remove_at(list, i);
                n += 1;
            }
            i -= 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn dim_command(cmd: i32) -> bool {
    if dim_tool(cmd) {
        start_variant(DIMENSION, cmd, node(OBJECT));
    } else if cmd == DIM_AUTO_INSIDE || cmd == DIM_AUTO_ROOM {
        let mut where_: *mut Json = null_mut::<Json>();
        if cmd == DIM_AUTO_ROOM {
            where_ = node(ARRAY);
            {
                let mut i: i32 = 0;
                while i < app().faces.get().n {
                    {
                        let r: *mut Room = app().faces.get().room.offset(i as isize);
                        if room_selected(i) {
                            setstr(
                                push(where_, point((*r).label)),
                                c"room".as_ptr().cast_mut(),
                                id((*r).tag),
                            );
                        }
                    }
                    i += 1;
                }
            }
            if count(where_) == 0 {
                let i: i32 = room_at(app().faces.as_ptr(), app().mouse.get());
                if i < 0 {
                    drop(where_);
                    notice(wide_ptr!("Select a room or point inside one first."));
                    return true;
                }
                let r: *mut Room = app().faces.get().room.offset(i as isize);
                setstr(
                    push(where_, point((*r).label)),
                    c"room".as_ptr().cast_mut(),
                    id((*r).tag),
                );
            }
        }
        let n: i32 = auto_dimensions(plan(), level_id(), true, where_);
        drop(where_);
        if n >= 0 {
            select_one(null_mut::<Json>());
            changed(true);
        } else {
            notice(wide_ptr!(
                "This floor is too complex for automatic dimensions."
            ));
        }
    } else if cmd == DIM_DELETE_AUTO || cmd == DIM_DELETE_SHOWN {
        if !can_remove_dimensions(cmd == DIM_DELETE_AUTO) {
            return true;
        }
        if   cmd == DIM_DELETE_SHOWN  &&  native_prompt( app().main.get(), wide_ptr!("Delete the visible dimensions on this floor? Dimensions on hidden or locked layers will be kept."), wide_ptr!("Delete Dimensions"),  (1 | 48) as u32 ) != 1   {
return true;
}
        select_one(null_mut::<Json>());
        if remove_dimensions(plan(), level_id(), cmd == DIM_DELETE_AUTO) != 0 {
            changed(true);
        } else {
            update_ui();
        }
    } else if cmd == DIM_TEMP {
        setbool(
            app().prefs.get(),
            c"temporaryDimensions".as_ptr().cast_mut(),
            !option(
                app().prefs.get(),
                c"temporaryDimensions".as_ptr().cast_mut(),
                true,
            ),
        );
        preferences_save();
        update_ui();
        redraw();
    } else {
        return dim_edit_command(cmd);
    }
    return true;
}
