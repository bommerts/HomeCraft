use crate::*;
unsafe fn wall_gaps(
    p: *mut Json,
    w: *mut Json,
    reach: f64,
    zoom: f64,
    s: *mut Json,
    out: *mut Clearance,
) -> i32 {
    let u: V = unit(vec(w));
    let a: V = pt(w, c"a".as_ptr().cast_mut());
    let normal: V = perp(u);
    let centers: bool = is(
        s,
        c"tempWalls".as_ptr().cast_mut(),
        c"centers".as_ptr().cast_mut(),
    );
    let half: f64 = if (centers as i32) != 0 {
        0.0f64
    } else {
        (num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64)
    };
    let limit: i32 = clamp(
        number(s, c"tempRowLimit".as_ptr().cast_mut(), 1.0f64),
        1.0f64,
        (MAX_CLEARANCES / 2) as f64,
    ) as i32;
    let mut n: i32 = 0;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut side: i32 = -1i32;
        while side <= 1 {
            {
                let start: i32 = n;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(walls) {
                        {
                            let t: *mut Json = at(walls, i);
                            if t == w
                                || !is(
                                    t,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                                || fabs(cross(u, unit(vec(t)))) > 0.0175f64
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let diff: V = sub(pt(t, c"a".as_ptr().cast_mut()), a);
                            let d: f64 = (side as f64) * dot(diff, normal)
                                - half
                                - (if (centers as i32) != 0 {
                                    0.0f64
                                } else {
                                    (num(t, c"thickness".as_ptr().cast_mut()) * 0.5f64)
                                });
                            if d < 0.5f64 || d > reach {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let ta: f64 = dot(diff, u);
                            let tb: f64 = dot(sub(pt(t, c"b".as_ptr().cast_mut()), a), u);
                            let lo: f64 = fmax(0.0f64, fmin(ta, tb));
                            let hi: f64 = fmin(length(vec(w)), fmax(ta, tb));
                            if hi - lo < 1.0f64 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut k: i32 = start;
                            while (k < n && (*out.offset(k as isize)).value < d - 0.01f64) {
                                k += 1;
                            }
                            if (k >= start + limit
                                || (k < n && fabs((*out.offset(k as isize)).value - d) < 0.01f64))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if n < start + limit {
                                n += 1;
                            }
                            {
                                let mut j: i32 = n - 1;
                                while j > k {
                                    (*out.offset(j as isize)) = *out.offset((j - 1) as isize);
                                    j -= 1;
                                }
                            }
                            let x: V = add(
                                along(w, lo + (hi - lo) * 0.3f64),
                                mul(normal, half * (side as f64)),
                            );
                            (*out.offset(k as isize)) = Clearance {
                                a: x,
                                b: add(x, mul(normal, d * (side as f64))),
                                shift: V::default(),
                                value: d,
                                ..Default::default()
                            };
                        }
                        i += 1;
                    }
                }
                {
                    let mut j: i32 = start;
                    while j < n {
                        (*out.offset(j as isize)).shift =
                            mul(u, (((j - start) * 36) as f64) / fmax(0.02f64, zoom));
                        j += 1;
                    }
                }
            }
            side += 2;
        }
    }
    return n;
}

unsafe fn opening_gaps(p: *mut Json, o: *mut Json, zoom: f64, out: *mut Clearance) -> i32 {
    let w: *mut Json = host(p, o);
    if w.is_null() {
        return 0;
    }
    let u: V = unit(vec(w));
    let a: V = pt(w, c"a".as_ptr().cast_mut());
    let n: V = mul(perp(u), -1i32 as f64);
    let s: f64 = num(o, c"offset".as_ptr().cast_mut());
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let s0: f64 = s - width * 0.5f64;
    let s1: f64 = s + width * 0.5f64;
    let run: *mut Json = dim_end_to_end(p, null_mut::<Faces>(), w, add(along(w, s), n));
    if run.is_null() {
        return 0;
    }
    let mut lo: f64 = dot(sub(pt(run, c"a".as_ptr().cast_mut()), a), u);
    let mut hi: f64 = dot(sub(pt(run, c"b".as_ptr().cast_mut()), a), u);
    drop(run);
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut j: i32 = 0;
        'cycle1: while j < count(ops) {
            {
                let other: *mut Json = at(ops, j);
                let t: *mut Json = host(p, other);
                if o == other
                    || t.is_null()
                    || !is(
                        t,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                    || fabs(dot(unit(vec(t)), u)) < 0.9999f64
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let d: V = sub(along(t, num(other, c"offset".as_ptr().cast_mut())), a);
                if fabs(cross(d, u)) > 0.5f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let left: f64 = dot(d, u) - num(other, c"width".as_ptr().cast_mut()) * 0.5f64;
                let right: f64 = dot(d, u) + num(other, c"width".as_ptr().cast_mut()) * 0.5f64;
                if right <= s0 + 0.001f64 {
                    lo = fmax(lo, right);
                }
                if left >= s1 - 0.001f64 {
                    hi = fmin(hi, left);
                }
            }
            j += 1;
        }
    }
    let mut count0: i32 = 0;
    let shift: V = mul(n, 16.0f64 / fmax(0.02f64, zoom));
    let base: V = add(a, mul(n, num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64));
    if s0 - lo > 0.05f64 {
        (*out.offset({
            let old = count0;
            count0 += 1;
            old
        } as isize)) = Clearance {
            a: add(base, mul(u, s0)),
            b: add(base, mul(u, lo)),
            shift: shift,
            value: s0 - lo,
            ..Default::default()
        };
    }
    if hi - s1 > 0.05f64 {
        (*out.offset({
            let old = count0;
            count0 += 1;
            old
        } as isize)) = Clearance {
            a: add(base, mul(u, s1)),
            b: add(base, mul(u, hi)),
            shift: shift,
            value: hi - s1,
            ..Default::default()
        };
    }
    return count0;
}

unsafe fn object_gaps(p: *mut Json, o: *mut Json, reach: f64, out: *mut Clearance) -> i32 {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let x: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
    let y: V = perp(x);
    let mut best: [f64; 4] = [
        reach + 1.0f64,
        reach + 1.0f64,
        reach + 1.0f64,
        reach + 1.0f64,
    ];
    let mut dir: [V; 4] = [x, mul(x, -1i32 as f64), y, mul(y, -1i32 as f64)];
    let mut origin: [V; 4] = [V::default(); 4];
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                let half: f64 = num(
                    o,
                    if k < 2 {
                        c"width".as_ptr().cast_mut()
                    } else {
                        c"depth".as_ptr().cast_mut()
                    },
                ) * 0.5f64;
                let h: f64 = num(
                    o,
                    if k < 2 {
                        c"depth".as_ptr().cast_mut()
                    } else {
                        c"width".as_ptr().cast_mut()
                    },
                ) * 0.25f64;
                origin[k as usize] = add(
                    xy(o),
                    sub(
                        mul(dir[k as usize], half),
                        mul(if k < 2 { y } else { x }, h),
                    ),
                );
            }
            k += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(
                    w,
                    c"levelId".as_ptr().cast_mut(),
                    text(o, c"levelId".as_ptr().cast_mut()),
                ) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut q: [V; 4] = [V::default(); 4];
                outline(walls, w, &raw mut q as *mut V);
                {
                    let mut k: i32 = 0;
                    'cycle3: while k < 4 {
                        {
                            if inside(
                                sub(origin[k as usize], mul(dir[k as usize], 0.01f64)),
                                &raw mut q as *mut V,
                                4,
                            ) {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            {
                                let mut j: i32 = 0;
                                'cycle4: while j < 4 {
                                    {
                                        let arm: V = sub(q[((j + 1) % 4) as usize], q[j as usize]);
                                        let delta: V = sub(q[j as usize], origin[k as usize]);
                                        let det: f64 = cross(dir[k as usize], arm);
                                        if fabs(det) < 1e-09f64 {
                                            {
                                                j += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        let s: f64 = cross(delta, dir[k as usize]) / det;
                                        let t: f64 = cross(delta, arm) / det;
                                        if (t >= (-0.01f64)
                                            && s >= (-1e-06f64)
                                            && s <= 1.0f64 + 1e-06f64
                                            && t < best[k as usize])
                                        {
                                            best[k as usize] = t;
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
            i += 1;
        }
    }
    let mut n: i32 = 0;
    {
        let mut k: i32 = 0;
        while k < 4 {
            if (best[k as usize] >= 0.05f64 && best[k as usize] <= reach) {
                (*out.offset({
                    let old = n;
                    n += 1;
                    old
                } as isize)) = Clearance {
                    a: origin[k as usize],
                    b: add(origin[k as usize], mul(dir[k as usize], best[k as usize])),
                    shift: V::default(),
                    value: best[k as usize],
                    ..Default::default()
                };
            }
            k += 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn clearances(
    p: *mut Json,
    o: *mut Json,
    zoom: f64,
    out: *mut Clearance,
) -> i32 {
    if o.is_null() {
        return 0;
    }
    let s: *mut Json = get(settings(p), c"dimStyle".as_ptr().cast_mut());
    let reach: f64 = number(s, c"tempReach".as_ptr().cast_mut(), 600.0f64);
    let group: *mut i8 = entity_group(p, o);
    let n: i32 = if strcmp(group, c"walls".as_ptr().cast_mut()) == 0 {
        wall_gaps(p, o, reach, zoom, s, out)
    } else {
        (if strcmp(group, c"openings".as_ptr().cast_mut()) == 0 {
            opening_gaps(p, o, zoom, out)
        } else {
            (if strcmp(group, c"objects".as_ptr().cast_mut()) == 0 {
                object_gaps(p, o, reach, out)
            } else {
                0
            })
        })
    };
    {
        let mut j: i32 = 0;
        while j < n {
            dim_number(
                p,
                get(s, c"fmt".as_ptr().cast_mut()),
                (*out.offset(j as isize)).value,
                &raw mut (*out.offset(j as isize)).label as *mut i8,
            );
            j += 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn move_clearance(o: *mut Json, u: V, current: f64, target: f64) -> bool {
    if (o.is_null()
        || target < 0.0f64
        || target > 1000000.0f64
        || !(fpclassify(2, 1, -1i32, -2i32, 0, target as f64) <= 0))
    {
        return false;
    }
    let delta: V = mul(u, current - target);
    if length(delta) < 1e-06f64 {
        return true;
    }
    let p: *mut Json = plan();
    let w: *mut Json = host(p, o);
    if !w.is_null() && find_id(get(p, c"openings".as_ptr().cast_mut()), id(o)) == o {
        let desired: f64 = num(o, c"offset".as_ptr().cast_mut()) + dot(delta, unit(vec(w)));
        let prev: f64 = num(o, c"offset".as_ptr().cast_mut());
        let mut lo: f64 = 0.0;
        let mut hi: f64 = 0.0;
        opening_span(p, w, prev, &raw mut lo, &raw mut hi);
        if desired - num(o, c"width".as_ptr().cast_mut()) * 0.5f64 < lo
            || desired + num(o, c"width".as_ptr().cast_mut()) * 0.5f64 > hi
        {
            return false;
        }
        let ok: bool = ((place_opening(p, w, o, desired) as i32) != 0
            && fabs(num(o, c"offset".as_ptr().cast_mut()) - desired) < 0.01f64);
        if !ok {
            setnum(o, c"offset".as_ptr().cast_mut(), prev);
        }
        return ok;
    }
    return app().sel.get() == o
        && selection_count() == 1
        && (transform_selection(delta, 0.0f64, v(0.0f64, 0.0f64), false) as i32) != 0;
}

unsafe fn anchor_matches(a: *mut Json, item: *mut Json, group: *mut i8) -> bool {
    if strcmp(group, c"walls".as_ptr().cast_mut()) == 0 {
        return is(a, c"w".as_ptr().cast_mut(), id(item));
    }
    if strcmp(group, c"objects".as_ptr().cast_mut()) == 0 {
        return (is(a, c"k".as_ptr().cast_mut(), c"obj".as_ptr().cast_mut()) as i32) != 0
            && (is(a, c"o".as_ptr().cast_mut(), id(item)) as i32) != 0;
    }
    return strcmp(group, c"openings".as_ptr().cast_mut()) == 0
        && (is(a, c"k".as_ptr().cast_mut(), c"open".as_ptr().cast_mut()) as i32) != 0
        && (is(a, c"o".as_ptr().cast_mut(), id(item)) as i32) != 0;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct DistanceEdit {
    pub field: *mut c_void,
    pub plan: *mut Json,
    pub object: *mut Json,
    pub revision: u64,
    pub at: V,
    pub direction: V,
    pub current: f64,
    pub resize: bool,
    pub initial: [u16; 80],
}
impl Default for DistanceEdit {
    fn default() -> Self {
        Self {
            field: null_mut(),
            plan: null_mut(),
            object: null_mut(),
            revision: 0,
            at: Default::default(),
            direction: Default::default(),
            current: 0.0,
            resize: false,
            initial: [0; 80],
        }
    }
}

thread_local! {
    static DISTANCE_EDIT: std::cell::Cell<DistanceEdit> = std::cell::Cell::default();
    static FINISHING: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
    static CREATING: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
}

fn still_current(edit: &DistanceEdit) -> bool {
    return app().view.get() == PLAN_VIEW
        && plan() == edit.plan
        && app().doc.get().revision == edit.revision
        && !app().sel.get().is_null()
        && app().sel.get() == edit.object
        && selection_count() == 1
        && app().tool.get() == SELECT_TOOL;
}

#[no_mangle]
pub unsafe extern "C" fn position_measure() {
    let edit = DISTANCE_EDIT.get();
    if edit.field.is_null() {
        return;
    }
    if !still_current(&edit) {
        finish_measure(false, false);
        return;
    }
    let q: V = screen(edit.at);
    let width: i32 = fmin(ui_px(160) as f64, fmax(app().width.get() as f64, 1.0f64)) as i32;
    let height: i32 = ui_px(25);
    let x: i32 = clamp(
        q.x - (width as f64) * 0.5f64,
        0.0f64,
        fmax(0.0f64, (app().width.get() - width) as f64),
    ) as i32;
    let y: i32 = clamp(
        q.y - (height as f64) * 0.5f64,
        0.0f64,
        fmax(0.0f64, (app().height.get() - height) as f64),
    ) as i32;
    let mut r: tagRECT = tagRECT::default();
    GetWindowRect(edit.field, &raw mut r);
    MapWindowPoints(
        null_mut::<c_void>(),
        app().canvas.get(),
        &raw mut r as *mut tagPOINT,
        2u32,
    );
    if r.left != x || r.top != y || r.right - x != width || r.bottom - y != height {
        SetWindowPos(edit.field, null_mut::<c_void>(), x, y, width, height, 16u32);
    }
}

unsafe fn ask_gap(at0: V, dir: V, current: f64, resize_wall: bool) -> bool {
    if CREATING.get() || FINISHING.get() {
        return false;
    }
    scoped_value(&CREATING, true, || {
        create_measure(at0, dir, current, resize_wall)
    })
}

unsafe fn create_measure(at0: V, dir: V, current: f64, resize_wall: bool) -> bool {
    if app().canvas.get().is_null()
        || IsWindow(app().canvas.get()) == 0
        || app().sel.get().is_null()
        || (item_locked(app().sel.get()) as i32) != 0
    {
        return false;
    }
    finish_measure(false, false);
    let mut value: [i8; 64] = [0; 64];
    dim_number(
        plan(),
        property(settings(plan()), c"dimStyle.fmt".as_ptr().cast_mut()),
        current,
        &raw mut value as *mut i8,
    );
    let mut edit = DistanceEdit {
        field: null_mut::<c_void>(),
        plan: plan(),
        object: app().sel.get(),
        revision: app().doc.get().revision,
        at: at0,
        direction: dir,
        current: current,
        resize: resize_wall,
        ..Default::default()
    };
    wide(
        edit.initial.as_mut_ptr(),
        ((size_of::<[u16; 80]>() / size_of::<u16>()) as i32),
        &raw mut value as *mut i8,
    );
    let h: *mut c_void = CreateWindowExW(
        512u32,
        wide_ptr!("EDIT"),
        edit.initial.as_mut_ptr(),
        ((1073741824 | 1) | 128) as u32,
        0,
        0,
        1,
        1,
        app().canvas.get(),
        1i64 as *mut c_void,
        app().instance.get(),
        null_mut::<c_void>(),
    );
    if h.is_null() {
        return false;
    }
    if !still_current(&edit) {
        DestroyWindow(h);
        return false;
    }
    edit.field = h;
    DISTANCE_EDIT.set(edit);
    theme_control(h);
    SendMessageW(h, 48u32, app().font.get() as u64, 0i64);
    SendMessageW(h, 197u32, 120u64, 0i64);
    position_measure();
    if DISTANCE_EDIT.get().field != h {
        return false;
    }
    ShowWindow(h, 8);
    SetFocus(h);
    SendMessageW(h, 177u32, 0u64, -1i32 as i64);
    if !app().status.get().is_null() {
        SetWindowTextW(
            app().status.get(),
            if (resize_wall as i32) != 0 {
                wide_ptr!("New wall length. Enter applies, Esc cancels.")
            } else {
                wide_ptr!("New distance. Enter moves the selection, Esc cancels.")
            },
        );
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn finish_measure(apply: bool, retry: bool) -> bool {
    if FINISHING.get() {
        return true;
    }
    scoped_value(&FINISHING, true, || complete_measure(apply, retry))
}

unsafe fn complete_measure(apply: bool, retry: bool) -> bool {
    let mut edit = DISTANCE_EDIT.get();
    let h: *mut c_void = edit.field;
    if h.is_null() {
        return true;
    }
    let mut valid: bool = true;
    let mut change: bool = false;
    let mut target: f64 = edit.current;
    if (apply as i32) != 0
        && IsWindow(h) != 0
        && (still_current(&edit) as i32) != 0
        && !item_locked(app().sel.get())
    {
        let mut data: [u16; 128] = [0; 128];
        let mut buf: [i8; 512] = [0; 512];
        GetWindowTextW(
            h,
            &raw mut data as *mut u16,
            ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
        );
        if wcscmp(&raw mut data as *mut u16, edit.initial.as_mut_ptr()) != 0 {
            let mut value: *mut Json = null_mut::<Json>();
            let mut len: Setting = Setting {
                page: wide_ptr!("Measurement"),
                path: c"value".as_ptr().cast_mut(),
                label: wide_ptr!("New distance"),
                type_: DISTANCE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 1000000.0f64,
                ..Default::default()
            };
            valid = (WideCharToMultiByte(
                65001u32,
                128u32,
                &raw mut data as *mut u16,
                -1i32,
                &raw mut buf as *mut i8,
                (size_of::<[i8; 512]>() as i32),
                null_mut::<i8>(),
                null_mut::<i32>(),
            ) != 0
                && (parse_setting(
                    &raw mut len,
                    &raw mut buf as *mut i8,
                    units(plan()),
                    &raw mut value,
                ) as i32)
                    != 0);
            if valid {
                target = (*value).number;
                valid = !edit.resize || target > 1.0f64;
                change = (valid as i32) != 0 && fabs(target - edit.current) > 1e-06f64;
            }
            drop(value);
        }
        if !valid && (retry as i32) != 0 {
            SendMessageW(h, 177u32, 0u64, -1i32 as i64);
            if !app().status.get().is_null() {
                SetWindowTextW(
                    app().status.get(),
                    wide_ptr!("Enter a valid distance, or press Esc to cancel."),
                );
            }
            return false;
        }
    }
    // Remove the owner before DestroyWindow can send focus notifications.
    let prior = DISTANCE_EDIT.take();
    let focus: bool = GetFocus() == h;
    if IsWindow(h) != 0 {
        DestroyWindow(h);
    }
    if (focus as i32) != 0 && !app().canvas.get().is_null() {
        SetFocus(app().canvas.get());
    }
    if change && !still_current(&prior) {
        return false;
    }
    if change {
        snprintf(
            app().action.as_ptr().cast::<i8>(),
            size_of::<[i8; 128]>(),
            c"%s".as_ptr().cast_mut(),
            if (prior.resize as i32) != 0 {
                c"Change wall length".as_ptr().cast_mut()
            } else {
                c"Move by dimension".as_ptr().cast_mut()
            },
        );
        let ok: bool = (if (prior.resize as i32) != 0 {
            (resize_dimension(plan(), app().sel.get(), target, true) as i32)
        } else {
            (move_clearance(app().sel.get(), prior.direction, prior.current, target) as i32)
        }) != 0;
        changed(ok);
        valid = ok;
    }
    status();
    if !valid && !app().status.get().is_null() {
        SetWindowTextW(
            app().status.get(),
            wide_ptr!("That distance could not be applied."),
        );
    }
    redraw();
    return valid;
}

#[no_mangle]
pub unsafe extern "C" fn measure_input(m: *mut tagMSG) -> bool {
    let edit = DISTANCE_EDIT.get();
    if edit.field.is_null() {
        return false;
    }
    if IsWindow(edit.field) == 0 || !still_current(&edit) {
        finish_measure(false, false);
        return false;
    }
    if (*m).hwnd == edit.field {
        if (*m).message == 256u32
            && ((*m).wParam == 13u64 || (*m).wParam == 27u64 || (*m).wParam == 9u64)
        {
            finish_measure((*m).wParam != 27u64, true);
            return true;
        }
        if (*m).message == 522u32 {
            return false;
        }
        TranslateMessage(m);
        DispatchMessageW(m);
        return true;
    }
    if GetFocus() != edit.field
        || (*m).message == 513u32
        || (*m).message == 516u32
        || (*m).message == 519u32
        || (*m).message == 161u32
    {
        finish_measure(true, false);
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn measure_click(q: V) -> bool {
    if app().tool.get() != SELECT_TOOL || selection_count() != 1 || app().sel.get().is_null() {
        return false;
    }
    let p: *mut Json = plan();
    let sel: *mut Json = app().sel.get();
    if option(
        app().prefs.get(),
        c"temporaryDimensions".as_ptr().cast_mut(),
        true,
    ) {
        let mut list: [Clearance; 8] = [Clearance::default(); 8];
        let n: i32 = clearances(p, sel, tool_zoom(), &raw mut list as *mut Clearance);
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let mut g: Clearance = list[i as usize];
                    let a: V = add(g.a, g.shift);
                    let b: V = add(g.b, g.shift);
                    let d: V = mul(sub(q, mul(add(a, b), 0.5f64)), tool_zoom());
                    if ((fabs(d.x)
                        < 4.0f64 * (strlen(&raw mut g.label as *mut i8) as f64) + 5.0f64
                        && fabs(d.y) < 13.0f64)
                        || dist(q, closest(q, a, b)) * tool_zoom() <= 4.0f64)
                    {
                        return ask_gap(mul(add(a, b), 0.5f64), unit(sub(b, a)), g.value, false);
                    }
                }
                i += 1;
            }
        }
    }
    let group: *mut i8 = entity_group(p, sel);
    let dims: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(dims) {
            {
                let d: *mut Json = at(dims, i);
                let anchors: *mut Json = get(d, c"anchors".as_ptr().cast_mut());
                if !here(d)
                    || anchors.is_null()
                    || (is(
                        d,
                        c"kind".as_ptr().cast_mut(),
                        c"angular".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || !object_visible(p, d, dim_layer(p, d), false)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut l: DimLayout = dim_layout(p, d);
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < l.labels {
                        {
                            let mut t: DimText = *l.texts.offset(j as isize);
                            if t.secondary {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let delta: V = rotate(mul(sub(q, t.center), tool_zoom()), -t.angle);
                            let size: f64 = l.size * tool_zoom();
                            if fabs(delta.x)
                                > fmax(
                                    (strlen(&raw mut t.value_text as *mut i8) as f64)
                                        * size
                                        * 0.3f64,
                                    10.0f64,
                                ) + 4.0f64
                                || fabs(delta.y) > fmax(size * 0.7f64, 7.0f64) + 3.0f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            if d == sel {
                                if !resize_dimension(p, d, 0.0f64, false) {
                                    {
                                        j += 1;
                                        continue 'cycle3;
                                    }
                                }
                                free_dim_layout(&raw mut l);
                                return ask_gap(t.center, v(0.0f64, 0.0f64), t.raw, true);
                            }
                            let left: bool = anchor_matches(at(anchors, t.from), sel, group);
                            let right: bool = anchor_matches(at(anchors, t.to), sel, group);
                            if (left as i32) == (right as i32) {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            if strcmp(group, c"walls".as_ptr().cast_mut()) == 0
                                && fabs(dot(unit(vec(sel)), l.u)) > 0.1f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            if strcmp(group, c"openings".as_ptr().cast_mut()) == 0
                                && fabs(dot(unit(vec(host(p, sel))), l.u)) < 0.9f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let dir: V =
                                mul(l.u, (if (left as i32) != 0 { 1 } else { (-1i32) }) as f64);
                            free_dim_layout(&raw mut l);
                            return ask_gap(t.center, dir, t.raw, false);
                        }
                        j += 1;
                    }
                }
                free_dim_layout(&raw mut l);
            }
            i += 1;
        }
    }
    return false;
}
